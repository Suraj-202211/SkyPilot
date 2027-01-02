//! Reusable SkyPilot UI components built on `theme.rs`.

use crate::theme::{
    ACCENT_PRIMARY, BG_BASE, BORDER_SUBTLE, RADIUS_LG, RADIUS_MD, RADIUS_PILL, SEMANTIC_ERROR,
    SEMANTIC_MUTED, SEMANTIC_SUCCESS, SEMANTIC_WARNING, SPACE_MD, SPACE_SM, SURFACE_ELEVATED,
    SURFACE_MAIN, TEXT_PRIMARY, TEXT_SECONDARY,
};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    Success,
    Warning,
    Error,
    Working,
    Disconnected,
}

impl StatusTone {
    pub fn color(self) -> Color32 {
        match self {
            StatusTone::Success => SEMANTIC_SUCCESS,
            StatusTone::Warning => SEMANTIC_WARNING,
            StatusTone::Error => SEMANTIC_ERROR,
            StatusTone::Working => ACCENT_PRIMARY,
            StatusTone::Disconnected => SEMANTIC_MUTED,
        }
    }
}

/// Crisp vector paper-plane icon (SkyPilot identity & Send button).
pub fn paper_plane_icon(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let l = rect.left();
    let t = rect.top();
    let w = rect.width();
    let h = rect.height();
    let tip = egui::pos2(l + w * 0.94, t + h * 0.08);
    let left_wing = egui::pos2(l + w * 0.06, t + h * 0.44);
    let mid_inner = egui::pos2(l + w * 0.44, t + h * 0.56);
    let bottom_wing = egui::pos2(l + w * 0.58, t + h * 0.94);

    let painter = ui.painter();
    painter.add(egui::Shape::convex_polygon(
        vec![tip, left_wing, mid_inner],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![tip, mid_inner, bottom_wing],
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 205),
        Stroke::NONE,
    ));
}

/// Primary vibrant blue pill button with a crisp inline paper-plane icon before the label.
pub fn send_pill_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let fill = if enabled {
        Color32::from_rgb(0x1D, 0x5C, 0xD6)
    } else {
        Color32::from_rgb(0x18, 0x35, 0x6B)
    };
    let fg = if enabled {
        Color32::WHITE
    } else {
        Color32::from_rgb(0x8E, 0xA8, 0xD6)
    };
    let btn = egui::Button::new(RichText::new(format!("      {label}  ")).color(fg).strong())
        .fill(fill)
        .corner_radius(CornerRadius::same(RADIUS_PILL))
        .min_size(egui::vec2(86.0, 30.0));
    let resp = ui.add_enabled(enabled, btn);

    // Draw small paper-plane icon inside the left side of the pill before the label
    let rect = resp.rect;
    let icon_size = 13.0_f32;
    let l = rect.left() + 13.0;
    let t = rect.center().y - icon_size * 0.5;
    let tip = egui::pos2(l + icon_size * 0.94, t + icon_size * 0.08);
    let left_wing = egui::pos2(l + icon_size * 0.06, t + icon_size * 0.44);
    let mid_inner = egui::pos2(l + icon_size * 0.44, t + icon_size * 0.56);
    let bottom_wing = egui::pos2(l + icon_size * 0.58, t + icon_size * 0.94);

    let painter = ui.painter();
    painter.add(egui::Shape::convex_polygon(
        vec![tip, left_wing, mid_inner],
        fg,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![tip, mid_inner, bottom_wing],
        Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 205),
        Stroke::NONE,
    ));
    resp
}

/// Minimal solid status dot for the floating command panel (no glow or animation).
pub fn status_dot(ui: &mut egui::Ui, tone: StatusTone) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, tone.color());
}

/// Minimal floating command panel container.
pub fn panel_frame(border_color: Color32) -> Frame {
    Frame::new()
        .fill(SURFACE_MAIN)
        .stroke(Stroke::new(1.0_f32, border_color))
        .corner_radius(CornerRadius::same(RADIUS_LG))
        .inner_margin(Margin::same(SPACE_MD as i8))
}

/// Compact pill badge with a colored status dot and label.
pub fn status_pill(ui: &mut egui::Ui, label: &str, tone: StatusTone) {
    Frame::new()
        .fill(SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_PILL))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                status_dot(ui, tone);
                ui.label(RichText::new(label).small().color(TEXT_PRIMARY));
            });
        });
}

/// Primary accent button.
pub fn primary_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).color(BG_BASE).strong())
        .fill(ACCENT_PRIMARY)
        .corner_radius(CornerRadius::same(RADIUS_MD));
    ui.add_enabled(enabled, btn)
}

/// Secondary subtle button.
pub fn secondary_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).color(TEXT_PRIMARY))
        .fill(SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_MD));
    ui.add_enabled(enabled, btn)
}

/// Danger/stop button with subtle coral border.
pub fn stop_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).color(SEMANTIC_ERROR).strong())
        .fill(SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0_f32, SEMANTIC_ERROR))
        .corner_radius(CornerRadius::same(RADIUS_MD));
    ui.add_enabled(enabled, btn)
}

/// Compact inline notice for warnings, errors, or consent messages.
pub fn banner(ui: &mut egui::Ui, title: &str, body: &str, tone: StatusTone) {
    let accent = tone.color();
    Frame::new()
        .fill(SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0_f32, accent))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::same(SPACE_SM as i8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).small().strong().color(accent));
                ui.label(RichText::new(body).small().color(TEXT_SECONDARY));
            });
        });
}
