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

/// Compact pill badge with a colored status dot and label.
pub fn status_pill(ui: &mut egui::Ui, label: &str, tone: StatusTone) {
    let color = tone.color();
    Frame::new()
        .fill(SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_PILL))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.0, color);
                ui.label(RichText::new(label).small().color(TEXT_PRIMARY));
            });
        });
}

/// Elevated surface card with consistent padding, border, and corner radius.
pub fn card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(SURFACE_MAIN)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_LG))
        .inner_margin(Margin::same(SPACE_MD as i8))
        .show(ui, add_contents);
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
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_MD));
    ui.add_enabled(enabled, btn)
}

/// Banner for warnings, errors, or consent notices.
pub fn banner(ui: &mut egui::Ui, title: &str, body: &str, tone: StatusTone) {
    let accent = tone.color();
    Frame::new()
        .fill(SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0, accent))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::same(SPACE_MD as i8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = SPACE_SM / 2.0;
                ui.label(RichText::new(title).strong().color(accent));
                ui.label(RichText::new(body).color(TEXT_SECONDARY));
            });
        });
}

/// Custom-painted SkyPilot companion emblem reflecting live agent state.
pub fn companion_avatar(ui: &mut egui::Ui, tone: StatusTone, size: f32) {
    let color = tone.color();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let center = rect.center();
    let painter = ui.painter();
    let outer_r = size * 0.46;
    let inner_r = size * 0.24;

    painter.circle_filled(center, outer_r, SURFACE_ELEVATED);
    painter.circle_stroke(center, outer_r, Stroke::new(1.5, color));
    painter.circle_filled(
        center,
        inner_r * 1.35,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0x35),
    );
    painter.circle_filled(center, inner_r, color);
}

/// Tactile mode selector chip replacing generic dropdowns.
pub fn mode_chip(ui: &mut egui::Ui, selected: bool, title: &str, subtitle: &str) -> egui::Response {
    let fill = if selected { SURFACE_ELEVATED } else { SURFACE_MAIN };
    let border = if selected { ACCENT_PRIMARY } else { BORDER_SUBTLE };
    let title_color = if selected { ACCENT_PRIMARY } else { TEXT_PRIMARY };

    let frame = Frame::new()
        .fill(fill)
        .stroke(Stroke::new(if selected { 1.5 } else { 1.0 }, border))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::symmetric(10, 6));

    let resp = frame.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).strong().color(title_color));
            ui.label(RichText::new(subtitle).small().color(TEXT_SECONDARY));
        });
    });
    resp.response.interact(egui::Sense::click())
}
