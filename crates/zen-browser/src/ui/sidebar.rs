#![forbid(unsafe_code)]

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2,
};
use zen_tabs::{SplitViewLayout, TabId, WorkspaceId};

use crate::app::ZenApp;
use crate::theme::{
    ACCENT_DEFAULT, BG_SIDEBAR, BG_SURFACE, BG_SURFACE_HOVER, BORDER_HAIRLINE, TEXT_MUTED,
    TEXT_PRIMARY,
};

enum SidebarAction {
    NewTab,
    SelectTab(TabId),
    CloseTab(TabId),
    TogglePin(TabId),
    SplitTab(TabId),
    SuspendTab(TabId),
    SwitchWorkspace(WorkspaceId),
    CreateWorkspace(String),
    ToggleCompact,
}

pub fn render_sidebar(app: &mut ZenApp, ui: &mut egui::Ui) {
    if app.state.compact_mode {
        egui::Panel::left("zen_compact_rail")
            .resizable(false)
            .exact_size(18.0)
            .frame(
                Frame::NONE
                    .fill(BG_SIDEBAR)
                    .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                    .inner_margin(Margin::symmetric(2, 8)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    if ui
                        .button(RichText::new("»").size(13.0).color(TEXT_MUTED))
                        .on_hover_text("Kenar Çubuğunu Göster (Alt+S / Ctrl+B)")
                        .clicked()
                    {
                        app.state.compact_mode = false;
                    }
                });
            });
        return;
    }

    let mut action: Option<SidebarAction> = None;

    let active_ws = app.state.active_workspace().clone();
    let ws_accent = Color32::from_rgb(
        active_ws.accent_rgb[0],
        active_ws.accent_rgb[1],
        active_ws.accent_rgb[2],
    );

    egui::Panel::left("zen_sidebar")
        .resizable(false)
        .exact_size(242.0)
        .frame(
            Frame::NONE
                .fill(BG_SIDEBAR)
                .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                .inner_margin(Margin::same(10)),
        )
        .show(ui, |ui| {
            // Top Brand & New Tab Header
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("◉ Zen Lite")
                        .size(14.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button("◧")
                        .on_hover_text("Kompakt Mod (Alt+S)")
                        .clicked()
                    {
                        action = Some(SidebarAction::ToggleCompact);
                    }
                    if ui
                        .small_button("+")
                        .on_hover_text("Yeni Sekme (Ctrl+T)")
                        .clicked()
                    {
                        action = Some(SidebarAction::NewTab);
                    }
                });
            });

            ui.add_space(8.0);

            // Pinned Essentials Grid
            let pinned: Vec<_> = app
                .state
                .pinned_tabs_in_workspace(active_ws.id)
                .into_iter()
                .map(|t| {
                    (
                        t.id,
                        t.display_title().to_string(),
                        t.short_host(),
                        t.is_suspended(),
                    )
                })
                .collect();

            if !pinned.is_empty() {
                ui.label(RichText::new("SABİTLENENLER").size(10.0).color(TEXT_MUTED));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (tid, title, host, suspended) in pinned {
                        let is_active = app.state.visible_tab_ids().contains(&tid);
                        let fill = if is_active {
                            BG_SURFACE_HOVER
                        } else {
                            BG_SURFACE
                        };
                        let stroke = if is_active {
                            Stroke::new(1.2, ws_accent)
                        } else {
                            Stroke::new(1.0, BORDER_HAIRLINE)
                        };
                        let label = if suspended {
                            format!("💤 {}", short_label(&host, 9))
                        } else {
                            short_label(&host, 11)
                        };
                        let btn = egui::Button::new(RichText::new(label).size(11.5))
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(66.0, 28.0));
                        let resp = ui.add(btn).on_hover_text(title);
                        if resp.clicked() {
                            action = Some(SidebarAction::SelectTab(tid));
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Sabitlemeyi Kaldır").clicked() {
                                action = Some(SidebarAction::TogglePin(tid));
                                ui.close();
                            }
                            if ui.button("Split View'da Aç").clicked() {
                                action = Some(SidebarAction::SplitTab(tid));
                                ui.close();
                            }
                            if ui.button("Sekmeyi Kapat").clicked() {
                                action = Some(SidebarAction::CloseTab(tid));
                                ui.close();
                            }
                        });
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
            }

            // Active Workspace Title
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} {}", active_ws.icon, active_ws.name))
                        .size(12.0)
                        .strong()
                        .color(ws_accent),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let count = app.state.tabs_in_workspace(active_ws.id).len();
                    ui.label(
                        RichText::new(format!("{count} sekme"))
                            .size(10.5)
                            .color(TEXT_MUTED),
                    );
                });
            });
            ui.add_space(4.0);

            // Vertical Unpinned Tab List (leaves space at bottom for Workspace Switcher)
            let reserved_bottom = if app.new_ws_open { 86.0 } else { 44.0 };
            let list_height = (ui.available_height() - reserved_bottom).max(80.0);

            egui::ScrollArea::vertical()
                .max_height(list_height)
                .show(ui, |ui| {
                    let visible = app.state.visible_tab_ids();
                    let focused = app.state.active_tab_id();
                    let unpinned: Vec<_> = app
                        .state
                        .unpinned_tabs_in_workspace(active_ws.id)
                        .into_iter()
                        .map(|t| {
                            (
                                t.id,
                                t.display_title().to_string(),
                                t.short_host(),
                                t.is_suspended(),
                                t.is_internal(),
                            )
                        })
                        .collect();

                    for (tid, title, host, suspended, internal) in unpinned {
                        let is_focused = focused == Some(tid);
                        let is_visible = visible.contains(&tid);
                        let split_tag = match app.state.split {
                            SplitViewLayout::Active {
                                primary, secondary, ..
                            } => {
                                if primary == tid {
                                    Some("L")
                                } else if secondary == tid {
                                    Some("R")
                                } else {
                                    None
                                }
                            }
                            SplitViewLayout::None => None,
                        };

                        let row_fill = if is_focused {
                            BG_SURFACE_HOVER
                        } else if is_visible {
                            BG_SURFACE
                        } else {
                            Color32::TRANSPARENT
                        };
                        let row_stroke = if is_focused {
                            Stroke::new(1.0, ws_accent)
                        } else {
                            Stroke::NONE
                        };

                        Frame::NONE
                            .fill(row_fill)
                            .stroke(row_stroke)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let prefix = if suspended {
                                        "💤 "
                                    } else if app.loading_tabs.contains(&tid) {
                                        "⏳ "
                                    } else if let Some(side) = split_tag {
                                        if side == "L" { "◧ " } else { "◨ " }
                                    } else {
                                        "• "
                                    };
                                    let text_color =
                                        if suspended { TEXT_MUTED } else { TEXT_PRIMARY };
                                    let label_str = format!("{prefix}{}", short_label(&title, 22));
                                    let tab_btn = ui.add_sized(
                                        Vec2::new(166.0, 20.0),
                                        egui::Button::new(
                                            RichText::new(label_str).size(12.0).color(text_color),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                    );
                                    let tab_resp =
                                        tab_btn.on_hover_text(format!("{title}\n{host}"));
                                    if tab_resp.clicked() {
                                        action = Some(SidebarAction::SelectTab(tid));
                                    }
                                    tab_resp.context_menu(|ui| {
                                        if ui.button("Sabitle (Essential)").clicked() {
                                            action = Some(SidebarAction::TogglePin(tid));
                                            ui.close();
                                        }
                                        if ui.button("Split View'da Aç").clicked() {
                                            action = Some(SidebarAction::SplitTab(tid));
                                            ui.close();
                                        }
                                        if !is_visible
                                            && !suspended
                                            && !internal
                                            && ui.button("Uyut (RAM Boşalt)").clicked()
                                        {
                                            action = Some(SidebarAction::SuspendTab(tid));
                                            ui.close();
                                        }
                                        if ui.button("Kapat").clicked() {
                                            action = Some(SidebarAction::CloseTab(tid));
                                            ui.close();
                                        }
                                    });

                                    if ui
                                        .small_button(
                                            RichText::new("×").size(12.0).color(TEXT_MUTED),
                                        )
                                        .on_hover_text("Sekmeyi Kapat")
                                        .clicked()
                                    {
                                        action = Some(SidebarAction::CloseTab(tid));
                                    }
                                });
                            });
                        ui.add_space(2.0);
                    }
                });

            // Bottom Workspace Switcher
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    for ws in &app.state.workspaces {
                        let is_curr = ws.id == active_ws.id;
                        let acc =
                            Color32::from_rgb(ws.accent_rgb[0], ws.accent_rgb[1], ws.accent_rgb[2]);
                        let btn = egui::Button::new(RichText::new(&ws.icon).size(13.0))
                            .fill(if is_curr {
                                BG_SURFACE_HOVER
                            } else {
                                BG_SURFACE
                            })
                            .stroke(if is_curr {
                                Stroke::new(1.5, acc)
                            } else {
                                Stroke::new(1.0, BORDER_HAIRLINE)
                            })
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(30.0, 28.0));
                        if ui.add(btn).on_hover_text(&ws.name).clicked() {
                            action = Some(SidebarAction::SwitchWorkspace(ws.id));
                        }
                    }

                    if ui
                        .add(
                            egui::Button::new(RichText::new("+").size(13.0))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                                .min_size(Vec2::new(26.0, 28.0)),
                        )
                        .on_hover_text("Yeni Çalışma Alanı")
                        .clicked()
                    {
                        app.new_ws_open = !app.new_ws_open;
                    }
                });

                if app.new_ws_open {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let edit = ui.add_sized(
                            Vec2::new(150.0, 24.0),
                            egui::TextEdit::singleline(&mut app.new_ws_name)
                                .hint_text("Alan adı..."),
                        );
                        let enter =
                            edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (ui.small_button("Ekle").clicked() || enter)
                            && !app.new_ws_name.trim().is_empty()
                        {
                            action = Some(SidebarAction::CreateWorkspace(
                                app.new_ws_name.trim().to_string(),
                            ));
                        }
                    });
                }

                ui.separator();
            });
        });

    if let Some(act) = action {
        match act {
            SidebarAction::NewTab => app.open_new_tab("zen://newtab"),
            SidebarAction::SelectTab(tid) => app.select_or_wake_tab(tid),
            SidebarAction::CloseTab(tid) => app.close_tab(tid),
            SidebarAction::TogglePin(tid) => {
                app.state.toggle_pin(tid);
            }
            SidebarAction::SplitTab(tid) => app.open_tab_in_split(tid),
            SidebarAction::SuspendTab(tid) => app.suspend_tab(tid),
            SidebarAction::SwitchWorkspace(ws) => app.switch_workspace(ws),
            SidebarAction::CreateWorkspace(name) => {
                let ws = app.state.new_workspace(
                    name,
                    "📁",
                    [ACCENT_DEFAULT.r(), ACCENT_DEFAULT.g(), ACCENT_DEFAULT.b()],
                );
                app.new_ws_name.clear();
                app.new_ws_open = false;
                app.switch_workspace(ws);
            }
            SidebarAction::ToggleCompact => {
                app.state.compact_mode = !app.state.compact_mode;
            }
        }
    }
}

fn short_label(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}
