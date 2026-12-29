//! SkyPilot dark-first design system: colors, spacing, radii, typography, and egui visuals.

use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Stroke, TextStyle, Visuals};

pub const BG_BASE: Color32 = Color32::from_rgb(0x0D, 0x0F, 0x13);
pub const SURFACE_MAIN: Color32 = Color32::from_rgb(0x15, 0x18, 0x1F);
pub const SURFACE_ELEVATED: Color32 = Color32::from_rgb(0x1C, 0x20, 0x29);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x28, 0x2E, 0x3A);

// FreeFall-inspired dark palette: canopy orange, sky blue, hold amber, cutaway red, landed green
pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(0xFF, 0x72, 0x46);
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(0x7E, 0xAF, 0xFF);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0x38, 0xC9, 0x8B);

pub const SEMANTIC_SUCCESS: Color32 = Color32::from_rgb(0x38, 0xC9, 0x8B);
pub const SEMANTIC_WARNING: Color32 = Color32::from_rgb(0xFF, 0xBB, 0x2E);
pub const SEMANTIC_ERROR: Color32 = Color32::from_rgb(0xFF, 0x55, 0x77);
pub const SEMANTIC_MUTED: Color32 = Color32::from_rgb(0x80, 0x88, 0x99);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF5, 0xF7, 0xFA);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x9A, 0xA3, 0xB2);

pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 24.0;
pub const SPACE_2XL: f32 = 32.0;

pub const RADIUS_SM: u8 = 6;
pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 12;
pub const RADIUS_PILL: u8 = 255;

/// Apply SkyPilot's dark-first visual theme and typography scale to an `egui::Context`.
pub fn apply_skypilot_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
    style.spacing.button_padding = egui::vec2(SPACE_MD, SPACE_SM);
    style.spacing.window_margin = Margin::same(SPACE_LG as i8);

    style.text_styles.insert(TextStyle::Heading, FontId::proportional(20.0));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));

    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_BASE;
    visuals.window_fill = SURFACE_MAIN;
    visuals.extreme_bg_color = BG_BASE;
    visuals.faint_bg_color = SURFACE_ELEVATED;
    visuals.window_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LG);

    visuals.widgets.noninteractive.bg_fill = SURFACE_MAIN;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_MD);

    visuals.widgets.inactive.bg_fill = SURFACE_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_MD);

    visuals.widgets.hovered.bg_fill = SURFACE_ELEVATED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_PRIMARY);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_MD);

    visuals.widgets.active.bg_fill = ACCENT_PRIMARY;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_PRIMARY);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, BG_BASE);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_MD);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0xFF, 0x72, 0x46, 0x40);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_PRIMARY);

    style.visuals = visuals;
    ctx.set_style(style);
}
