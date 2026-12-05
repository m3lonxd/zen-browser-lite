#![forbid(unsafe_code)]

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::net::Body;
use blitz_traits::shell::ShellProvider;
use cursor_icon::CursorIcon;

/// Navigation request emitted when a user clicks a link or submits an HTML form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavEvent {
    pub tab_id: u64,
    pub url: String,
}

/// Bridges Blitz link clicks and form submissions back to the browser tab controller.
pub struct ZenNavigationProvider {
    tab_id: u64,
    tx: Sender<NavEvent>,
}

impl ZenNavigationProvider {
    pub fn new(tab_id: u64, tx: Sender<NavEvent>) -> Self {
        Self { tab_id, tx }
    }
}

impl NavigationProvider for ZenNavigationProvider {
    fn navigate_to(&self, options: NavigationOptions) {
        let mut target = options.url;
        if options.method == http::Method::GET
            && let Body::Form(form_data) = options.document_resource
            && !form_data.is_empty()
        {
            let mut pairs = target.query_pairs_mut();
            pairs.clear();
            for entry in form_data.iter() {
                pairs.append_pair(&entry.name, entry.value.as_ref());
            }
        }
        let _ = self.tx.send(NavEvent {
            tab_id: self.tab_id,
            url: target.to_string(),
        });
    }
}

/// Bridges Blitz cursor, title, and repaint notifications to the GUI shell.
pub struct ZenShellProvider {
    cursor: Arc<Mutex<CursorIcon>>,
    window_title: Arc<Mutex<Option<String>>>,
    repaint_cb: Arc<dyn Fn() + Send + Sync>,
}

impl ZenShellProvider {
    pub fn new(
        cursor: Arc<Mutex<CursorIcon>>,
        window_title: Arc<Mutex<Option<String>>>,
        repaint_cb: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            cursor,
            window_title,
            repaint_cb,
        }
    }
}

impl ShellProvider for ZenShellProvider {
    fn request_redraw(&self) {
        (self.repaint_cb)();
    }

    fn set_cursor(&self, icon: CursorIcon) {
        if let Ok(mut guard) = self.cursor.lock() {
            *guard = icon;
        }
    }

    fn set_window_title(&self, title: String) {
        if let Ok(mut guard) = self.window_title.lock() {
            *guard = Some(title);
        }
    }
}
