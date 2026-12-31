use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontFamily, FontId, Margin, Response, RichText, Stroke, TextStyle, Ui, Vec2,
};

pub const PANEL: Color32 = Color32::from_rgb(244, 246, 248);
pub const SIDEBAR: Color32 = Color32::from_rgb(24, 38, 53);
pub const NAV_SELECTED: Color32 = Color32::from_rgb(48, 72, 91);
pub const NAV_TEXT: Color32 = Color32::from_rgb(236, 243, 246);
pub const NAV_MUTED: Color32 = Color32::from_rgb(180, 198, 210);
pub const MINT: Color32 = Color32::from_rgb(119, 222, 193);
pub const SURFACE: Color32 = Color32::WHITE;
pub const INPUT: Color32 = Color32::WHITE;
const LINE: Color32 = Color32::from_rgb(220, 227, 232);
const BORDER: Color32 = Color32::from_rgb(164, 178, 187);
const HOVER: Color32 = Color32::from_rgb(239, 245, 245);
const ACCENT_HOVER: Color32 = Color32::from_rgb(7, 83, 67);
const ACCENT_PRESSED: Color32 = Color32::from_rgb(5, 66, 54);
const FOCUS: Color32 = Color32::from_rgb(36, 142, 125);
const SELECTED: Color32 = Color32::from_rgb(220, 243, 235);
pub const CONTROL_HEIGHT: f32 = 30.0;
pub const GAP: f32 = 8.0;
pub const INSET: i8 = 16;
pub const TEXT: Color32 = Color32::from_rgb(25, 44, 57);
pub const MUTED: Color32 = Color32::from_rgb(82, 100, 113);
pub const ACCENT: Color32 = Color32::from_rgb(9, 105, 87);
pub const SUCCESS: Color32 = ACCENT;
pub const WARNING: Color32 = Color32::from_rgb(129, 80, 0);
pub const ERROR: Color32 = Color32::from_rgb(154, 57, 49);

pub fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("rota-icon.png"))
        .expect("The bundled Rota icon must be a valid PNG")
}

pub fn emphasis(text: impl Into<String>) -> RichText {
    RichText::new(text).family(FontFamily::Name("emphasis".into()))
}

fn apply_fonts(context: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let emphasis = FontFamily::Name("emphasis".into());
    fonts.families.insert(
        emphasis.clone(),
        fonts.families[&FontFamily::Proportional].clone(),
    );
    if let Some(windows) = std::env::var_os("SystemRoot") {
        let directory = std::path::PathBuf::from(windows).join("Fonts");
        for (file, family) in [
            ("segoeui.ttf", FontFamily::Proportional),
            ("segoeuib.ttf", emphasis),
            ("consola.ttf", FontFamily::Monospace),
        ] {
            if let Ok(bytes) = std::fs::read(directory.join(file)) {
                fonts
                    .font_data
                    .insert(file.into(), Arc::new(egui::FontData::from_owned(bytes)));
                fonts
                    .families
                    .get_mut(&family)
                    .unwrap()
                    .insert(0, file.into());
            }
        }
    }
    context.set_fonts(fonts);
}

pub fn status(status: u16) -> (Color32, Color32) {
    match status {
        200..=299 => (SUCCESS, SELECTED),
        400..=599 => (ERROR, Color32::from_rgb(251, 232, 229)),
        _ => (WARNING, Color32::from_rgb(255, 240, 201)),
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
            Stroke::new(1.5_f32, FOCUS),
            egui::StrokeKind::Outside,
        );
    }
}

pub fn apply(context: &egui::Context) {
    context.set_theme(egui::Theme::Light);
    apply_fonts(context);
    let mut style = (*context.style()).clone();
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = SURFACE;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = INPUT;
    visuals.faint_bg_color = PANEL;
    visuals.override_text_color = None;
    visuals.selection.bg_fill = SELECTED;
    visuals.selection.stroke = Stroke::new(1.5_f32, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = ERROR;
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    widgets.noninteractive.fg_stroke.color = TEXT;
    widgets.noninteractive.bg_fill = PANEL;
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
    style.spacing.scroll.bar_width = 7.0;
    style.spacing.scroll.floating_width = 6.0;
    style.spacing.scroll.floating_allocated_width = 6.0;
    style.spacing.scroll.dormant_handle_opacity = 0.55;
    style.spacing.scroll.active_handle_opacity = 0.8;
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

pub fn apply_sidebar(ui: &mut Ui) {
    let field = Color32::from_rgb(35, 53, 71);
    let visuals = ui.visuals_mut();
    visuals.panel_fill = SIDEBAR;
    visuals.window_fill = field;
    visuals.window_stroke = Stroke::new(1.0_f32, NAV_SELECTED);
    visuals.extreme_bg_color = field;
    visuals.faint_bg_color = field;
    visuals.selection.bg_fill = NAV_SELECTED;
    visuals.selection.stroke = Stroke::new(1.0_f32, NAV_TEXT);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.fg_stroke.color = NAV_TEXT;
    widgets.noninteractive.bg_stroke.color = NAV_SELECTED;
    for (state, fill, border) in [
        (&mut widgets.inactive, field, NAV_SELECTED),
        (&mut widgets.hovered, NAV_SELECTED, NAV_MUTED),
        (&mut widgets.active, NAV_SELECTED, MINT),
        (&mut widgets.open, NAV_SELECTED, MINT),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke.color = border;
        state.fg_stroke.color = NAV_TEXT;
    }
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
            egui::Button::new(emphasis(label)).min_size(Vec2::new(min_width, CONTROL_HEIGHT)),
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

pub fn tab(ui: &mut Ui, selected: bool, label: &str, width: f32) -> Response {
    let text = if selected {
        emphasis(label).color(ACCENT)
    } else {
        subdued(label)
    };
    quiet_controls(ui, |ui| {
        ui.add(
            egui::Button::new(text)
                .min_size(egui::vec2(width, CONTROL_HEIGHT))
                .selected(selected)
                .corner_radius(5)
                .stroke(Stroke::NONE)
                .truncate(),
        )
    })
}

pub fn chevron(ui: &Ui, center: egui::Pos2, color: Color32) {
    let points = [(-3.5, -1.5), (0.0, 2.0), (3.5, -1.5)].map(|(x, y)| center + egui::vec2(x, y));
    ui.painter().add(egui::Shape::line(
        points.to_vec(),
        Stroke::new(1.3_f32, color),
    ));
}

pub fn combo_box(id: impl std::hash::Hash) -> egui::ComboBox {
    egui::ComboBox::from_id_salt(id)
        .icon(|ui, rect, visuals, _, _| chevron(ui, rect.center(), visuals.fg_stroke.color))
}

pub fn include_checkbox(ui: &mut Ui, checked: &mut bool) -> Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, fill) in [
            (&mut widgets.inactive, ACCENT),
            (&mut widgets.hovered, ACCENT_HOVER),
            (&mut widgets.active, ACCENT_PRESSED),
        ] {
            state.corner_radius = 3.into();
            if *checked {
                state.bg_fill = fill;
                state.bg_stroke = Stroke::NONE;
                state.fg_stroke.color = Color32::WHITE;
            }
        }
        ui.checkbox(checked, "")
    })
    .inner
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
