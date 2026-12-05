#![forbid(unsafe_code)]

//! Pure Rust web rendering engine wrapping Blitz (`html5ever` + `Stylo` + `Taffy` + `Parley`),
//! `VelloCpuImageRenderer`, and `zen-js` (`boa_engine`).

pub mod internal_pages;
pub mod nav;

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::net::Resource;
use blitz_dom::{Document, DocumentConfig};
use blitz_html::HtmlDocument;
use blitz_traits::events::{
    BlitzKeyEvent, BlitzMouseButtonEvent, MouseEventButton, MouseEventButtons, UiEvent,
};
use blitz_traits::net::{NetCallback, NetProvider};
use blitz_traits::shell::{ColorScheme, Viewport};
use cursor_icon::CursorIcon;
use keyboard_types::Modifiers;
use zen_js::{ConsoleEntry, DomSnapshot, ScriptRunReport};
use zen_net::{ZenNetClient, ZenNetProvider};

pub use internal_pages::{
    InternalPageContext, is_internal_url, render_error_page, render_internal_page,
};
pub use nav::{NavEvent, ZenNavigationProvider, ZenShellProvider};

struct ResourceChannelCallback {
    tx: Sender<Resource>,
    repaint_cb: Arc<dyn Fn() + Send + Sync>,
}

impl NetCallback<Resource> for ResourceChannelCallback {
    fn call(&self, _doc_id: usize, result: Result<Resource, Option<String>>) {
        if let Ok(res) = result {
            let _ = self.tx.send(res);
            (self.repaint_cb)();
        }
    }
}

/// Live rendered web page state for an active or background (un-suspended) tab.
/// Dropping `WebPageView` immediately releases its DOM, styles, layout tree, and pixel buffers.
pub struct WebPageView {
    pub tab_id: u64,
    pub url: String,
    doc: HtmlDocument,
    renderer: VelloCpuImageRenderer,
    rgba_buf: Vec<u8>,
    width: u32,
    height: u32,
    scale: f32,
    dirty: bool,
    started_at: Instant,
    resource_rx: Receiver<Resource>,
    shell_cursor: Arc<Mutex<CursorIcon>>,
    shell_title: Arc<Mutex<Option<String>>>,
    js_report: ScriptRunReport,
}

impl WebPageView {
    #[allow(clippy::too_many_arguments)]
    pub fn new_from_html(
        tab_id: u64,
        url: impl Into<String>,
        html: &str,
        width: u32,
        height: u32,
        scale: f32,
        net_client: Option<&ZenNetClient>,
        nav_tx: Sender<NavEvent>,
        repaint_cb: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let url = url.into();
        let w = width.max(1);
        let h = height.max(1);
        let scale = scale.max(0.5);

        let (res_tx, resource_rx) = mpsc::channel();
        let callback: Arc<dyn NetCallback<Resource>> = Arc::new(ResourceChannelCallback {
            tx: res_tx,
            repaint_cb: Arc::clone(&repaint_cb),
        });

        let net_provider: Option<Arc<dyn NetProvider<Resource>>> = net_client.map(|client| {
            let provider: Arc<dyn NetProvider<Resource>> = Arc::new(ZenNetProvider::new(
                tab_id,
                url.clone(),
                client.clone(),
                callback,
            ));
            provider
        });

        let shell_cursor = Arc::new(Mutex::new(CursorIcon::Default));
        let shell_title = Arc::new(Mutex::new(None));
        let shell_provider = Arc::new(ZenShellProvider::new(
            Arc::clone(&shell_cursor),
            Arc::clone(&shell_title),
            repaint_cb,
        ));
        let nav_provider = Arc::new(ZenNavigationProvider::new(tab_id, nav_tx.clone()));

        let color_scheme = if url.starts_with("zen://") {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        };

        let mut doc = HtmlDocument::from_html(
            html,
            DocumentConfig {
                viewport: Some(Viewport::new(w, h, scale, color_scheme)),
                base_url: Some(url.clone()),
                net_provider,
                navigation_provider: Some(nav_provider),
                shell_provider: Some(shell_provider),
                ..Default::default()
            },
        );

        let scripts = zen_js::extract_inline_scripts(&doc);
        let js_report = if !scripts.is_empty() {
            let snap = DomSnapshot::from_document(&doc, &url);
            let report = zen_js::run_scripts(snap, &scripts);
            if !report.mutations.is_empty() {
                zen_js::apply_mutations(&mut doc, &report.mutations);
            }
            if let Some(ref target) = report.navigation_target {
                let _ = nav_tx.send(NavEvent {
                    tab_id,
                    url: target.clone(),
                });
            }
            report
        } else {
            ScriptRunReport::default()
        };

        doc.resolve(0.0);

        Self {
            tab_id,
            url,
            doc,
            renderer: VelloCpuImageRenderer::new(w, h),
            rgba_buf: Vec::with_capacity((w * h * 4) as usize),
            width: w,
            height: h,
            scale,
            dirty: true,
            started_at: Instant::now(),
            resource_rx,
            shell_cursor,
            shell_title,
            js_report,
        }
    }

    /// Drains any newly fetched CSS/Image/Font resources and feeds them into Blitz.
    pub fn poll_resources(&mut self) -> bool {
        let mut loaded_any = false;
        while let Ok(res) = self.resource_rx.try_recv() {
            self.doc.load_resource(res);
            loaded_any = true;
        }
        if loaded_any {
            self.dirty = true;
        }
        loaded_any
    }

    /// Resizes the Blitz viewport and CPU rasterizer only if dimensions or HiDPI scale changed.
    pub fn resize(&mut self, width: u32, height: u32, scale: f32) {
        let w = width.max(1);
        let h = height.max(1);
        let s = scale.max(0.5);
        if self.width == w && self.height == h && (self.scale - s).abs() < 0.01 {
            return;
        }
        self.width = w;
        self.height = h;
        self.scale = s;

        let mut vp = self.doc.get_viewport();
        vp.window_size = (w, h);
        vp.set_hidpi_scale(s);
        self.doc.set_viewport(vp);
        self.renderer.resize(w, h);
        self.dirty = true;
    }

    /// Resolves styles/layout and paints a fresh RGBA8 buffer ONLY when dirty or animating.
    pub fn render_if_dirty(&mut self) -> Option<(&[u8], u32, u32)> {
        let animating = self.doc.is_animating();
        if !self.dirty && !self.doc.has_changes() && !animating {
            return None;
        }

        let now_secs = self.started_at.elapsed().as_secs_f64();
        self.doc.resolve(now_secs);
        self.renderer.reset();

        let scale = f64::from(self.scale);
        let w = self.width;
        let h = self.height;
        self.renderer.render_to_vec(
            |scene| {
                blitz_paint::paint_scene(scene, &self.doc, scale, w, h);
            },
            &mut self.rgba_buf,
        );

        // Ensure opaque canvas pixels if the page itself left canvas alpha < 255
        if !self.url.starts_with("zen://") {
            composite_over_white(&mut self.rgba_buf);
        }

        self.dirty = animating;
        Some((&self.rgba_buf, self.width, self.height))
    }

    pub fn current_pixels(&self) -> (&[u8], u32, u32) {
        (&self.rgba_buf, self.width, self.height)
    }

    pub fn force_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn handle_ui_event(&mut self, event: UiEvent) {
        self.doc.handle_ui_event(event);
        self.dirty = true;
    }

    pub fn handle_pointer_move(
        &mut self,
        x: f32,
        y: f32,
        buttons: MouseEventButtons,
        mods: Modifiers,
    ) {
        self.handle_ui_event(UiEvent::MouseMove(BlitzMouseButtonEvent {
            x,
            y,
            button: MouseEventButton::Main,
            buttons,
            mods,
        }));
    }

    pub fn handle_mouse_down(
        &mut self,
        x: f32,
        y: f32,
        button: MouseEventButton,
        buttons: MouseEventButtons,
        mods: Modifiers,
    ) {
        self.doc
            .handle_ui_event(UiEvent::MouseMove(BlitzMouseButtonEvent {
                x,
                y,
                button,
                buttons,
                mods,
            }));
        self.handle_ui_event(UiEvent::MouseDown(BlitzMouseButtonEvent {
            x,
            y,
            button,
            buttons,
            mods,
        }));
    }

    pub fn handle_mouse_up(
        &mut self,
        x: f32,
        y: f32,
        button: MouseEventButton,
        buttons: MouseEventButtons,
        mods: Modifiers,
    ) {
        self.handle_ui_event(UiEvent::MouseUp(BlitzMouseButtonEvent {
            x,
            y,
            button,
            buttons,
            mods,
        }));
    }

    pub fn handle_key_event(&mut self, event: BlitzKeyEvent) {
        self.handle_ui_event(UiEvent::KeyDown(event));
    }

    pub fn scroll_by(&mut self, dx: f64, dy: f64) -> bool {
        let changed = self.doc.scroll_viewport_by_has_changed(dx, dy);
        if changed {
            self.dirty = true;
        }
        changed
    }

    pub fn set_scroll(&mut self, x: f64, y: f64) {
        self.doc.set_viewport_scroll(blitz_dom::Point { x, y });
        self.dirty = true;
    }

    pub fn scroll_position(&self) -> (f64, f64) {
        let pt = self.doc.viewport_scroll();
        (pt.x, pt.y)
    }

    pub fn set_zoom(&mut self, zoom: f32) {
        self.doc.zoom_to(zoom.clamp(0.4, 3.0));
        self.dirty = true;
    }

    pub fn page_title(&self) -> Option<String> {
        if let Some(ref title) = self.js_report.final_title
            && !title.trim().is_empty()
        {
            return Some(title.clone());
        }
        if let Ok(guard) = self.shell_title.lock()
            && let Some(ref title) = *guard
            && !title.trim().is_empty()
        {
            return Some(title.clone());
        }
        let title_node = self.doc.find_title_node()?;
        let mut buf = String::new();
        collect_node_text(&self.doc, title_node.id, &mut buf);
        let trimmed = buf.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    pub fn dom_node_count(&self) -> usize {
        self.doc.tree().len()
    }

    pub fn console_logs(&self) -> &[ConsoleEntry] {
        &self.js_report.console
    }

    pub fn js_errors(&self) -> &[String] {
        &self.js_report.errors
    }

    pub fn cursor_icon(&self) -> CursorIcon {
        if let Some(icon) = self.doc.get_cursor() {
            return icon;
        }
        self.shell_cursor
            .lock()
            .map(|c| *c)
            .unwrap_or(CursorIcon::Default)
    }
}

fn collect_node_text(doc: &blitz_dom::BaseDocument, node_id: usize, out: &mut String) {
    let Some(node) = doc.get_node(node_id) else {
        return;
    };
    match &node.data {
        blitz_dom::NodeData::Text(t) => out.push_str(&t.content),
        _ => {
            for &c in &node.children {
                collect_node_text(doc, c, out);
            }
        }
    }
}

/// Premultiplied RGBA8 composite over opaque white for web pages that omit a root background.
fn composite_over_white(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a < 255 {
            let inv = 255 - a;
            px[0] = px[0].saturating_add(inv);
            px[1] = px[1].saturating_add(inv);
            px[2] = px[2].saturating_add(inv);
            px[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zen_memory::MemoryTier;
    use zen_tabs::BrowserState;

    #[test]
    fn renders_newtab_and_html_js_into_non_blank_rgba() {
        let state = BrowserState::new(MemoryTier::Lite);
        let ctx = InternalPageContext {
            state: &state,
            memory: Default::default(),
            cache_bytes: 0,
            cache_cap_bytes: 16 * 1024 * 1024,
            cache_hits: 0,
            cache_misses: 0,
            total_blocked: 12,
            adblock_enabled: true,
            adblock_rules: 150,
            filter_dir: "/tmp/filters".to_string(),
        };
        let html = render_internal_page("zen://newtab", &ctx);
        let (nav_tx, _nav_rx) = mpsc::channel();

        let mut view = WebPageView::new_from_html(
            1,
            "zen://newtab",
            &html,
            800,
            600,
            1.0,
            None,
            nav_tx,
            Arc::new(|| {}),
        );

        let (pixels_len, w, h, first, differs) = {
            let (pixels, w, h) = view.render_if_dirty().expect("initial frame rendered");
            let first = pixels[0..4].to_vec();
            let differs = pixels.chunks_exact(4).any(|p| p != first.as_slice());
            (pixels.len(), w, h, first, differs)
        };
        assert_eq!(w, 800);
        assert_eq!(h, 600);
        assert_eq!(pixels_len, 800 * 600 * 4);
        let _ = first;
        // Should not render twice when clean
        assert!(view.render_if_dirty().is_none());

        // Check pixel variance (non-blank)
        assert!(
            differs,
            "rendered zen://newtab frame was completely uniform"
        );
        assert_eq!(
            view.page_title().as_deref(),
            Some("Zen Browser Lite — Yeni Sekme")
        );
    }

    #[test]
    fn runs_inline_js_and_handles_scroll_and_link_navigation() {
        let html = r#"<!doctype html><html><head><title>Başlangıç</title>
        <style>body{margin:0;height:2000px;background:#fff;} a{display:block;width:200px;height:60px;background:#36f;color:#fff;}</style>
        </head><body>
        <a id="lnk" href="https://rust-lang.org/">Tıkla</a>
        <p id="out">eski</p>
        <script>
          document.title = "JS Güncelledi";
          document.getElementById("out").textContent = "yeni";
        </script>
        </body></html>"#;

        let (nav_tx, nav_rx) = mpsc::channel();
        let mut view = WebPageView::new_from_html(
            9,
            "https://example.com/",
            html,
            800,
            400,
            1.0,
            None,
            nav_tx,
            Arc::new(|| {}),
        );

        assert_eq!(view.page_title().as_deref(), Some("JS Güncelledi"));
        assert!(view.render_if_dirty().is_some());

        view.set_scroll(0.0, 120.0);
        let (_, sy) = view.scroll_position();
        assert!((sy - 120.0).abs() < 1.0);
        view.set_scroll(0.0, 0.0);

        view.handle_mouse_down(
            20.0,
            20.0,
            MouseEventButton::Main,
            MouseEventButtons::Primary,
            Modifiers::empty(),
        );
        view.handle_mouse_up(
            20.0,
            20.0,
            MouseEventButton::Main,
            MouseEventButtons::None,
            Modifiers::empty(),
        );

        let nav = nav_rx
            .try_recv()
            .expect("link click should trigger navigation");
        assert_eq!(nav.tab_id, 9);
        assert_eq!(nav.url, "https://rust-lang.org/");
    }
}
