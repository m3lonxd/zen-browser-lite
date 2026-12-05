#![forbid(unsafe_code)]

//! Pure Rust tab, workspace, split-view, and memory-aware tab suspender model.

pub mod split;
pub mod suspender;
pub mod tab;
pub mod workspace;

pub use split::{SplitFocus, SplitOrientation, SplitViewLayout};
pub use suspender::{UnloaderPolicy, select_tabs_to_suspend, select_tabs_with_policy};
pub use tab::{TabId, TabLifecycle, TabMeta, WorkspaceId};
pub use workspace::{BrowserState, Workspace};
