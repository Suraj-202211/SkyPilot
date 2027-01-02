//! SkyPilot dark navy/blue design system: colors, spacing, radii, typography, and egui visuals.

use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Stroke, TextStyle, Visuals};

pub const BG_BASE: Color32 = Color32::from_rgb(0x0A, 0x0E, 0x17);
pub const SURFACE_MAIN: Color32 = Color32::from_rgb(0x11, 0x18, 0x26);
pub const SURFACE_ELEVATED: Color32 = Color32::from_rgb(0x18, 0x22, 0x33);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x26, 0x33, 0x4A);

pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(0x7A, 0xA8, 0xFF);
pub const SEMANTIC_SUCCESS: Color32 = Color32::from_rgb(0x5F, 0xD3, 0x9E);
pub const SEMANTIC_WARNING: Color32 = Color32::from_rgb(0xF2, 0xC0, 0x6B);
pub const SEMANTIC_ERROR: Color32 = Color32::from_rgb(0xF2, 0x71, 0x82);
pub const SEMANTIC_MUTED: Color32 = Color32::from_rgb(0x78, 0x86, 0x9E);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF2, 0xF5, 0xFB);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x9C, 0xA8, 0xBC);

pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;

pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 12;
pub const RADIUS_PILL: u8 = 255;

/// Apply SkyPilot's minimal dark navy/blue theme and typography scale to an `egui::Context`.
pub fn apply_skypilot_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
    style.spacing.button_padding = egui::vec2(SPACE_MD, 6.0);
    style.spacing.window_margin = Margin::same(SPACE_MD as i8);

    style.text_styles.insert(TextStyle::Heading, FontId::proportional(16.0));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(12.5));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5));

    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_BASE;
    visuals.window_fill = SURFACE_MAIN;
    visuals.extreme_bg_color = BG_BASE;
    visuals.faint_bg_color = SURFACE_ELEVATED;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LG);

    visuals.widgets.noninteractive.bg_fill = SURFACE_MAIN;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_MD);

    visuals.widgets.inactive.bg_fill = SURFACE_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_MD);

    visuals.widgets.hovered.bg_fill = SURFACE_ELEVATED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_MD);

    visuals.widgets.active.bg_fill = ACCENT_PRIMARY;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, BG_BASE);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_MD);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0x7A, 0xA8, 0xFF, 0x38);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);

    style.visuals = visuals;
    ctx.set_style(style);
}
