#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use url::Url;

/// Unique identifier for a browser tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TabId(pub u64);

impl std::fmt::Display for TabId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "tab-{}", self.0)
    }
}

/// Unique identifier for a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WorkspaceId(pub u64);

impl std::fmt::Display for WorkspaceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ws-{}", self.0)
    }
}

/// Runtime memory lifecycle of a tab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TabLifecycle {
    /// Currently visible and focused (or shown in Split View).
    Active,
    /// Resident in memory in the background.
    Loaded { last_active_secs: u64 },
    /// Unloaded from memory; only lightweight metadata and scroll position remain.
    Suspended {
        saved_scroll_x: f64,
        saved_scroll_y: f64,
        suspended_at_secs: u64,
    },
}

/// Lightweight tab metadata preserved even while suspended.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabMeta {
    pub id: TabId,
    pub workspace_id: WorkspaceId,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub zoom: f32,
    pub history: Vec<String>,
    pub history_index: usize,
    pub lifecycle: TabLifecycle,
    pub dom_nodes_estimate: usize,
    pub last_load_ms: Option<u64>,
}

impl TabMeta {
    pub fn new(
        id: TabId,
        workspace_id: WorkspaceId,
        url: impl Into<String>,
        _now_secs: u64,
    ) -> Self {
        let url = url.into();
        let title = default_title_for_url(&url);
        Self {
            id,
            workspace_id,
            url: url.clone(),
            title,
            pinned: false,
            zoom: 1.0,
            history: vec![url],
            history_index: 0,
            lifecycle: TabLifecycle::Active,
            dom_nodes_estimate: 0,
            last_load_ms: None,
        }
    }

    /// Pushes a new URL onto the tab's session history stack.
    pub fn navigate(&mut self, url: impl Into<String>) {
        let next = url.into();
        if self.url == next {
            return;
        }
        if self.history_index + 1 < self.history.len() {
            self.history.truncate(self.history_index + 1);
        }
        self.history.push(next.clone());
        self.history_index = self.history.len() - 1;
        self.url = next.clone();
        self.title = default_title_for_url(&next);
    }

    pub fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    pub fn go_back(&mut self) -> Option<&str> {
        if !self.can_go_back() {
            return None;
        }
        self.history_index -= 1;
        self.url = self.history[self.history_index].clone();
        self.title = default_title_for_url(&self.url);
        Some(&self.url)
    }

    pub fn go_forward(&mut self) -> Option<&str> {
        if !self.can_go_forward() {
            return None;
        }
        self.history_index += 1;
        self.url = self.history[self.history_index].clone();
        self.title = default_title_for_url(&self.url);
        Some(&self.url)
    }

    pub fn is_suspended(&self) -> bool {
        matches!(self.lifecycle, TabLifecycle::Suspended { .. })
    }

    pub fn is_loaded_background(&self) -> bool {
        matches!(self.lifecycle, TabLifecycle::Loaded { .. })
    }

    pub fn is_internal(&self) -> bool {
        self.url.starts_with("zen://")
    }

    pub fn mark_active(&mut self, _now_secs: u64) {
        self.lifecycle = TabLifecycle::Active;
    }

    pub fn mark_loaded(&mut self, now_secs: u64) {
        if !self.is_suspended() {
            self.lifecycle = TabLifecycle::Loaded {
                last_active_secs: now_secs,
            };
        }
    }

    pub fn mark_suspended(&mut self, saved_scroll_x: f64, saved_scroll_y: f64, now_secs: u64) {
        self.lifecycle = TabLifecycle::Suspended {
            saved_scroll_x,
            saved_scroll_y,
            suspended_at_secs: now_secs,
        };
        self.dom_nodes_estimate = 0;
    }

    pub fn saved_scroll(&self) -> Option<(f64, f64)> {
        match self.lifecycle {
            TabLifecycle::Suspended {
                saved_scroll_x,
                saved_scroll_y,
                ..
            } => Some((saved_scroll_x, saved_scroll_y)),
            _ => None,
        }
    }

    pub fn display_title(&self) -> &str {
        let trimmed = self.title.trim();
        if trimmed.is_empty() {
            &self.url
        } else {
            trimmed
        }
    }

    pub fn short_host(&self) -> String {
        if let Some(rest) = self.url.strip_prefix("zen://") {
            return format!("zen://{rest}");
        }
        Url::parse(&self.url)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_string())
            })
            .unwrap_or_else(|| self.url.clone())
    }
}

pub fn default_title_for_url(url: &str) -> String {
    match url {
        "zen://newtab" => "Yeni Sekme".to_string(),
        "zen://memory" => "Bellek Monitörü".to_string(),
        "zen://settings" => "Ayarlar".to_string(),
        "zen://about" => "Zen Browser Lite Hakkında".to_string(),
        _ if url.starts_with("zen://error") => "Bağlantı Hatası".to_string(),
        _ => Url::parse(url)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_string())
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| url.to_string()),
    }
}
