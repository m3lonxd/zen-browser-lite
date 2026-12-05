#![forbid(unsafe_code)]

use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2};
use zen_adblock::extract_normalized_host;
use zen_memory::{MemoryPressure, format_bytes};

use crate::app::ZenApp;
use crate::theme::{
    ACCENT_DEFAULT, BG_SURFACE, BG_TOOLBAR, BORDER_HAIRLINE, COLOR_CRIT, COLOR_OK, COLOR_WARN,
    TEXT_MUTED, TEXT_PRIMARY,
};

pub fn render_topbar(app: &mut ZenApp, ui: &mut egui::Ui) {
    let focused_id = app.state.active_tab_id();
    let (can_back, can_fwd, current_url) = focused_id
        .and_then(|tid| app.state.tab(tid))
        .map(|t| (t.can_go_back(), t.can_go_forward(), t.url.clone()))
        .unwrap_or((false, false, String::new()));

    egui::Panel::top("zen_topbar")
        .resizable(false)
        .exact_size(44.0)
        .frame(
            Frame::NONE
                .fill(BG_TOOLBAR)
                .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                .inner_margin(Margin::symmetric(10, 7)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        can_back,
                        egui::Button::new("←").min_size(Vec2::new(28.0, 28.0)),
                    )
                    .on_hover_text("Geri (Alt+←)")
                    .clicked()
                    && let Some(tid) = focused_id
                {
                    app.go_back(tid);
                }

                if ui
                    .add_enabled(
                        can_fwd,
                        egui::Button::new("→").min_size(Vec2::new(28.0, 28.0)),
                    )
                    .on_hover_text("İleri (Alt+→)")
                    .clicked()
                    && let Some(tid) = focused_id
                {
                    app.go_forward(tid);
                }

                if ui
                    .add(egui::Button::new("↻").min_size(Vec2::new(28.0, 28.0)))
                    .on_hover_text("Yenile (Ctrl+R)")
                    .clicked()
                    && let Some(tid) = focused_id
                {
                    app.reload_tab(tid);
                }

                if ui
                    .add(egui::Button::new("⌂").min_size(Vec2::new(28.0, 28.0)))
                    .on_hover_text("Yeni Sekme")
                    .clicked()
                    && let Some(tid) = focused_id
                {
                    app.navigate_tab(tid, "zen://newtab", true);
                }

                // Right-side controls first using available width estimation
                let right_controls_width = 390.0;
                let omnibar_w = (ui.available_width() - right_controls_width).max(160.0);

                let security_badge = if current_url.starts_with("https://") {
                    "🔒"
                } else if current_url.starts_with("zen://") {
                    "⚡"
                } else {
                    "🌐"
                };
                ui.label(RichText::new(security_badge).size(13.0).color(TEXT_MUTED));

                let omnibar_resp = ui.add_sized(
                    Vec2::new(omnibar_w, 28.0),
                    egui::TextEdit::singleline(&mut app.omnibar_text)
                        .hint_text("URL yazın veya DuckDuckGo'da arayın (Ctrl+L)...")
                        .margin(Margin::symmetric(8, 5)),
                );
                if app.focus_omnibar_requested {
                    omnibar_resp.request_focus();
                    app.focus_omnibar_requested = false;
                }
                if omnibar_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let input_val = app.omnibar_text.clone();
                    if let Some(tid) = focused_id {
                        app.navigate_tab(tid, &input_val, true);
                    } else {
                        app.open_new_tab(&input_val);
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Live Memory & Tier Pill
                    let pressure = app.memory.pressure(app.state.tier);
                    let mem_color = match pressure {
                        MemoryPressure::Normal => COLOR_OK,
                        MemoryPressure::Elevated => COLOR_WARN,
                        MemoryPressure::Critical => COLOR_CRIT,
                    };
                    let mem_str = format!(
                        "{} · {}",
                        format_bytes(app.memory.effective_bytes()),
                        app.state.tier.label()
                    );
                    let mem_btn = ui
                        .add(
                            egui::Button::new(RichText::new(mem_str).size(11.5).color(mem_color))
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                                .corner_radius(CornerRadius::same(7))
                                .min_size(Vec2::new(96.0, 28.0)),
                        )
                        .on_hover_text("Sol tık: zen://memory · Sağ tık: Lite/Max mod değiş");
                    if mem_btn.clicked() {
                        if let Some(tid) = focused_id {
                            app.navigate_tab(tid, "zen://memory", true);
                        }
                    } else if mem_btn.secondary_clicked() {
                        app.state.tier = app.state.tier.toggle();
                    }

                    // Manual Suspend Inactive Button
                    if ui
                        .add(
                            egui::Button::new(RichText::new("💤").size(12.5))
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                                .min_size(Vec2::new(30.0, 28.0)),
                        )
                        .on_hover_text("Arka Plan Sekmelerini Hemen Uyut (Ctrl+Alt+Z)")
                        .clicked()
                    {
                        let _ = app.suspend_all_inactive();
                    }

                    // Split View Controls
                    let split_active = app.state.split.is_active();
                    if split_active {
                        if ui
                            .add(
                                egui::Button::new("⇄")
                                    .fill(BG_SURFACE)
                                    .min_size(Vec2::new(28.0, 28.0)),
                            )
                            .on_hover_text("Split Panelleri Değiştir")
                            .clicked()
                        {
                            app.state.split.swap_panes();
                        }
                        if ui
                            .add(
                                egui::Button::new("⬓")
                                    .fill(BG_SURFACE)
                                    .min_size(Vec2::new(28.0, 28.0)),
                            )
                            .on_hover_text("Yatay / Dikey Bölme Değiştir")
                            .clicked()
                        {
                            app.state.split.toggle_orientation();
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("◫").size(13.0))
                                .fill(if split_active {
                                    ACCENT_DEFAULT
                                } else {
                                    BG_SURFACE
                                })
                                .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                                .min_size(Vec2::new(30.0, 28.0)),
                        )
                        .on_hover_text("Split View Aç/Kapat (Ctrl+Shift+S)")
                        .clicked()
                    {
                        app.toggle_split_view();
                    }

                    // Adblock Shield Pill
                    let tab_blocked = focused_id
                        .map(|tid| app.adblock.tab_stats(tid.0).blocked_count)
                        .unwrap_or(0);
                    let shield_enabled = app.adblock.is_enabled();
                    let shield_color = if shield_enabled { COLOR_OK } else { TEXT_MUTED };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("🛡 {tab_blocked}"))
                                    .size(11.5)
                                    .color(shield_color),
                            )
                            .fill(BG_SURFACE)
                            .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(56.0, 28.0)),
                        )
                        .on_hover_text("Zen Adblock Kalkanı")
                        .clicked()
                    {
                        app.shield_popover_open = !app.shield_popover_open;
                    }

                    // Command Palette Trigger
                    if ui
                        .add(
                            egui::Button::new(RichText::new("⌘K").size(11.5).color(TEXT_PRIMARY))
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0, BORDER_HAIRLINE))
                                .min_size(Vec2::new(34.0, 28.0)),
                        )
                        .on_hover_text("Komut Paleti (Ctrl+K)")
                        .clicked()
                    {
                        app.palette_open = true;
                        app.palette_query.clear();
                        app.palette_selected = 0;
                        app.focus_palette_requested = true;
                    }
                });
            });
        });
}

pub fn render_shield_popover(app: &mut ZenApp, ctx: &egui::Context) {
    let focused_id = app.state.active_tab_id();
    let current_url = focused_id
        .and_then(|tid| app.state.tab(tid))
        .map(|t| t.url.clone())
        .unwrap_or_default();
    let host = extract_normalized_host(&current_url);

    let mut open = app.shield_popover_open;
    egui::Window::new("Zen Adblock Kalkanı")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::RIGHT_TOP, [-14.0, 52.0])
        .fixed_size([340.0, 260.0])
        .show(ctx, |ui| {
            let enabled = app.adblock.is_enabled();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if enabled {
                        "Kalkan Aktif"
                    } else {
                        "Kalkan Devre Dışı"
                    })
                    .strong()
                    .color(if enabled { COLOR_OK } else { COLOR_WARN }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(if enabled { "Duraklat" } else { "Etkinleştir" })
                        .clicked()
                    {
                        app.adblock.toggle();
                    }
                });
            });

            if let Some(ref h) = host {
                let allowlisted = app.adblock.is_host_allowlisted(h);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Site: {h}"))
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if allowlisted {
                            "İzin Listesinden Çıkar"
                        } else {
                            "Bu Siteye İzin Ver"
                        };
                        if ui.small_button(label).clicked() {
                            if allowlisted {
                                app.adblock.remove_allowlist_host(h);
                            } else {
                                app.adblock.allowlist_host(h);
                            }
                        }
                    });
                });
            }

            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Toplam engellenen: {} ({} kural)",
                    app.adblock.total_blocked(),
                    app.adblock.rule_count()
                ))
                .size(11.5)
                .color(TEXT_MUTED),
            );
            ui.add_space(4.0);

            if let Some(tid) = focused_id {
                let stats = app.adblock.tab_stats(tid.0);
                if stats.recent.is_empty() {
                    ui.label(RichText::new("Bu sekmede engellenen istek yok.").color(TEXT_MUTED));
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(140.0)
                        .show(ui, |ui| {
                            for item in stats.recent.iter().rev() {
                                ui.label(
                                    RichText::new(format!("[{}] {}", item.request_type, item.url))
                                        .size(11.0)
                                        .color(TEXT_PRIMARY),
                                );
                            }
                        });
                }
            }
        });
    app.shield_popover_open = open;
}
