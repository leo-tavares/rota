use eframe::egui::{
    self, Color32, FontFamily, FontId, Margin, Response, Stroke, TextStyle, Ui, Vec2,
};

pub const PANEL: Color32 = Color32::from_rgb(241, 246, 245);
pub const SIDEBAR: Color32 = Color32::from_rgb(229, 239, 237);
pub const SURFACE: Color32 = Color32::from_rgb(250, 252, 251);
pub const INPUT: Color32 = Color32::WHITE;
const LINE: Color32 = Color32::from_rgb(201, 217, 213);
const BORDER: Color32 = Color32::from_rgb(117, 137, 133);
const HOVER: Color32 = Color32::from_rgb(234, 243, 241);
const ACCENT_HOVER: Color32 = Color32::from_rgb(44, 112, 105);
const ACCENT_PRESSED: Color32 = Color32::from_rgb(24, 75, 71);
pub const CONTROL_HEIGHT: f32 = 30.0;
pub const GAP: f32 = 8.0;
pub const INSET: i8 = 16;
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
    let keyboard = context.input(|input| {
        input.events.iter().rev().find_map(|event| match event {
            egui::Event::PointerButton { pressed: true, .. } => Some(false),
            egui::Event::Key { pressed: true, .. } => Some(true),
            _ => None,
        })
    });
    let keyboard = context.data_mut(|data| {
        let id = egui::Id::new("keyboard_focus");
        if let Some(keyboard) = keyboard {
            data.insert_temp(id, keyboard);
        }
        data.get_temp(id).unwrap_or(true)
    });
    if !keyboard || !context.input(|input| input.focused) {
        return;
    }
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
    widgets.hovered.weak_bg_fill = HOVER;
    widgets.hovered.bg_stroke.color = ACCENT;
    widgets.open.weak_bg_fill = SELECTED;
    widgets.active.weak_bg_fill = SELECTED;
    widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(GAP, 6.0);
    style.spacing.button_padding = Vec2::new(8.0, 5.0);
    style.spacing.window_margin = Margin::same(INSET);
    style.spacing.interact_size.y = CONTROL_HEIGHT;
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

pub fn primary(ui: &mut Ui, label: &str, enabled: bool, min_width: f32) -> Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, color) in [
            (&mut widgets.inactive, ACCENT),
            (&mut widgets.hovered, ACCENT_HOVER),
            (&mut widgets.active, ACCENT_PRESSED),
        ] {
            state.weak_bg_fill = color;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke.color = Color32::WHITE;
        }
        ui.add_enabled(
            enabled,
            egui::Button::new(label).min_size(Vec2::new(min_width, CONTROL_HEIGHT)),
        )
    })
    .inner
}

pub fn quiet_controls<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        widgets.hovered.weak_bg_fill = HOVER;
        widgets.active.weak_bg_fill = SELECTED;
        for state in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            state.bg_stroke = Stroke::NONE;
        }
        add(ui)
    })
    .inner
}

pub fn tab(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let response = ui.selectable_label(selected, label);
    if selected {
        let bottom = response.rect.center_bottom() - egui::vec2(0.0, 2.0);
        let half_width = response.rect.width() * 0.32;
        ui.painter().line_segment(
            [
                bottom - egui::vec2(half_width, 0.0),
                bottom + egui::vec2(half_width, 0.0),
            ],
            Stroke::new(2.0_f32, ACCENT),
        );
    }
    response
}

pub fn remove_button(ui: &mut Ui, label: &str) -> Response {
    let response = quiet_controls(ui, |ui| {
        ui.add(egui::Button::new("").min_size(Vec2::splat(CONTROL_HEIGHT)))
    });
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(label));
    let center = response.rect.center();
    let stroke = Stroke::new(1.5_f32, if response.hovered() { ERROR } else { MUTED });
    for dy in [-3.5, 3.5] {
        ui.painter().line_segment(
            [center + egui::vec2(-3.5, dy), center + egui::vec2(3.5, -dy)],
            stroke,
        );
    }
    response.on_hover_text(label)
}

pub fn subdued(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into()).color(MUTED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, RawInput, Rect};

    #[test]
    fn primary_action_changes_fill_without_moving_when_hovered_or_pressed() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut position = None;
        let mut render = |events: Vec<Event>, expected| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 120.0))),
                events,
                ..Default::default()
            };
            let mut button = Rect::NOTHING;
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    button = primary(ui, "Send", true, 80.0).rect;
                });
            });
            assert_eq!(button, *position.get_or_insert(button));
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == button && rect.fill == expected)
            }));
            button.center()
        };
        let center = render(Vec::new(), ACCENT);
        render(vec![Event::PointerMoved(center)], ACCENT_HOVER);
        render(
            vec![Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            ACCENT_PRESSED,
        );
    }
}
