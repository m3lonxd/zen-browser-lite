#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use zen_memory::MemoryTier;

use crate::split::{SplitFocus, SplitOrientation, SplitViewLayout};
use crate::tab::{TabId, TabLifecycle, TabMeta, WorkspaceId};

/// Named tab group with a Zen accent color and icon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub icon: String,
    pub accent_rgb: [u8; 3],
    pub active_tab: Option<TabId>,
}

/// Central tab, workspace, and layout state for the browser shell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserState {
    pub workspaces: Vec<Workspace>,
    pub active_workspace: WorkspaceId,
    pub tabs: Vec<TabMeta>,
    pub split: SplitViewLayout,
    pub tier: MemoryTier,
    pub compact_mode: bool,
    pub closed_tabs: Vec<String>,
    next_tab_id: u64,
    next_workspace_id: u64,
}

impl Default for BrowserState {
    fn default() -> Self {
        Self::new(MemoryTier::Lite)
    }
}

impl BrowserState {
    pub fn new(tier: MemoryTier) -> Self {
        let ws1 = WorkspaceId(1);
        let ws2 = WorkspaceId(2);
        let ws3 = WorkspaceId(3);
        let tab1 = TabId(1);

        let workspaces = vec![
            Workspace {
                id: ws1,
                name: "Genel".to_string(),
                icon: "🌐".to_string(),
                accent_rgb: [98, 135, 245],
                active_tab: Some(tab1),
            },
            Workspace {
                id: ws2,
                name: "Geliştirme".to_string(),
                icon: "🦀".to_string(),
                accent_rgb: [52, 211, 153],
                active_tab: None,
            },
            Workspace {
                id: ws3,
                name: "Araştırma".to_string(),
                icon: "📚".to_string(),
                accent_rgb: [245, 158, 11],
                active_tab: None,
            },
        ];

        let initial_tab = TabMeta::new(tab1, ws1, "zen://newtab", 0);

        Self {
            workspaces,
            active_workspace: ws1,
            tabs: vec![initial_tab],
            split: SplitViewLayout::None,
            tier,
            compact_mode: false,
            closed_tabs: Vec::new(),
            next_tab_id: 2,
            next_workspace_id: 4,
        }
    }

    pub fn active_workspace(&self) -> &Workspace {
        self.workspaces
            .iter()
            .find(|w| w.id == self.active_workspace)
            .expect("active workspace always exists")
    }

    pub fn active_workspace_mut(&mut self) -> &mut Workspace {
        let target = self.active_workspace;
        self.workspaces
            .iter_mut()
            .find(|w| w.id == target)
            .expect("active workspace always exists")
    }

    pub fn workspace(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.workspaces.iter().find(|w| w.id == id)
    }

    pub fn tab(&self, id: TabId) -> Option<&TabMeta> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut TabMeta> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// Returns the ID of the currently focused tab (focused split pane if split is active).
    pub fn active_tab_id(&self) -> Option<TabId> {
        if let Some(split_focused) = self.split.focused_tab()
            && self.tab(split_focused).is_some()
        {
            return Some(split_focused);
        }
        self.active_workspace().active_tab
    }

    /// Returns every tab ID currently visible on screen (including the second Split View pane).
    pub fn visible_tab_ids(&self) -> Vec<TabId> {
        if self.split.is_active() {
            let ids: Vec<TabId> = self
                .split
                .visible_ids()
                .into_iter()
                .filter(|id| self.tab(*id).is_some())
                .collect();
            if !ids.is_empty() {
                return ids;
            }
        }
        self.active_workspace().active_tab.into_iter().collect()
    }

    pub fn tabs_in_workspace(&self, ws: WorkspaceId) -> Vec<&TabMeta> {
        self.tabs.iter().filter(|t| t.workspace_id == ws).collect()
    }

    pub fn pinned_tabs_in_workspace(&self, ws: WorkspaceId) -> Vec<&TabMeta> {
        self.tabs
            .iter()
            .filter(|t| t.workspace_id == ws && t.pinned)
            .collect()
    }

    pub fn unpinned_tabs_in_workspace(&self, ws: WorkspaceId) -> Vec<&TabMeta> {
        self.tabs
            .iter()
            .filter(|t| t.workspace_id == ws && !t.pinned)
            .collect()
    }

    pub fn new_workspace(
        &mut self,
        name: impl Into<String>,
        icon: impl Into<String>,
        accent_rgb: [u8; 3],
    ) -> WorkspaceId {
        let id = WorkspaceId(self.next_workspace_id);
        self.next_workspace_id += 1;
        self.workspaces.push(Workspace {
            id,
            name: name.into(),
            icon: icon.into(),
            accent_rgb,
            active_tab: None,
        });
        id
    }

    pub fn rename_workspace(&mut self, id: WorkspaceId, name: impl Into<String>) -> bool {
        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == id) {
            ws.name = name.into();
            true
        } else {
            false
        }
    }

    pub fn delete_workspace(&mut self, id: WorkspaceId, now_secs: u64) -> bool {
        if self.workspaces.len() <= 1 {
            return false;
        }
        let Some(pos) = self.workspaces.iter().position(|w| w.id == id) else {
            return false;
        };

        let removed_tabs: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|t| t.workspace_id == id)
            .map(|t| t.id)
            .collect();
        for tid in &removed_tabs {
            if self.split.contains(*tid) {
                self.split.close_split();
            }
        }
        self.tabs.retain(|t| t.workspace_id != id);
        self.workspaces.remove(pos);

        if self.active_workspace == id {
            let fallback_idx = pos.min(self.workspaces.len() - 1);
            let fallback_id = self.workspaces[fallback_idx].id;
            self.switch_workspace(fallback_id, now_secs);
        }
        true
    }

    /// Switches the active workspace, moving background tabs to `Loaded` and ensuring a visible tab.
    pub fn switch_workspace(&mut self, id: WorkspaceId, now_secs: u64) -> Option<TabId> {
        if !self.workspaces.iter().any(|w| w.id == id) {
            return None;
        }
        if self.active_workspace == id {
            return self.active_tab_id();
        }

        // Put currently visible tabs into Loaded state
        for vis_id in self.visible_tab_ids() {
            if let Some(tab) = self.tab_mut(vis_id) {
                tab.mark_loaded(now_secs);
            }
        }
        self.split.close_split();
        self.active_workspace = id;

        let target_tab = self
            .workspace(id)
            .and_then(|w| w.active_tab)
            .filter(|tid| self.tab(*tid).is_some())
            .or_else(|| {
                self.tabs
                    .iter()
                    .find(|t| t.workspace_id == id)
                    .map(|t| t.id)
            });

        let selected = match target_tab {
            Some(tid) => tid,
            None => self.open_tab_in_workspace(id, "zen://newtab", true, now_secs),
        };

        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == id) {
            ws.active_tab = Some(selected);
        }
        if let Some(tab) = self.tab_mut(selected) {
            tab.mark_active(now_secs);
        }
        Some(selected)
    }

    /// Opens a new tab in the active workspace and focuses it.
    pub fn open_tab(&mut self, url: impl Into<String>, now_secs: u64) -> TabId {
        let ws = self.active_workspace;
        self.open_tab_in_workspace(ws, url, true, now_secs)
    }

    pub fn open_tab_in_workspace(
        &mut self,
        workspace_id: WorkspaceId,
        url: impl Into<String>,
        select: bool,
        now_secs: u64,
    ) -> TabId {
        let id = TabId(self.next_tab_id);
        self.next_tab_id += 1;

        let mut meta = TabMeta::new(id, workspace_id, url, now_secs);
        if select && workspace_id == self.active_workspace {
            if let Some(prev) = self.active_tab_id()
                && !self.split.contains(prev)
                && let Some(prev_tab) = self.tab_mut(prev)
            {
                prev_tab.mark_loaded(now_secs);
            }
            meta.lifecycle = TabLifecycle::Active;
            if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) {
                ws.active_tab = Some(id);
            }
            if let SplitViewLayout::Active {
                primary,
                secondary,
                focus,
                ..
            } = &mut self.split
            {
                match focus {
                    SplitFocus::Primary => *primary = id,
                    SplitFocus::Secondary => *secondary = id,
                }
            }
        } else {
            meta.lifecycle = TabLifecycle::Loaded {
                last_active_secs: now_secs,
            };
        }

        self.tabs.push(meta);
        id
    }

    /// Selects `id` (switching workspace if needed) and marks it active.
    pub fn select_tab(&mut self, id: TabId, now_secs: u64) -> bool {
        let Some(target_ws) = self.tab(id).map(|t| t.workspace_id) else {
            return false;
        };

        if target_ws != self.active_workspace {
            for vis in self.visible_tab_ids() {
                if let Some(t) = self.tab_mut(vis) {
                    t.mark_loaded(now_secs);
                }
            }
            self.split.close_split();
            self.active_workspace = target_ws;
        }

        if let SplitViewLayout::Active {
            primary,
            secondary,
            focus,
            ..
        } = &mut self.split
        {
            if *primary == id {
                *focus = SplitFocus::Primary;
            } else if *secondary == id {
                *focus = SplitFocus::Secondary;
            } else {
                // Selecting a tab outside the split replaces the focused pane and marks the old one loaded
                let replaced = match *focus {
                    SplitFocus::Primary => {
                        let old = *primary;
                        *primary = id;
                        old
                    }
                    SplitFocus::Secondary => {
                        let old = *secondary;
                        *secondary = id;
                        old
                    }
                };
                if let Some(old_tab) = self.tab_mut(replaced) {
                    old_tab.mark_loaded(now_secs);
                }
            }
        } else if let Some(prev) = self.active_workspace().active_tab
            && prev != id
            && let Some(prev_tab) = self.tab_mut(prev)
        {
            prev_tab.mark_loaded(now_secs);
        }

        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == target_ws) {
            ws.active_tab = Some(id);
        }
        if let Some(tab) = self.tab_mut(id) {
            tab.mark_active(now_secs);
        }
        true
    }

    /// Closes a tab, pushes its URL to `closed_tabs` (unless `zen://newtab`), and selects a neighbor.
    pub fn close_tab(&mut self, id: TabId, now_secs: u64) -> Option<TabId> {
        let pos = self.tabs.iter().position(|t| t.id == id)?;

        let removed = self.tabs.remove(pos);
        if removed.url != "zen://newtab" {
            self.closed_tabs.push(removed.url.clone());
            if self.closed_tabs.len() > 30 {
                self.closed_tabs.remove(0);
            }
        }

        if self.split.contains(id) {
            self.split.close_split();
        }

        let ws_id = removed.workspace_id;
        let same_ws_tabs: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|t| t.workspace_id == ws_id)
            .map(|t| t.id)
            .collect();

        let next_for_ws = if same_ws_tabs.is_empty() {
            if ws_id == self.active_workspace {
                Some(self.open_tab_in_workspace(ws_id, "zen://newtab", true, now_secs))
            } else {
                None
            }
        } else {
            // Pick nearest remaining tab in workspace
            let fallback = *same_ws_tabs
                .get(pos.min(same_ws_tabs.len() - 1))
                .unwrap_or(&same_ws_tabs[0]);
            Some(fallback)
        };

        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == ws_id)
            && (ws.active_tab == Some(id) || ws.active_tab.is_none())
        {
            ws.active_tab = next_for_ws;
        }

        if ws_id == self.active_workspace
            && let Some(active) = self.active_workspace().active_tab
            && let Some(tab) = self.tab_mut(active)
        {
            tab.mark_active(now_secs);
        }

        self.active_tab_id()
    }

    pub fn reopen_closed_tab(&mut self, now_secs: u64) -> Option<TabId> {
        let url = self.closed_tabs.pop()?;
        Some(self.open_tab(url, now_secs))
    }

    pub fn toggle_pin(&mut self, id: TabId) -> Option<bool> {
        let tab = self.tab_mut(id)?;
        tab.pinned = !tab.pinned;
        Some(tab.pinned)
    }

    /// Toggles Split View in the active workspace with another tab (or a fresh `zen://newtab`).
    pub fn toggle_split_with_neighbor(&mut self, now_secs: u64) {
        if self.split.is_active() {
            let focused = self.split.focused_tab();
            for vis in self.split.visible_ids() {
                if Some(vis) != focused
                    && let Some(tab) = self.tab_mut(vis)
                {
                    tab.mark_loaded(now_secs);
                }
            }
            self.split.close_split();
            if let Some(f) = focused {
                if let Some(ws) = self
                    .workspaces
                    .iter_mut()
                    .find(|w| w.id == self.active_workspace)
                {
                    ws.active_tab = Some(f);
                }
                if let Some(tab) = self.tab_mut(f) {
                    tab.mark_active(now_secs);
                }
            }
            return;
        }

        let Some(primary) = self.active_tab_id() else {
            return;
        };

        let neighbor = self
            .tabs
            .iter()
            .find(|t| t.workspace_id == self.active_workspace && t.id != primary)
            .map(|t| t.id)
            .unwrap_or_else(|| {
                self.open_tab_in_workspace(self.active_workspace, "zen://newtab", false, now_secs)
            });

        if let Some(t) = self.tab_mut(primary) {
            t.mark_active(now_secs);
        }
        if let Some(t) = self.tab_mut(neighbor) {
            t.mark_active(now_secs);
        }
        self.split
            .open_split(primary, neighbor, SplitOrientation::Horizontal);
    }
}
