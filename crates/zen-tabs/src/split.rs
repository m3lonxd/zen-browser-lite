#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

use crate::tab::TabId;

/// Orientation of a split-view pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitOrientation {
    Horizontal,
    Vertical,
}

/// Which pane currently receives omnibar/navigation/shortcut focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitFocus {
    Primary,
    Secondary,
}

/// Split-view layout state for showing two tabs side-by-side or stacked.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum SplitViewLayout {
    #[default]
    None,
    Active {
        primary: TabId,
        secondary: TabId,
        orientation: SplitOrientation,
        ratio: f32,
        focus: SplitFocus,
    },
}

impl SplitViewLayout {
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Active { .. })
    }

    pub fn open_split(&mut self, primary: TabId, secondary: TabId, orientation: SplitOrientation) {
        if primary == secondary {
            *self = Self::None;
            return;
        }
        *self = Self::Active {
            primary,
            secondary,
            orientation,
            ratio: 0.5,
            focus: SplitFocus::Primary,
        };
    }

    pub fn close_split(&mut self) {
        *self = Self::None;
    }

    pub fn swap_panes(&mut self) {
        if let Self::Active {
            primary,
            secondary,
            focus,
            ..
        } = self
        {
            std::mem::swap(primary, secondary);
            *focus = match *focus {
                SplitFocus::Primary => SplitFocus::Secondary,
                SplitFocus::Secondary => SplitFocus::Primary,
            };
        }
    }

    pub fn toggle_orientation(&mut self) {
        if let Self::Active { orientation, .. } = self {
            *orientation = match *orientation {
                SplitOrientation::Horizontal => SplitOrientation::Vertical,
                SplitOrientation::Vertical => SplitOrientation::Horizontal,
            };
        }
    }

    pub fn set_ratio(&mut self, next: f32) {
        if let Self::Active { ratio, .. } = self {
            *ratio = next.clamp(0.2, 0.8);
        }
    }

    pub fn focused_tab(&self) -> Option<TabId> {
        match *self {
            Self::None => None,
            Self::Active {
                primary,
                secondary,
                focus,
                ..
            } => Some(match focus {
                SplitFocus::Primary => primary,
                SplitFocus::Secondary => secondary,
            }),
        }
    }

    pub fn set_focus(&mut self, next_focus: SplitFocus) {
        if let Self::Active { focus, .. } = self {
            *focus = next_focus;
        }
    }

    pub fn contains(&self, id: TabId) -> bool {
        match *self {
            Self::None => false,
            Self::Active {
                primary, secondary, ..
            } => primary == id || secondary == id,
        }
    }

    pub fn visible_ids(&self) -> Vec<TabId> {
        match *self {
            Self::None => Vec::new(),
            Self::Active {
                primary, secondary, ..
            } => vec![primary, secondary],
        }
    }
}
