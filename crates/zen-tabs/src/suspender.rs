#![forbid(unsafe_code)]

use std::collections::HashSet;

use zen_memory::{MemoryPressure, MemoryTier};

use crate::tab::{TabId, TabLifecycle};
use crate::workspace::BrowserState;

/// Policy controlling automatic background tab suspension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnloaderPolicy {
    pub enabled: bool,
    pub protect_pinned: bool,
    pub after_secs: u64,
    pub max_loaded_inactive: usize,
}

impl UnloaderPolicy {
    pub fn from_tier(tier: MemoryTier) -> Self {
        Self {
            enabled: true,
            protect_pinned: tier.protect_pinned(),
            after_secs: tier.idle_timeout_secs(),
            max_loaded_inactive: tier.max_loaded_inactive(),
        }
    }
}

/// Selects background tabs that should be suspended right now based on [`MemoryTier`] and [`MemoryPressure`].
pub fn select_tabs_to_suspend(
    state: &BrowserState,
    now_secs: u64,
    pressure: MemoryPressure,
) -> Vec<TabId> {
    let policy = UnloaderPolicy::from_tier(state.tier);
    select_tabs_with_policy(state, &policy, now_secs, pressure)
}

/// Selects background tabs to suspend using an explicit [`UnloaderPolicy`].
pub fn select_tabs_with_policy(
    state: &BrowserState,
    policy: &UnloaderPolicy,
    now_secs: u64,
    pressure: MemoryPressure,
) -> Vec<TabId> {
    if !policy.enabled {
        return Vec::new();
    }

    let visible: HashSet<TabId> = state.visible_tab_ids().into_iter().collect();

    // Collect eligible loaded background tabs along with their last active timestamp (LRU order).
    let mut candidates: Vec<(TabId, u64)> = state
        .tabs
        .iter()
        .filter_map(|tab| {
            if visible.contains(&tab.id) || tab.is_internal() {
                return None;
            }
            if tab.pinned && policy.protect_pinned && pressure < MemoryPressure::Critical {
                return None;
            }
            // In Lite tier, pinned tabs remain protected even under critical pressure
            // unless explicitly configured via protect_pinned = false (Max tier).
            if tab.pinned && state.tier == MemoryTier::Lite && policy.protect_pinned {
                return None;
            }
            match tab.lifecycle {
                TabLifecycle::Loaded { last_active_secs } => Some((tab.id, last_active_secs)),
                TabLifecycle::Active | TabLifecycle::Suspended { .. } => None,
            }
        })
        .collect();

    // Oldest accessed first (LRU)
    candidates.sort_by_key(|(_, last_active)| *last_active);

    if pressure == MemoryPressure::Critical {
        return candidates.into_iter().map(|(id, _)| id).collect();
    }

    let effective_timeout = match pressure {
        MemoryPressure::Normal => policy.after_secs,
        MemoryPressure::Elevated => (policy.after_secs / 2).max(10),
        MemoryPressure::Critical => 0,
    };

    let mut to_suspend = Vec::new();
    let mut surviving_loaded = 0usize;

    // Iterate newest-to-oldest to decide which tabs fit within `max_loaded_inactive`
    for &(id, last_active) in candidates.iter().rev() {
        let idle_secs = now_secs.saturating_sub(last_active);
        if idle_secs >= effective_timeout {
            to_suspend.push(id);
        } else if surviving_loaded < policy.max_loaded_inactive {
            surviving_loaded += 1;
        } else {
            to_suspend.push(id);
        }
    }

    // Preserve deterministic LRU ordering in output
    to_suspend.reverse();
    to_suspend
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::split::SplitOrientation;

    #[test]
    fn workspaces_and_tab_navigation_work() {
        let mut state = BrowserState::new(MemoryTier::Lite);
        assert_eq!(state.workspaces.len(), 3);
        let t1 = state.active_tab_id().unwrap();

        let tab = state.tab_mut(t1).unwrap();
        tab.navigate("https://example.com");
        tab.navigate("https://rust-lang.org");
        assert!(tab.can_go_back());
        assert!(!tab.can_go_forward());
        assert_eq!(tab.go_back(), Some("https://example.com"));
        assert!(tab.can_go_forward());
        assert_eq!(tab.go_forward(), Some("https://rust-lang.org"));

        let ws2 = state.workspaces[1].id;
        let t2 = state.switch_workspace(ws2, 10).unwrap();
        assert_ne!(t1, t2);
        assert!(state.tab(t1).unwrap().is_loaded_background());
        assert!(!state.tab(t2).unwrap().is_suspended());
    }

    #[test]
    fn close_and_reopen_closed_tab_and_split_view_invariants() {
        let mut state = BrowserState::new(MemoryTier::Lite);
        let t1 = state.open_tab("https://example.com", 5);
        let t2 = state.open_tab("https://docs.rs", 6);

        state.split.open_split(t1, t2, SplitOrientation::Horizontal);
        assert_eq!(state.visible_tab_ids(), vec![t1, t2]);
        state.split.set_ratio(0.95);
        assert_eq!(state.split.focused_tab(), Some(t1));
        state.split.swap_panes();
        assert_eq!(state.split.focused_tab(), Some(t1));

        state.close_tab(t2, 10);
        assert!(!state.split.is_active());
        let reopened = state.reopen_closed_tab(12).unwrap();
        assert_eq!(state.tab(reopened).unwrap().url, "https://docs.rs");
    }

    #[test]
    fn suspender_protects_visible_split_internal_and_pinned_tabs() {
        let mut state = BrowserState::new(MemoryTier::Lite);
        let ws = state.active_workspace;

        // Open internal zen://memory tab (protected)
        let internal_tab = state.open_tab_in_workspace(ws, "zen://memory", false, 10);
        // Open pinned tab (protected in Lite)
        let pinned_tab = state.open_tab_in_workspace(ws, "https://mail.example.com", false, 10);
        state.toggle_pin(pinned_tab);

        // Open two normal background tabs
        let bg_old = state.open_tab_in_workspace(ws, "https://old.example.com", false, 10);
        let bg_recent = state.open_tab_in_workspace(ws, "https://recent.example.com", false, 200);

        // Active tab + split secondary tab
        let active = state.active_tab_id().unwrap();
        let split_second = state.open_tab_in_workspace(ws, "https://split.example.com", false, 10);
        state
            .split
            .open_split(active, split_second, SplitOrientation::Horizontal);

        // At t = 250: Lite timeout is 180s. bg_old idle = 240s (>= 180s), bg_recent idle = 50s (< 180s).
        let victims = select_tabs_to_suspend(&state, 250, MemoryPressure::Normal);
        assert_eq!(victims, vec![bg_old]);
        assert!(!victims.contains(&internal_tab));
        assert!(!victims.contains(&pinned_tab));
        assert!(!victims.contains(&active));
        assert!(!victims.contains(&split_second));
        assert!(!victims.contains(&bg_recent));
    }

    #[test]
    fn suspender_enforces_lru_cap_and_critical_pressure() {
        let mut state = BrowserState::new(MemoryTier::Max); // max_loaded_inactive = 2, timeout = 45s
        let ws = state.active_workspace;

        let t1 = state.open_tab_in_workspace(ws, "https://1.example.com", false, 100);
        let t2 = state.open_tab_in_workspace(ws, "https://2.example.com", false, 105);
        let t3 = state.open_tab_in_workspace(ws, "https://3.example.com", false, 110);
        let t4 = state.open_tab_in_workspace(ws, "https://4.example.com", false, 115);

        // Only 15s elapsed since t1 (below 45s timeout), so cap=2 evicts t1 and t2!
        let victims = select_tabs_to_suspend(&state, 120, MemoryPressure::Normal);
        assert_eq!(victims, vec![t1, t2]);
        assert!(!victims.contains(&t3));
        assert!(!victims.contains(&t4));

        // Under Critical pressure, all 4 loaded background tabs are evicted immediately.
        let critical_victims = select_tabs_to_suspend(&state, 120, MemoryPressure::Critical);
        assert_eq!(critical_victims, vec![t1, t2, t3, t4]);
    }
}
