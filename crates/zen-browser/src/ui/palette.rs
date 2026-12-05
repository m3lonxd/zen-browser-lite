#![forbid(unsafe_code)]

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Vec2};
use zen_net::normalize_user_input;
use zen_tabs::{TabId, WorkspaceId};

use crate::app::ZenApp;
use crate::theme::{
    ACCENT_DEFAULT, BG_SURFACE, BG_SURFACE_HOVER, BORDER_HAIRLINE, TEXT_MUTED, TEXT_PRIMARY,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    SwitchTab(TabId),
    SwitchWorkspace(WorkspaceId),
    NavigateUrl(String),
    ToggleSplit,
    ToggleCompact,
    SuspendInactive,
    ToggleAdblock,
    ToggleMemoryTier,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub action: PaletteAction,
}

pub fn build_palette_items(app: &ZenApp, query: &str) -> Vec<PaletteItem> {
    let q = query.trim().to_ascii_lowercase();
    let mut items = Vec::new();

    // Built-in browser commands
    let commands = [
        (
            "Split View Aç / Kapat",
            "İki sekmeyi yan yana veya alt alta göster (Ctrl+Shift+S)",
            "Komut",
            PaletteAction::ToggleSplit,
        ),
        (
            "Kompakt Mod Aç / Kapat",
            "Dikey sekme kenar çubuğunu gizle/göster (Alt+S)",
            "Komut",
            PaletteAction::ToggleCompact,
        ),
        (
            "Arka Plan Sekmelerini Uyut",
            "Aktif olmayan tüm sekmelerin DOM belleğini hemen boşalt (Ctrl+Alt+Z)",
            "Bellek",
            PaletteAction::SuspendInactive,
        ),
        (
            "Reklam Engelleyiciyi Aç / Kapat",
            "Dahili saf Rust adblock kalkanını değiştir",
            "Gizlilik",
            PaletteAction::ToggleAdblock,
        ),
        (
            "Bellek Modu Değiştir (Lite ↔ Max)",
            "Otomatik uyutma agresifliğini değiştir",
            "Bellek",
            PaletteAction::ToggleMemoryTier,
        ),
        (
            "Bellek Monitörü",
            "zen://memory — Canlı PSS/RSS ve sekme ömrü tablosu",
            "Sayfa",
            PaletteAction::NavigateUrl("zen://memory".to_string()),
        ),
        (
            "Ayarlar",
            "zen://settings — Filtre klasörü ve bellek bütçesi",
            "Sayfa",
            PaletteAction::NavigateUrl("zen://settings".to_string()),
        ),
        (
            "Saf Rust Mimarisi Hakkında",
            "zen://about — Motor ve crate dökümü",
            "Sayfa",
            PaletteAction::NavigateUrl("zen://about".to_string()),
        ),
    ];

    for (title, sub, badge, act) in commands {
        if q.is_empty()
            || title.to_ascii_lowercase().contains(&q)
            || sub.to_ascii_lowercase().contains(&q)
        {
            items.push(PaletteItem {
                title: title.to_string(),
                subtitle: sub.to_string(),
                badge: badge.to_string(),
                action: act,
            });
        }
    }

    // Open tabs across all workspaces
    for tab in &app.state.tabs {
        let ws_name = app
            .state
            .workspace(tab.workspace_id)
            .map(|w| w.name.as_str())
            .unwrap_or("Genel");
        let title = tab.display_title();
        if q.is_empty()
            || title.to_ascii_lowercase().contains(&q)
            || tab.url.to_ascii_lowercase().contains(&q)
            || ws_name.to_ascii_lowercase().contains(&q)
        {
            let badge = if tab.is_suspended() {
                format!("{ws_name} · 💤")
            } else {
                ws_name.to_string()
            };
            items.push(PaletteItem {
                title: title.to_string(),
                subtitle: tab.url.clone(),
                badge,
                action: PaletteAction::SwitchTab(tab.id),
            });
        }
    }

    // Workspaces
    for ws in &app.state.workspaces {
        if q.is_empty() || ws.name.to_ascii_lowercase().contains(&q) {
            items.push(PaletteItem {
                title: format!("{} {}", ws.icon, ws.name),
                subtitle: "Çalışma alanına geç".to_string(),
                badge: "Alan".to_string(),
                action: PaletteAction::SwitchWorkspace(ws.id),
            });
        }
    }

    // Direct URL or search fallback when query is non-empty
    if !query.trim().is_empty() {
        let normalized = normalize_user_input(query);
        items.push(PaletteItem {
            title: format!("Git / Ara: {}", query.trim()),
            subtitle: normalized.clone(),
            badge: "Web".to_string(),
            action: PaletteAction::NavigateUrl(normalized),
        });
    }

    items
}

pub fn render_palette(app: &mut ZenApp, ctx: &egui::Context) {
    let items = build_palette_items(app, &app.palette_query);
    if items.is_empty() {
        app.palette_selected = 0;
    } else if app.palette_selected >= items.len() {
        app.palette_selected = items.len() - 1;
    }

    let mut chosen: Option<PaletteAction> = None;

    egui::Window::new("Komut Paleti")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 68.0])
        .fixed_size([560.0, 380.0])
        .show(ctx, |ui| {
            let input_resp = ui.add_sized(
                Vec2::new(ui.available_width(), 34.0),
                egui::TextEdit::singleline(&mut app.palette_query)
                    .hint_text("Sekme, çalışma alanı, komut ara veya URL yaz...")
                    .margin(Margin::symmetric(10, 8)),
            );

            if app.focus_palette_requested {
                input_resp.request_focus();
                app.focus_palette_requested = false;
            }

            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) && !items.is_empty() {
                app.palette_selected = (app.palette_selected + 1) % items.len();
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) && !items.is_empty() {
                app.palette_selected = (app.palette_selected + items.len() - 1) % items.len();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Enter))
                && let Some(item) = items.get(app.palette_selected)
            {
                chosen = Some(item.action.clone());
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .max_height(310.0)
                .show(ui, |ui| {
                    for (idx, item) in items.iter().enumerate() {
                        let selected = idx == app.palette_selected;
                        let fill = if selected {
                            BG_SURFACE_HOVER
                        } else {
                            BG_SURFACE
                        };
                        let stroke = if selected {
                            Stroke::new(1.0, ACCENT_DEFAULT)
                        } else {
                            Stroke::new(1.0, BORDER_HAIRLINE)
                        };

                        let resp = Frame::NONE
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&item.title)
                                                .size(13.0)
                                                .strong()
                                                .color(TEXT_PRIMARY),
                                        );
                                        ui.label(
                                            RichText::new(&item.subtitle)
                                                .size(11.0)
                                                .color(TEXT_MUTED),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(&item.badge)
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(165, 180, 252)),
                                            );
                                        },
                                    );
                                });
                            })
                            .response
                            .interact(egui::Sense::click());

                        if resp.clicked() {
                            chosen = Some(item.action.clone());
                        }
                        ui.add_space(4.0);
                    }
                });
        });

    if let Some(act) = chosen {
        app.palette_open = false;
        match act {
            PaletteAction::SwitchTab(tid) => app.select_or_wake_tab(tid),
            PaletteAction::SwitchWorkspace(ws) => app.switch_workspace(ws),
            PaletteAction::NavigateUrl(url) => {
                if let Some(tid) = app.state.active_tab_id() {
                    app.navigate_tab(tid, &url, true);
                } else {
                    app.open_new_tab(&url);
                }
            }
            PaletteAction::ToggleSplit => app.toggle_split_view(),
            PaletteAction::ToggleCompact => {
                app.state.compact_mode = !app.state.compact_mode;
            }
            PaletteAction::SuspendInactive => {
                let _ = app.suspend_all_inactive();
            }
            PaletteAction::ToggleAdblock => {
                app.adblock.toggle();
            }
            PaletteAction::ToggleMemoryTier => {
                app.state.tier = app.state.tier.toggle();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zen_memory::MemoryTier;

    #[test]
    fn palette_filters_commands_tabs_and_falls_back_to_web() {
        let app = ZenApp::new(egui::Context::default(), None, MemoryTier::Lite);
        let mem_results = build_palette_items(&app, "bellek");
        assert!(
            mem_results.iter().any(
                |i| matches!(i.action, PaletteAction::NavigateUrl(ref u) if u == "zen://memory")
            )
        );

        let web_results = build_palette_items(&app, "rust-lang.org");
        assert!(web_results.iter().any(
            |i| matches!(i.action, PaletteAction::NavigateUrl(ref u) if u == "https://rust-lang.org")
        ));
    }
}
