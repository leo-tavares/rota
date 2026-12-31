use eframe::egui::{self, Color32, FontFamily, FontId, Margin, Stroke, TextStyle, Vec2};

pub const PANEL: Color32 = Color32::from_rgb(23, 29, 39);
pub const SURFACE: Color32 = Color32::from_rgb(28, 36, 48);
pub const INPUT: Color32 = Color32::from_rgb(18, 24, 34);
pub const BORDER: Color32 = Color32::from_rgb(50, 62, 81);
pub const TEXT: Color32 = Color32::from_rgb(231, 237, 246);
pub const MUTED: Color32 = Color32::from_rgb(164, 178, 200);
pub const ACCENT: Color32 = Color32::from_rgb(111, 190, 255);
pub const SUCCESS: Color32 = Color32::from_rgb(113, 217, 166);
pub const WARNING: Color32 = Color32::from_rgb(251, 200, 120);
pub const ERROR: Color32 = Color32::from_rgb(255, 148, 148);

pub fn apply(context: &egui::Context) {
    context.set_theme(egui::Theme::Dark);
    let mut style = (*context.style()).clone();
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = PANEL;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = INPUT;
    visuals.faint_bg_color = SURFACE;
    visuals.selection.bg_fill = Color32::from_rgb(45, 80, 113);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = ERROR;
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        widget.bg_fill = SURFACE;
        widget.weak_bg_fill = SURFACE;
        widget.bg_stroke = Stroke::new(1.0_f32, BORDER);
        widget.corner_radius = 5.into();
    }
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 55, 74);
    visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 7.0);
    style.spacing.button_padding = Vec2::new(9.0, 5.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.interact_size.y = 26.0;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(19.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    context.set_style_of(egui::Theme::Dark, style);
}

pub fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).strong().color(INPUT)).fill(ACCENT)
}

pub fn subdued(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into()).color(MUTED)
}
