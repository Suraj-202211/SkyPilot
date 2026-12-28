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
