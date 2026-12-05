#![forbid(unsafe_code)]

use blitz_traits::events::{BlitzKeyEvent, KeyState, MouseEventButton, MouseEventButtons};
use eframe::egui::{self, Color32, Frame, Rect, RichText, Sense, Stroke, Vec2};
use keyboard_types::{Code, Key, Location, Modifiers};
use smol_str::SmolStr;
use zen_tabs::{SplitFocus, SplitOrientation, SplitViewLayout, TabId};

use crate::app::ZenApp;
use crate::theme::{
    ACCENT_DEFAULT, BG_SURFACE, BG_VIEWPORT, BORDER_HAIRLINE, TEXT_MUTED, to_egui_cursor,
};

pub fn render_viewport(app: &mut ZenApp, ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(BG_VIEWPORT))
        .show(ui, |ui| {
            let full_rect = ui.available_rect_before_wrap();
            if full_rect.width() <= 1.0 || full_rect.height() <= 1.0 {
                return;
            }

            match app.state.split {
                SplitViewLayout::None => {
                    if let Some(tid) = app.state.active_tab_id() {
                        app.last_viewport_size = (
                            full_rect.width().round().max(1.0) as u32,
                            full_rect.height().round().max(1.0) as u32,
                        );
                        render_pane(app, ui, tid, full_rect, false, true);
                    }
                }
                SplitViewLayout::Active {
                    primary,
                    secondary,
                    orientation,
                    ratio,
                    focus,
                } => {
                    let divider_thickness = 6.0;
                    let (rect_a, divider_rect, rect_b) = match orientation {
                        SplitOrientation::Horizontal => {
                            let usable_w = (full_rect.width() - divider_thickness).max(40.0);
                            let w_a = usable_w * ratio;
                            let ra = Rect::from_min_size(
                                full_rect.min,
                                Vec2::new(w_a, full_rect.height()),
                            );
                            let rd = Rect::from_min_size(
                                egui::pos2(ra.max.x, full_rect.min.y),
                                Vec2::new(divider_thickness, full_rect.height()),
                            );
                            let rb = Rect::from_min_max(
                                egui::pos2(rd.max.x, full_rect.min.y),
                                full_rect.max,
                            );
                            (ra, rd, rb)
                        }
                        SplitOrientation::Vertical => {
                            let usable_h = (full_rect.height() - divider_thickness).max(40.0);
                            let h_a = usable_h * ratio;
                            let ra = Rect::from_min_size(
                                full_rect.min,
                                Vec2::new(full_rect.width(), h_a),
                            );
                            let rd = Rect::from_min_size(
                                egui::pos2(full_rect.min.x, ra.max.y),
                                Vec2::new(full_rect.width(), divider_thickness),
                            );
                            let rb = Rect::from_min_max(
                                egui::pos2(full_rect.min.x, rd.max.y),
                                full_rect.max,
                            );
                            (ra, rd, rb)
                        }
                    };

                    app.last_viewport_size = (
                        rect_a.width().round().max(1.0) as u32,
                        rect_a.height().round().max(1.0) as u32,
                    );

                    render_pane(app, ui, primary, rect_a, true, focus == SplitFocus::Primary);
                    render_pane(
                        app,
                        ui,
                        secondary,
                        rect_b,
                        true,
                        focus == SplitFocus::Secondary,
                    );

                    // Interactive draggable Split View divider
                    let div_resp = ui.allocate_rect(divider_rect, Sense::click_and_drag());
                    ui.painter().rect_filled(
                        divider_rect,
                        0.0,
                        if div_resp.hovered() || div_resp.dragged() {
                            ACCENT_DEFAULT
                        } else {
                            BORDER_HAIRLINE
                        },
                    );
                    if div_resp.hovered() || div_resp.dragged() {
                        ui.ctx().set_cursor_icon(match orientation {
                            SplitOrientation::Horizontal => egui::CursorIcon::ResizeHorizontal,
                            SplitOrientation::Vertical => egui::CursorIcon::ResizeVertical,
                        });
                    }
                    if div_resp.dragged()
                        && let Some(pos) = div_resp.interact_pointer_pos()
                    {
                        let new_ratio = match orientation {
                            SplitOrientation::Horizontal => {
                                (pos.x - full_rect.min.x) / full_rect.width().max(1.0)
                            }
                            SplitOrientation::Vertical => {
                                (pos.y - full_rect.min.y) / full_rect.height().max(1.0)
                            }
                        };
                        app.state.split.set_ratio(new_ratio);
                    }
                }
            }
        });
}

fn render_pane(
    app: &mut ZenApp,
    ui: &mut egui::Ui,
    tab_id: TabId,
    rect: Rect,
    in_split: bool,
    is_focused: bool,
) {
    let ctx = ui.ctx().clone();
    let scale = ctx.pixels_per_point();
    let phys_w = (rect.width() * scale).round().max(1.0) as u32;
    let phys_h = (rect.height() * scale).round().max(1.0) as u32;

    if !app.views.contains_key(&tab_id) {
        app.ensure_tab_loaded(tab_id);
    }

    if let Some(view) = app.views.get_mut(&tab_id) {
        view.resize(phys_w, phys_h, scale);
        if let Some((pixels, w, h)) = view.render_if_dirty() {
            let color_image =
                egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixels);
            if let Some(tex) = app.textures.get_mut(&tab_id) {
                tex.set(color_image, egui::TextureOptions::LINEAR);
            } else {
                let handle = ctx.load_texture(
                    format!("zen_tab_{}", tab_id.0),
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                app.textures.insert(tab_id, handle);
            }
        }
    }

    let pane_id = ui.id().with(("zen_pane", tab_id.0));
    let response = ui.interact(rect, pane_id, Sense::click_and_drag());

    if let Some(tex) = app.textures.get(&tab_id) {
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter().rect_filled(rect, 0.0, BG_SURFACE);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Sayfa yükleniyor...",
            egui::FontId::proportional(16.0),
            TEXT_MUTED,
        );
    }

    // Loading progress bar at top of pane
    if app.loading_tabs.contains(&tab_id) {
        let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.6, 3.0));
        ui.painter().rect_filled(bar, 0.0, ACCENT_DEFAULT);
    }

    // Split focus border
    if in_split {
        let stroke = if is_focused {
            Stroke::new(2.0, ACCENT_DEFAULT)
        } else {
            Stroke::new(1.0, BORDER_HAIRLINE)
        };
        ui.painter()
            .rect_stroke(rect.shrink(1.0), 0.0, stroke, egui::StrokeKind::Inside);
    }

    // Focus pane on click when in split view
    if response.clicked()
        && in_split
        && let SplitViewLayout::Active {
            primary, secondary, ..
        } = app.state.split
    {
        if primary == tab_id {
            app.state.split.set_focus(SplitFocus::Primary);
        } else if secondary == tab_id {
            app.state.split.set_focus(SplitFocus::Secondary);
        }
        app.sync_omnibar_if_focused(tab_id);
    }

    // Forward mouse, scroll, and keyboard events to Blitz WebPageView
    let mut mods = Modifiers::empty();
    let mut buttons = MouseEventButtons::None;
    let mut hover_pos = None;
    let mut scroll_delta = Vec2::ZERO;
    let mut pointer_events = Vec::new();
    let mut key_events = Vec::new();

    let egui_wants_kb = ctx.egui_wants_keyboard_input();

    ctx.input(|i| {
        if i.modifiers.ctrl {
            mods.insert(Modifiers::CONTROL);
        }
        if i.modifiers.shift {
            mods.insert(Modifiers::SHIFT);
        }
        if i.modifiers.alt {
            mods.insert(Modifiers::ALT);
        }
        if i.pointer.primary_down() {
            buttons |= MouseEventButtons::Primary;
        }
        if i.pointer.secondary_down() {
            buttons |= MouseEventButtons::Secondary;
        }
        if i.pointer.middle_down() {
            buttons |= MouseEventButtons::Auxiliary;
        }
        hover_pos = i.pointer.hover_pos().filter(|p| rect.contains(*p));
        if hover_pos.is_some() {
            scroll_delta = i.smooth_scroll_delta;
        }

        for ev in &i.events {
            match ev {
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } if rect.contains(*pos) => {
                    pointer_events.push((*pos, *button, *pressed));
                }
                egui::Event::Text(text) if is_focused && !egui_wants_kb => {
                    if !text.is_empty() && !text.chars().all(char::is_control) {
                        key_events.push(BlitzKeyEvent {
                            key: Key::Character(text.clone()),
                            code: Code::Unidentified,
                            modifiers: mods,
                            location: Location::Standard,
                            is_auto_repeating: false,
                            is_composing: false,
                            state: KeyState::Pressed,
                            text: Some(SmolStr::new(text)),
                        });
                    }
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    ..
                } if is_focused && !egui_wants_kb => {
                    if let Some((k, c)) = map_egui_key(*key) {
                        key_events.push(BlitzKeyEvent {
                            key: k,
                            code: c,
                            modifiers: mods,
                            location: Location::Standard,
                            is_auto_repeating: *repeat,
                            is_composing: false,
                            state: KeyState::Pressed,
                            text: None,
                        });
                    }
                }
                _ => {}
            }
        }
    });

    if let Some(view) = app.views.get_mut(&tab_id) {
        if let Some(pos) = hover_pos {
            let lx = pos.x - rect.min.x;
            let ly = pos.y - rect.min.y;
            view.handle_pointer_move(lx, ly, buttons, mods);
            ctx.set_cursor_icon(to_egui_cursor(view.cursor_icon()));
        }

        for (pos, btn, pressed) in pointer_events {
            let lx = pos.x - rect.min.x;
            let ly = pos.y - rect.min.y;
            let b = match btn {
                egui::PointerButton::Primary => MouseEventButton::Main,
                egui::PointerButton::Secondary => MouseEventButton::Secondary,
                egui::PointerButton::Middle => MouseEventButton::Auxiliary,
                egui::PointerButton::Extra1 => MouseEventButton::Fourth,
                egui::PointerButton::Extra2 => MouseEventButton::Fifth,
            };
            if pressed {
                view.handle_mouse_down(lx, ly, b, buttons, mods);
            } else {
                view.handle_mouse_up(lx, ly, b, buttons, mods);
            }
        }

        if scroll_delta.x.abs() > 0.1 || scroll_delta.y.abs() > 0.1 {
            view.scroll_by(f64::from(scroll_delta.x), f64::from(scroll_delta.y));
        }

        for kev in key_events {
            view.handle_key_event(kev);
        }
    }

    if let Some(tab) = app.state.tab(tab_id)
        && tab.is_suspended()
    {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            RichText::new("💤 Uyutulmuş sekme uyandırılıyor...")
                .text()
                .to_owned(),
            egui::FontId::proportional(15.0),
            TEXT_MUTED,
        );
    }
}

fn map_egui_key(key: egui::Key) -> Option<(Key, Code)> {
    Some(match key {
        egui::Key::Enter => (Key::Enter, Code::Enter),
        egui::Key::Backspace => (Key::Backspace, Code::Backspace),
        egui::Key::Delete => (Key::Delete, Code::Delete),
        egui::Key::Tab => (Key::Tab, Code::Tab),
        egui::Key::Escape => (Key::Escape, Code::Escape),
        egui::Key::ArrowUp => (Key::ArrowUp, Code::ArrowUp),
        egui::Key::ArrowDown => (Key::ArrowDown, Code::ArrowDown),
        egui::Key::ArrowLeft => (Key::ArrowLeft, Code::ArrowLeft),
        egui::Key::ArrowRight => (Key::ArrowRight, Code::ArrowRight),
        egui::Key::Home => (Key::Home, Code::Home),
        egui::Key::End => (Key::End, Code::End),
        egui::Key::PageUp => (Key::PageUp, Code::PageUp),
        egui::Key::PageDown => (Key::PageDown, Code::PageDown),
        egui::Key::Space => (Key::Character(" ".to_string()), Code::Space),
        _ => return None,
    })
}
