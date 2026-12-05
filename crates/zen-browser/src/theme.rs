#![forbid(unsafe_code)]

use egui::{Color32, CornerRadius, Stroke, Visuals};

pub const BG_SIDEBAR: Color32 = Color32::from_rgb(17, 18, 21);
pub const BG_TOOLBAR: Color32 = Color32::from_rgb(23, 25, 31);
pub const BG_SURFACE: Color32 = Color32::from_rgb(31, 36, 48);
pub const BG_SURFACE_HOVER: Color32 = Color32::from_rgb(40, 46, 61);
pub const BG_VIEWPORT: Color32 = Color32::from_rgb(13, 14, 17);
pub const BORDER_HAIRLINE: Color32 = Color32::from_rgb(40, 44, 56);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(235, 238, 245);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(142, 150, 168);
pub const ACCENT_DEFAULT: Color32 = Color32::from_rgb(98, 135, 245);
pub const COLOR_OK: Color32 = Color32::from_rgb(110, 231, 183);
pub const COLOR_WARN: Color32 = Color32::from_rgb(252, 211, 77);
pub const COLOR_CRIT: Color32 = Color32::from_rgb(248, 113, 113);

pub fn apply_zen_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_TOOLBAR;
    visuals.panel_fill = BG_SIDEBAR;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.extreme_bg_color = BG_VIEWPORT;
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0, BORDER_HAIRLINE);

    visuals.widgets.noninteractive.bg_fill = BG_SIDEBAR;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_HAIRLINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_HAIRLINE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_SURFACE;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_DEFAULT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = ACCENT_DEFAULT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_DEFAULT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(98, 135, 245, 70);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_DEFAULT);

    ctx.set_visuals(visuals);
}

pub fn to_egui_cursor(icon: cursor_icon::CursorIcon) -> egui::CursorIcon {
    use cursor_icon::CursorIcon as C;
    match icon {
        C::Pointer => egui::CursorIcon::PointingHand,
        C::Text => egui::CursorIcon::Text,
        C::Crosshair => egui::CursorIcon::Crosshair,
        C::Wait => egui::CursorIcon::Wait,
        C::Progress => egui::CursorIcon::Progress,
        C::Help => egui::CursorIcon::Help,
        C::NotAllowed => egui::CursorIcon::NotAllowed,
        C::Grab => egui::CursorIcon::Grab,
        C::Grabbing => egui::CursorIcon::Grabbing,
        C::Move => egui::CursorIcon::Move,
        C::EwResize | C::ColResize => egui::CursorIcon::ResizeHorizontal,
        C::NsResize | C::RowResize => egui::CursorIcon::ResizeVertical,
        C::ZoomIn => egui::CursorIcon::ZoomIn,
        C::ZoomOut => egui::CursorIcon::ZoomOut,
        _ => egui::CursorIcon::Default,
    }
}
