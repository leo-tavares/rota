use eframe::egui::{self, Color32, FontFamily, FontId, Margin, Stroke, TextStyle, Vec2};

pub const PANEL: Color32 = Color32::from_rgb(241, 246, 245);
pub const SIDEBAR: Color32 = Color32::from_rgb(229, 239, 237);
pub const SURFACE: Color32 = Color32::from_rgb(250, 252, 251);
pub const INPUT: Color32 = Color32::WHITE;
const LINE: Color32 = Color32::from_rgb(201, 217, 213);
const BORDER: Color32 = Color32::from_rgb(117, 137, 133);
const SELECTED: Color32 = Color32::from_rgb(215, 234, 230);
pub const TEXT: Color32 = Color32::from_rgb(32, 55, 51);
pub const MUTED: Color32 = Color32::from_rgb(73, 97, 94);
pub const ACCENT: Color32 = Color32::from_rgb(36, 95, 91);
pub const SUCCESS: Color32 = Color32::from_rgb(54, 94, 59);
pub const WARNING: Color32 = Color32::from_rgb(124, 83, 29);
pub const ERROR: Color32 = Color32::from_rgb(161, 61, 67);

pub fn status(status: u16) -> (Color32, Color32) {
    match status {
        200..=299 => (SUCCESS, Color32::from_rgb(231, 241, 230)),
        400..=599 => (ERROR, Color32::from_rgb(251, 234, 236)),
        _ => (WARNING, Color32::from_rgb(255, 242, 220)),
    }
}

pub fn draw_focus(context: &egui::Context) {
    let Some(id) = context.memory(|memory| memory.focused()) else {
        return;
    };
    if let Some(widget) = context.read_response(id)
        && widget.interact_rect.is_positive()
        && widget.interact_rect.height() < 60.0
    {
        context.layer_painter(widget.layer_id).rect_stroke(
            widget.interact_rect.expand(2.0),
            6,
            Stroke::new(1.5_f32, ACCENT),
            egui::StrokeKind::Outside,
        );
    }
}

pub fn apply(context: &egui::Context) {
    context.set_theme(egui::Theme::Light);
    let mut style = (*context.style()).clone();
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = SURFACE;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = INPUT;
    visuals.faint_bg_color = PANEL;
    visuals.selection.bg_fill = SELECTED;
    visuals.selection.stroke = Stroke::new(1.5_f32, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = ERROR;
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    widgets.noninteractive.fg_stroke.color = TEXT;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.bg_fill = INPUT;
        widget.weak_bg_fill = SURFACE;
        widget.bg_stroke = Stroke::new(1.0_f32, BORDER);
        widget.fg_stroke.color = TEXT;
        widget.corner_radius = 5.into();
        widget.expansion = 0.0;
    }
    widgets.hovered.weak_bg_fill = SIDEBAR;
    widgets.hovered.bg_stroke.color = ACCENT;
    widgets.open.weak_bg_fill = SELECTED;
    widgets.active.weak_bg_fill = SELECTED;
    widgets.active.bg_stroke = Stroke::new(2.0_f32, ACCENT);
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(8.0, 5.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.interact_size.y = 28.0;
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
        FontId::new(14.0, FontFamily::Monospace),
    );
    context.set_style_of(egui::Theme::Light, style);
}

pub fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).strong().color(INPUT))
        .fill(ACCENT)
        .stroke(Stroke::new(1.0_f32, ACCENT))
}

pub fn subdued(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into()).color(MUTED)
}
