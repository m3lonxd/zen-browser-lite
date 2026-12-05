#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use eframe::egui;
use zen_adblock::AdblockShield;
use zen_engine::{
    InternalPageContext, NavEvent, WebPageView, is_internal_url, render_error_page,
    render_internal_page,
};
use zen_memory::{MemorySnapshot, MemoryTier};
use zen_net::{BoundedResourceCache, NetError, ZenNetClient, normalize_user_input};
use zen_tabs::{BrowserState, SplitOrientation, TabId, WorkspaceId, select_tabs_to_suspend};

use crate::ui;

pub struct PageLoadResult {
    pub tab_id: TabId,
    pub final_url: String,
    pub html: String,
    pub elapsed_ms: u64,
    pub is_error: bool,
}

pub struct ZenApp {
    pub egui_ctx: egui::Context,
    pub state: BrowserState,
    pub views: HashMap<TabId, WebPageView>,
    pub textures: HashMap<TabId, egui::TextureHandle>,
    pub loading_tabs: HashSet<TabId>,
    pub pending_scrolls: HashMap<TabId, (f64, f64)>,

    pub net_client: ZenNetClient,
    pub adblock: Arc<AdblockShield>,
    pub cache: Arc<BoundedResourceCache>,
    pub runtime: tokio::runtime::Runtime,

    page_tx: mpsc::Sender<PageLoadResult>,
    page_rx: mpsc::Receiver<PageLoadResult>,
    nav_tx: mpsc::Sender<NavEvent>,
    nav_rx: mpsc::Receiver<NavEvent>,

    pub omnibar_text: String,
    synced_omnibar_tab: Option<TabId>,
    synced_omnibar_url: String,
    pub focus_omnibar_requested: bool,

    pub palette_open: bool,
    pub palette_query: String,
    pub palette_selected: usize,
    pub focus_palette_requested: bool,

    pub shield_popover_open: bool,
    pub new_ws_open: bool,
    pub new_ws_name: String,

    pub memory: MemorySnapshot,
    last_mem_refresh: Instant,
    last_suspend_sweep: Instant,
    started_at: Instant,
    pub last_viewport_size: (u32, u32),
    pub filter_dir_display: String,
}

impl ZenApp {
    pub fn new(egui_ctx: egui::Context, initial_url: Option<String>, tier: MemoryTier) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime creation");

        let filter_dir = filter_dir_path();
        let filter_dir_display = filter_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "~/.config/zen-browser-lite/filters".to_string());

        let adblock = Arc::new(AdblockShield::with_extra_filter_dir(filter_dir.as_deref()));
        let cache = Arc::new(BoundedResourceCache::default());
        let net_client = ZenNetClient::new(
            Arc::clone(&adblock),
            Arc::clone(&cache),
            runtime.handle().clone(),
        )
        .expect("net client initialization");

        let (page_tx, page_rx) = mpsc::channel();
        let (nav_tx, nav_rx) = mpsc::channel();

        let state = BrowserState::new(tier);
        let memory = MemorySnapshot::capture();

        let mut app = Self {
            egui_ctx,
            state,
            views: HashMap::new(),
            textures: HashMap::new(),
            loading_tabs: HashSet::new(),
            pending_scrolls: HashMap::new(),
            net_client,
            adblock,
            cache,
            runtime,
            page_tx,
            page_rx,
            nav_tx,
            nav_rx,
            omnibar_text: String::new(),
            synced_omnibar_tab: None,
            synced_omnibar_url: String::new(),
            focus_omnibar_requested: false,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            focus_palette_requested: false,
            shield_popover_open: false,
            new_ws_open: false,
            new_ws_name: String::new(),
            memory,
            last_mem_refresh: Instant::now(),
            last_suspend_sweep: Instant::now(),
            started_at: Instant::now(),
            last_viewport_size: (1060, 780),
            filter_dir_display,
        };

        let start_url = initial_url
            .map(|u| normalize_user_input(&u))
            .unwrap_or_else(|| "zen://newtab".to_string());
        if let Some(tid) = app.state.active_tab_id() {
            app.navigate_tab(tid, &start_url, true);
        }

        app
    }

    pub fn now_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    fn repaint_callback(&self) -> Arc<dyn Fn() + Send + Sync> {
        let ctx = self.egui_ctx.clone();
        Arc::new(move || ctx.request_repaint())
    }

    pub fn navigate_tab(&mut self, tab_id: TabId, raw_input: &str, record_history: bool) {
        let normalized = normalize_user_input(raw_input);
        let now = self.now_secs();

        if let Some(tab) = self.state.tab_mut(tab_id) {
            if record_history {
                tab.navigate(normalized.clone());
            } else {
                tab.url = normalized.clone();
            }
            tab.mark_active(now);
        }
        self.adblock.clear_tab(tab_id.0);
        self.sync_omnibar_if_focused(tab_id);

        if is_internal_url(&normalized) {
            self.loading_tabs.remove(&tab_id);
            let html = self.build_internal_html(&normalized);
            self.install_view(tab_id, &normalized, &html, 1);
            return;
        }

        self.loading_tabs.insert(tab_id);
        let client = self.net_client.clone();
        let tx = self.page_tx.clone();
        let ctx = self.egui_ctx.clone();
        let req_url = normalized.clone();

        self.runtime.spawn(async move {
            let result = match client.fetch_page_async(tab_id.0, &req_url).await {
                Ok(page) => PageLoadResult {
                    tab_id,
                    final_url: page.final_url,
                    html: page.html,
                    elapsed_ms: page.elapsed_ms,
                    is_error: false,
                },
                Err(err) => {
                    let msg = match err {
                        NetError::Blocked { rule, .. } => {
                            format!("Zen Adblock bu isteği engelledi: {rule}")
                        }
                        other => other.to_string(),
                    };
                    PageLoadResult {
                        tab_id,
                        final_url: req_url.clone(),
                        html: render_error_page(&req_url, &msg),
                        elapsed_ms: 0,
                        is_error: true,
                    }
                }
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn build_internal_html(&self, url: &str) -> String {
        let ctx = InternalPageContext {
            state: &self.state,
            memory: self.memory,
            cache_bytes: self.cache.current_bytes(),
            cache_cap_bytes: self.cache.max_bytes(),
            cache_hits: self.cache.hits(),
            cache_misses: self.cache.misses(),
            total_blocked: self.adblock.total_blocked(),
            adblock_enabled: self.adblock.is_enabled(),
            adblock_rules: self.adblock.rule_count(),
            filter_dir: self.filter_dir_display.clone(),
        };
        render_internal_page(url, &ctx)
    }

    fn install_view(&mut self, tab_id: TabId, url: &str, html: &str, elapsed_ms: u64) {
        let (w, h) = self.last_viewport_size;
        let scale = self.egui_ctx.pixels_per_point();
        let mut view = WebPageView::new_from_html(
            tab_id.0,
            url,
            html,
            w.max(320),
            h.max(240),
            scale,
            Some(&self.net_client),
            self.nav_tx.clone(),
            self.repaint_callback(),
        );

        if let Some(zoom) = self.state.tab(tab_id).map(|t| t.zoom)
            && (zoom - 1.0).abs() > 0.01
        {
            view.set_zoom(zoom);
        }

        if let Some((sx, sy)) = self.pending_scrolls.remove(&tab_id) {
            view.set_scroll(sx, sy);
        }

        if let Some(tab) = self.state.tab_mut(tab_id) {
            tab.url = url.to_string();
            if let Some(title) = view.page_title() {
                tab.title = title;
            }
            tab.dom_nodes_estimate = view.dom_node_count();
            tab.last_load_ms = Some(elapsed_ms);
        }

        self.views.insert(tab_id, view);
        self.sync_omnibar_if_focused(tab_id);
    }

    pub fn reload_tab(&mut self, tab_id: TabId) {
        if let Some(url) = self.state.tab(tab_id).map(|t| t.url.clone()) {
            self.navigate_tab(tab_id, &url, false);
        }
    }

    pub fn go_back(&mut self, tab_id: TabId) {
        let target = self
            .state
            .tab_mut(tab_id)
            .and_then(|t| t.go_back().map(str::to_string));
        if let Some(url) = target {
            self.navigate_tab(tab_id, &url, false);
        }
    }

    pub fn go_forward(&mut self, tab_id: TabId) {
        let target = self
            .state
            .tab_mut(tab_id)
            .and_then(|t| t.go_forward().map(str::to_string));
        if let Some(url) = target {
            self.navigate_tab(tab_id, &url, false);
        }
    }

    pub fn open_new_tab(&mut self, url: &str) {
        let now = self.now_secs();
        let tid = self.state.open_tab(url, now);
        self.navigate_tab(tid, url, false);
    }

    pub fn close_tab(&mut self, tab_id: TabId) {
        let now = self.now_secs();
        self.views.remove(&tab_id);
        self.textures.remove(&tab_id);
        self.loading_tabs.remove(&tab_id);
        self.pending_scrolls.remove(&tab_id);
        self.adblock.clear_tab(tab_id.0);

        let next = self.state.close_tab(tab_id, now);
        if let Some(next_id) = next {
            self.ensure_tab_loaded(next_id);
            self.sync_omnibar_if_focused(next_id);
        }
    }

    pub fn reopen_closed_tab(&mut self) {
        let now = self.now_secs();
        if let Some(tid) = self.state.reopen_closed_tab(now) {
            let url = self
                .state
                .tab(tid)
                .map(|t| t.url.clone())
                .unwrap_or_else(|| "zen://newtab".to_string());
            self.navigate_tab(tid, &url, false);
        }
    }

    pub fn select_or_wake_tab(&mut self, tab_id: TabId) {
        let now = self.now_secs();
        let saved_scroll = self.state.tab(tab_id).and_then(|t| t.saved_scroll());
        if self.state.select_tab(tab_id, now) {
            if let Some(scroll) = saved_scroll {
                self.pending_scrolls.insert(tab_id, scroll);
            }
            self.ensure_tab_loaded(tab_id);
            self.sync_omnibar_if_focused(tab_id);
        }
    }

    pub fn switch_workspace(&mut self, ws_id: WorkspaceId) {
        let now = self.now_secs();
        if let Some(active) = self.state.switch_workspace(ws_id, now) {
            self.ensure_tab_loaded(active);
            self.sync_omnibar_if_focused(active);
        }
    }

    pub fn ensure_tab_loaded(&mut self, tab_id: TabId) {
        let Some((url, is_suspended)) = self
            .state
            .tab(tab_id)
            .map(|t| (t.url.clone(), t.is_suspended()))
        else {
            return;
        };

        // Refresh live internal monitor/settings when selected
        if (url == "zen://memory"
            || url == "zen://settings"
            || is_suspended
            || !self.views.contains_key(&tab_id))
            && !self.loading_tabs.contains(&tab_id)
        {
            self.navigate_tab(tab_id, &url, false);
        }
    }

    pub fn suspend_tab(&mut self, tab_id: TabId) {
        if self.state.visible_tab_ids().contains(&tab_id) {
            return;
        }
        let now = self.now_secs();
        let (sx, sy) = self
            .views
            .get(&tab_id)
            .map(WebPageView::scroll_position)
            .unwrap_or((0.0, 0.0));
        self.views.remove(&tab_id);
        self.textures.remove(&tab_id);
        self.loading_tabs.remove(&tab_id);
        if let Some(tab) = self.state.tab_mut(tab_id) {
            tab.mark_suspended(sx, sy, now);
        }
    }

    pub fn suspend_all_inactive(&mut self) -> usize {
        let visible: HashSet<TabId> = self.state.visible_tab_ids().into_iter().collect();
        let candidates: Vec<TabId> = self
            .state
            .tabs
            .iter()
            .filter(|t| !visible.contains(&t.id) && !t.is_suspended() && !t.is_internal())
            .map(|t| t.id)
            .collect();
        let count = candidates.len();
        for tid in candidates {
            self.suspend_tab(tid);
        }
        self.memory = MemorySnapshot::capture();
        count
    }

    pub fn toggle_split_view(&mut self) {
        let now = self.now_secs();
        self.state.toggle_split_with_neighbor(now);
        for vis in self.state.visible_tab_ids() {
            self.ensure_tab_loaded(vis);
        }
        if let Some(focused) = self.state.active_tab_id() {
            self.sync_omnibar_if_focused(focused);
        }
    }

    pub fn open_tab_in_split(&mut self, secondary_id: TabId) {
        let Some(primary) = self.state.active_tab_id() else {
            return;
        };
        if primary == secondary_id {
            return;
        }
        let now = self.now_secs();
        if let Some(tab) = self.state.tab_mut(primary) {
            tab.mark_active(now);
        }
        if let Some(tab) = self.state.tab_mut(secondary_id) {
            tab.mark_active(now);
        }
        self.state
            .split
            .open_split(primary, secondary_id, SplitOrientation::Horizontal);
        self.ensure_tab_loaded(secondary_id);
    }

    pub fn adjust_zoom(&mut self, delta: Option<f32>) {
        let Some(tid) = self.state.active_tab_id() else {
            return;
        };
        let next_zoom = if let Some(tab) = self.state.tab_mut(tid) {
            tab.zoom = match delta {
                Some(d) => (tab.zoom + d).clamp(0.5, 2.5),
                None => 1.0,
            };
            tab.zoom
        } else {
            return;
        };
        if let Some(view) = self.views.get_mut(&tid) {
            view.set_zoom(next_zoom);
        }
    }

    pub fn sync_omnibar_if_focused(&mut self, tab_id: TabId) {
        if self.state.active_tab_id() != Some(tab_id) {
            return;
        }
        if let Some(url) = self.state.tab(tab_id).map(|t| t.url.clone())
            && (self.synced_omnibar_tab != Some(tab_id) || self.synced_omnibar_url != url)
        {
            self.omnibar_text = url.clone();
            self.synced_omnibar_tab = Some(tab_id);
            self.synced_omnibar_url = url;
        }
    }

    fn process_background_events(&mut self) {
        while let Ok(msg) = self.page_rx.try_recv() {
            self.loading_tabs.remove(&msg.tab_id);
            if self.state.tab(msg.tab_id).is_some() {
                if !msg.is_error
                    && let Some(tab) = self.state.tab_mut(msg.tab_id)
                {
                    tab.url = msg.final_url.clone();
                }
                self.install_view(msg.tab_id, &msg.final_url, &msg.html, msg.elapsed_ms);
            }
        }

        while let Ok(nav) = self.nav_rx.try_recv() {
            let tid = TabId(nav.tab_id);
            if self.state.tab(tid).is_some() {
                self.navigate_tab(tid, &nav.url, true);
            }
        }

        for vis in self.state.visible_tab_ids() {
            if let Some(view) = self.views.get_mut(&vis)
                && view.poll_resources()
                && let Some(title) = view.page_title()
                && let Some(tab) = self.state.tab_mut(vis)
            {
                tab.title = title;
            }
        }

        if self.last_mem_refresh.elapsed() >= Duration::from_secs(2) {
            self.memory = MemorySnapshot::capture();
            self.last_mem_refresh = Instant::now();
        }

        if self.last_suspend_sweep.elapsed() >= Duration::from_secs(5) {
            self.last_suspend_sweep = Instant::now();
            let now = self.now_secs();
            let pressure = self.memory.pressure(self.state.tier);
            let victims = select_tabs_to_suspend(&self.state, now, pressure);
            for vid in victims {
                self.suspend_tab(vid);
            }
        }

        if let Some(active) = self.state.active_tab_id() {
            self.sync_omnibar_if_focused(active);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let mut actions = Vec::new();
        ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.mac_cmd;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;

            if i.key_pressed(egui::Key::Escape) {
                actions.push(ShortcutAction::Escape);
            }
            if ctrl && i.key_pressed(egui::Key::T) {
                if shift {
                    actions.push(ShortcutAction::ReopenClosed);
                } else {
                    actions.push(ShortcutAction::NewTab);
                }
            }
            if ctrl && i.key_pressed(egui::Key::W) {
                actions.push(ShortcutAction::CloseTab);
            }
            if ctrl && i.key_pressed(egui::Key::K) {
                actions.push(ShortcutAction::TogglePalette);
            }
            if ctrl && i.key_pressed(egui::Key::L) {
                actions.push(ShortcutAction::FocusOmnibarOrPalette);
            }
            if (ctrl && i.key_pressed(egui::Key::R)) || i.key_pressed(egui::Key::F5) {
                actions.push(ShortcutAction::Reload);
            }
            if alt && i.key_pressed(egui::Key::ArrowLeft) {
                actions.push(ShortcutAction::Back);
            }
            if alt && i.key_pressed(egui::Key::ArrowRight) {
                actions.push(ShortcutAction::Forward);
            }
            if (alt && i.key_pressed(egui::Key::S)) || (ctrl && i.key_pressed(egui::Key::B)) {
                actions.push(ShortcutAction::ToggleCompact);
            }
            if ctrl && shift && i.key_pressed(egui::Key::S) {
                actions.push(ShortcutAction::ToggleSplit);
            }
            if ctrl && alt && i.key_pressed(egui::Key::Z) {
                actions.push(ShortcutAction::SuspendInactive);
            }
            if ctrl && (i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus)) {
                actions.push(ShortcutAction::ZoomIn);
            }
            if ctrl && i.key_pressed(egui::Key::Minus) {
                actions.push(ShortcutAction::ZoomOut);
            }
            if ctrl && i.key_pressed(egui::Key::Num0) {
                actions.push(ShortcutAction::ZoomReset);
            }
            if ctrl {
                let num_keys = [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                    egui::Key::Num7,
                    egui::Key::Num8,
                    egui::Key::Num9,
                ];
                for (idx, key) in num_keys.into_iter().enumerate() {
                    if i.key_pressed(key) {
                        actions.push(ShortcutAction::SwitchWorkspace(idx));
                    }
                }
            }
        });

        for action in actions {
            match action {
                ShortcutAction::Escape => {
                    self.palette_open = false;
                    self.shield_popover_open = false;
                    self.new_ws_open = false;
                }
                ShortcutAction::NewTab => self.open_new_tab("zen://newtab"),
                ShortcutAction::CloseTab => {
                    if let Some(tid) = self.state.active_tab_id() {
                        self.close_tab(tid);
                    }
                }
                ShortcutAction::ReopenClosed => self.reopen_closed_tab(),
                ShortcutAction::TogglePalette => {
                    self.palette_open = !self.palette_open;
                    if self.palette_open {
                        self.palette_query.clear();
                        self.palette_selected = 0;
                        self.focus_palette_requested = true;
                    }
                }
                ShortcutAction::FocusOmnibarOrPalette => {
                    self.focus_omnibar_requested = true;
                }
                ShortcutAction::Reload => {
                    if let Some(tid) = self.state.active_tab_id() {
                        self.reload_tab(tid);
                    }
                }
                ShortcutAction::Back => {
                    if let Some(tid) = self.state.active_tab_id() {
                        self.go_back(tid);
                    }
                }
                ShortcutAction::Forward => {
                    if let Some(tid) = self.state.active_tab_id() {
                        self.go_forward(tid);
                    }
                }
                ShortcutAction::ToggleCompact => {
                    self.state.compact_mode = !self.state.compact_mode;
                }
                ShortcutAction::ToggleSplit => self.toggle_split_view(),
                ShortcutAction::SuspendInactive => {
                    let _ = self.suspend_all_inactive();
                }
                ShortcutAction::ZoomIn => self.adjust_zoom(Some(0.1)),
                ShortcutAction::ZoomOut => self.adjust_zoom(Some(-0.1)),
                ShortcutAction::ZoomReset => self.adjust_zoom(None),
                ShortcutAction::SwitchWorkspace(idx) => {
                    if let Some(ws) = self.state.workspaces.get(idx).map(|w| w.id) {
                        self.switch_workspace(ws);
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum ShortcutAction {
    Escape,
    NewTab,
    CloseTab,
    ReopenClosed,
    TogglePalette,
    FocusOmnibarOrPalette,
    Reload,
    Back,
    Forward,
    ToggleCompact,
    ToggleSplit,
    SuspendInactive,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    SwitchWorkspace(usize),
}

impl eframe::App for ZenApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.process_background_events();
        self.handle_shortcuts(&ctx);

        ui::sidebar::render_sidebar(self, ui);
        ui::topbar::render_topbar(self, ui);
        ui::viewport::render_viewport(self, ui);

        if self.palette_open {
            ui::palette::render_palette(self, &ctx);
        }
        if self.shield_popover_open {
            ui::topbar::render_shield_popover(self, &ctx);
        }
    }
}

fn filter_dir_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("zen-browser-lite").join("filters"))
}
