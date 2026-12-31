use std::{ops::Range, sync::LazyLock};

use eframe::egui::{
    self, Align, CollapsingHeader, FontId, Key, Modifiers, RichText, ScrollArea, TextEdit,
    TextureHandle, Ui,
    text::{CCursor, LayoutJob},
};
use egui_extras::{Column, TableBuilder};
use regex::{Regex, RegexBuilder};
use rota::{
    response::{self, Mode, Preview, View, XmlRow},
    transport::Reply,
};

use crate::theme;

#[derive(Default)]
pub struct Viewer {
    mode: Mode,
    cached: Option<View>,
    texture: Option<TextureHandle>,
    header_tab: bool,
    search: Search,
    selection: Option<Captured>,
    copy_feedback_until: f64,
}

#[derive(Clone)]
pub struct Captured {
    pub name: String,
    pub value: String,
}

impl Viewer {
    pub fn reset(&mut self) {
        self.cached = None;
        self.texture = None;
        self.copy_feedback_until = 0.0;
        self.selection = None;
        self.search.reindex = true;
    }
}

#[derive(Default)]
struct Search {
    open: bool,
    term: String,
    found: Vec<Found>,
    current: usize,
    jump: bool,
    focus: bool,
    reindex: bool,
}

enum Found {
    Text(Range<usize>),
    Cell(usize, usize),
}

impl Search {
    fn matching_cell(&self, row: usize, column: usize) -> bool {
        matches!(self.found.get(self.current), Some(Found::Cell(r, c)) if *r == row && *c == column)
    }

    fn target_row(&self) -> Option<usize> {
        match self.found.get(self.current) {
            Some(Found::Cell(row, _)) => Some(*row),
            _ => None,
        }
    }

    fn index(&mut self, headers: &[(String, String)], view: &View, header_tab: bool) {
        self.found.clear();
        self.current = 0;
        if !self.term.is_empty()
            && let Ok(regex) = RegexBuilder::new(&regex::escape(&self.term))
                .case_insensitive(true)
                .build()
        {
            if header_tab {
                for (row, (key, value)) in headers.iter().enumerate() {
                    self.cell(&regex, row, 0, key);
                    self.cell(&regex, row, 1, value);
                }
            } else {
                match &view.preview {
                    Preview::Table(table) => {
                        for (row, values) in table.rows.iter().enumerate() {
                            for (column, value) in values.iter().enumerate() {
                                self.cell(&regex, row, column, value);
                            }
                        }
                    }
                    Preview::Xml(entries) => {
                        for (row, entry) in entries.iter().enumerate() {
                            self.cell(&regex, row, 0, &entry.label);
                            self.cell(&regex, row, 1, &entry.value);
                        }
                    }
                    Preview::Text => self.found.extend(
                        regex
                            .find_iter(&view.text)
                            .map(|item| Found::Text(item.range())),
                    ),
                    Preview::Png(_) => {}
                }
            }
        }
        self.jump = !self.found.is_empty();
        self.reindex = false;
    }

    fn cell(&mut self, regex: &Regex, row: usize, column: usize, text: &str) {
        if regex.is_match(text) {
            self.found.push(Found::Cell(row, column));
        }
    }

    fn step(&mut self, backward: bool) {
        let total = self.found.len();
        if total != 0 {
            self.current = if backward {
                (self.current + total - 1) % total
            } else {
                (self.current + 1) % total
            };
            self.jump = true;
        }
    }
}

pub fn show(ui: &mut Ui, viewer: &mut Viewer, reply: &Reply, request: &str) -> Option<Captured> {
    let mut save = None;
    let mut copy = false;
    let now = ui.input(|input| input.time);
    let previous_tab = viewer.header_tab;
    let previous_mode = viewer.mode;
    ui.horizontal(|ui| {
        ui.label(theme::emphasis("Response").size(17.0));
        let (color, fill) = theme::status(reply.status);
        let status = format!("{} {}", reply.status, reply.reason);
        egui::Frame::new()
            .fill(fill)
            .corner_radius(4)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_max_width((ui.available_width() - 144.0).clamp(95.0, 240.0));
                ui.add(egui::Label::new(RichText::new(&status).size(12.0).color(color)).truncate())
                    .on_hover_text(&status);
            });
        let unit = if reply.data.len() < 1024 {
            format!("{} B", reply.data.len())
        } else {
            format!("{:.1} KiB", reply.data.len() as f32 / 1024.0)
        };
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                theme::subdued(format!(
                    "{} ms   ·   {unit}{}",
                    reply.elapsed.as_millis(),
                    if reply.truncated { "+" } else { "" }
                ))
                .monospace()
                .size(12.0),
            );
        });
    });
    ui.horizontal(|ui| {
        if theme::tab(ui, !viewer.header_tab, "Body", 94.0).clicked() {
            viewer.header_tab = false;
        }
        let headers = format!("Headers ({})", reply.headers.len());
        if theme::tab(ui, viewer.header_tab, &headers, 97.0).clicked() {
            viewer.header_tab = true;
        }
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            theme::quiet_controls(ui, |ui| {
                let copied = now < viewer.copy_feedback_until;
                let copy_button = ui.add(
                    egui::Button::new(theme::subdued(if copied { "Copied" } else { "Copy" }))
                        .min_size(egui::vec2(60.0, theme::CONTROL_HEIGHT)),
                );
                copy = copy_button
                    .on_hover_text("Copy the current response view")
                    .clicked();
                if ui
                    .selectable_label(viewer.search.open, theme::subdued("Search"))
                    .on_hover_text("Find in response (Ctrl+F)")
                    .clicked()
                {
                    viewer.search.open = !viewer.search.open;
                    viewer.search.focus = viewer.search.open;
                    if !viewer.search.open {
                        viewer.search.found.clear();
                        viewer.search.reindex = true;
                    }
                }
            });
            if !viewer.header_tab {
                let label = if viewer.mode == Mode::Auto {
                    let view = viewer
                        .cached
                        .get_or_insert_with(|| response::view(reply, viewer.mode));
                    format!("Auto · {}", view.mode.label())
                } else {
                    viewer.mode.label().into()
                };
                let response = theme::combo_box("response_format")
                    .selected_text(label)
                    .width(138.0_f32.min(ui.available_width()))
                    .truncate()
                    .show_ui(ui, |ui| {
                        for mode in Mode::ALL {
                            ui.selectable_value(&mut viewer.mode, mode, mode.label());
                        }
                    })
                    .response;
                response.on_hover_text("Response format");
            }
        });
    });
    if previous_mode != viewer.mode {
        viewer.reset();
    }
    if previous_tab != viewer.header_tab {
        viewer.search.reindex = true;
        viewer.selection = None;
        viewer.copy_feedback_until = 0.0;
    }
    let view = viewer
        .cached
        .get_or_insert_with(|| response::view(reply, viewer.mode));
    if copy {
        let text = if viewer.header_tab {
            reply
                .headers
                .iter()
                .map(|(key, value)| format!("{key}: {value}"))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            view.text.clone()
        };
        ui.ctx().copy_text(text);
        viewer.copy_feedback_until = now + 1.4;
        ui.ctx().request_repaint();
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1400));
    }
    if ui.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::F)) {
        viewer.search.open = true;
        viewer.search.focus = true;
    }
    if viewer.search.open {
        search_bar(
            ui,
            &mut viewer.search,
            &reply.headers,
            view,
            viewer.header_tab,
        );
    }
    if !viewer.header_tab && !view.note.is_empty() {
        ui.label(theme::subdued(&view.note));
    }
    ui.separator();

    ui.push_id(
        ("response", request, viewer.header_tab, viewer.mode.label()),
        |ui| {
            if viewer.header_tab {
                let values: Vec<_> = reply
                    .headers
                    .iter()
                    .map(|(key, value)| vec![key.as_str(), value.as_str()])
                    .collect();
                table(ui, &["Header", "Value"], &values, &viewer.search, &mut save);
            } else {
                let search = &viewer.search;
                match &view.preview {
                    Preview::Text => text(ui, view, search, &mut viewer.selection, &mut save),
                    Preview::Table(data) => {
                        let headings: Vec<_> = data.columns.iter().map(String::as_str).collect();
                        let values: Vec<_> = data
                            .rows
                            .iter()
                            .map(|row| row.iter().map(String::as_str).collect())
                            .collect();
                        table(ui, &headings, &values, search, &mut save);
                    }
                    Preview::Xml(rows) => xml(ui, rows, search, &mut save),
                    Preview::Png(png) => {
                        let texture = viewer.texture.get_or_insert_with(|| {
                            ui.ctx().load_texture(
                                "response PNG",
                                egui::ColorImage::from_rgba_unmultiplied(png.size, &png.rgba),
                                Default::default(),
                            )
                        });
                        ScrollArea::both().show(ui, |ui| {
                            ui.add(
                                egui::Image::new(&*texture)
                                    .max_width(ui.available_width().max(120.0)),
                            );
                        });
                    }
                }
            }
        },
    );
    viewer.search.jump = false;
    save
}

fn search_bar(
    ui: &mut Ui,
    search: &mut Search,
    headers: &[(String, String)],
    view: &View,
    headers_selected: bool,
) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 280.0).clamp(95.0, 350.0);
        let input = ui.add_sized(
            [width, theme::CONTROL_HEIGHT],
            TextEdit::singleline(&mut search.term)
                .margin(egui::Margin::symmetric(8, 4))
                .vertical_align(Align::Center)
                .desired_width(width)
                .hint_text(theme::subdued("Find in response")),
        );
        if search.focus {
            input.request_focus();
            search.focus = false;
        }
        if input.changed() || search.reindex {
            search.index(headers, view, headers_selected);
        }
        ui.label(theme::subdued(
            match (search.term.is_empty(), search.found.len()) {
                (true, _) => String::new(),
                (_, 0) => "No matches".into(),
                (_, count) => format!("{} of {count}", search.current + 1),
            },
        ));
        let previous = (input.has_focus() || input.lost_focus())
            && ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, Key::Enter));
        let next = (input.has_focus() || input.lost_focus())
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        if previous || next {
            input.request_focus();
        }
        if theme::quiet_controls(ui, |ui| ui.button("Previous")).clicked() || previous {
            search.step(true);
        }
        if theme::quiet_controls(ui, |ui| ui.button("Next")).clicked() || next {
            search.step(false);
        }
        if theme::quiet_controls(ui, |ui| ui.button("Close"))
            .on_hover_text("Close search (Esc)")
            .clicked()
            || ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            search.open = false;
            search.found.clear();
            search.reindex = true;
            search.jump = false;
        }
    });
}

fn text(
    ui: &mut Ui,
    view: &View,
    search: &Search,
    selection: &mut Option<Captured>,
    save: &mut Option<Captured>,
) {
    let raw = matches!(view.mode, Mode::Raw | Mode::Hex | Mode::Base64);
    ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut text = view.text.as_str();
            let mut layouter = |ui: &Ui, text: &str, width: f32| {
                let wrap = if raw { f32::INFINITY } else { width };
                let mut job =
                    LayoutJob::simple(text.into(), FontId::monospace(13.0), theme::TEXT, wrap);
                if let Some(Found::Text(range)) = search.found.get(search.current) {
                    let format = egui::TextFormat {
                        font_id: FontId::monospace(13.0),
                        color: theme::TEXT,
                        ..Default::default()
                    };
                    let mut focus = format.clone();
                    focus.background = theme::ACCENT;
                    focus.color = theme::INPUT;
                    job.sections = [
                        (0..range.start, format.clone()),
                        (range.clone(), focus),
                        (range.end..text.len(), format),
                    ]
                    .into_iter()
                    .map(|(byte_range, format)| egui::text::LayoutSection {
                        leading_space: 0.0,
                        byte_range,
                        format,
                    })
                    .collect();
                }
                ui.fonts(|fonts| fonts.layout_job(job))
            };
            let output = TextEdit::multiline(&mut text)
                .code_editor()
                .frame(false)
                .desired_width(ui.available_width().max(160.0))
                .layouter(&mut layouter)
                .desired_rows(2)
                .margin(egui::Margin::symmetric(10, 8))
                .show(ui);
            if search.jump
                && let Some(Found::Text(range)) = search.found.get(search.current)
            {
                let start = text[..range.start].chars().count();
                let cursor = output.galley.from_ccursor(CCursor::new(start));
                ui.scroll_to_rect(
                    output
                        .galley
                        .pos_from_cursor(&cursor)
                        .translate(output.galley_pos.to_vec2()),
                    Some(Align::Center),
                );
            }
            if let Some(range) = output
                .cursor_range
                .map(|range| range.as_sorted_char_range())
                .filter(|range| !range.is_empty())
            {
                *selection = Some(capture(text, range));
            } else if output.response.has_focus() && ui.input(|input| input.pointer.primary_down())
            {
                *selection = None;
            }
            output.response.context_menu(|ui| {
                if let Some(selected) = selection.as_ref() {
                    value_menu(ui, &selected.value, &selected.name, save);
                } else {
                    ui.label(theme::subdued("Select a value to save it."));
                }
            });
        });
}

fn table(
    ui: &mut Ui,
    headings: &[&str],
    rows: &[Vec<&str>],
    search: &Search,
    save: &mut Option<Captured>,
) {
    let width = if headings.len() <= 2 {
        (ui.available_width() / headings.len().max(1) as f32 - 13.0).max(140.0)
    } else {
        164.0
    };
    ScrollArea::horizontal().show(ui, |ui| {
        let max_height = ui.available_height();
        let mut builder = TableBuilder::new(ui)
            .striped(true)
            .cell_layout(egui::Layout::left_to_right(Align::Center))
            .resizable(true)
            .columns(
                Column::initial(width).at_least(75.0).clip(true),
                headings.len(),
            )
            .max_scroll_height(max_height);
        if search.jump
            && let Some(row) = search.target_row()
        {
            builder = builder.scroll_to_row(row, Some(Align::Center));
        }
        builder
            .header(28.0, |mut header| {
                for name in headings {
                    header.col(|ui| {
                        ui.add_space(6.0);
                        ui.label(theme::subdued(*name).size(12.0));
                    });
                }
            })
            .body(|body| {
                body.rows(27.0, rows.len(), |mut row| {
                    let index = row.index();
                    for column in 0..headings.len() {
                        row.col(|ui| {
                            let value = rows[index].get(column).copied().unwrap_or_default();
                            ui.add_space(6.0);
                            cell(ui, value, search.matching_cell(index, column), save);
                        });
                    }
                });
            });
    });
}

fn xml(ui: &mut Ui, rows: &[XmlRow], search: &Search, save: &mut Option<Captured>) {
    let mut children = vec![Vec::new(); rows.len() + 1];
    for (index, row) in rows.iter().enumerate() {
        children[row.parent.unwrap_or(rows.len())].push(index);
    }
    let mut ancestors = Vec::new();
    if search.jump {
        let mut previous = search.target_row().and_then(|index| rows[index].parent);
        while let Some(parent) = previous {
            ancestors.push(parent);
            previous = rows[parent].parent;
        }
    }
    let xml = Xml {
        rows,
        children: &children,
        ancestors: &ancestors,
        search,
    };
    ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for &root in &children[rows.len()] {
                xml.node(ui, root, save);
            }
        });
}

struct Xml<'a> {
    rows: &'a [XmlRow],
    children: &'a [Vec<usize>],
    ancestors: &'a [usize],
    search: &'a Search,
}

impl Xml<'_> {
    fn node(&self, ui: &mut Ui, index: usize, save: &mut Option<Captured>) {
        let entry = &self.rows[index];
        let display = |ui: &mut Ui, save: &mut Option<Captured>| {
            cell(ui, &entry.label, self.search.matching_cell(index, 0), save);
            if !entry.value.is_empty() {
                cell(ui, &entry.value, self.search.matching_cell(index, 1), save);
            }
        };
        if self.children[index].is_empty() {
            let row = ui.horizontal(|ui| display(ui, save));
            if self.search.jump && self.search.target_row() == Some(index) {
                row.response.scroll_to_me(Some(Align::Center));
            }
        } else {
            let highlighted = self.search.target_row() == Some(index);
            let mut label = RichText::new(&entry.label).monospace();
            if highlighted {
                label = label.background_color(theme::ACCENT).color(theme::INPUT);
            }
            let outcome = CollapsingHeader::new(label)
                .id_salt(index)
                .default_open(index < 30)
                .open(self.ancestors.contains(&index).then_some(true))
                .show(ui, |ui| {
                    if !entry.value.is_empty() {
                        cell(ui, &entry.value, self.search.matching_cell(index, 1), save);
                    }
                    for &child in &self.children[index] {
                        self.node(ui, child, save);
                    }
                });
            if highlighted && self.search.jump {
                outcome.header_response.scroll_to_me(Some(Align::Center));
            }
            outcome.header_response.context_menu(|ui| {
                value_menu(
                    ui,
                    if entry.value.is_empty() {
                        &entry.label
                    } else {
                        &entry.value
                    },
                    "",
                    save,
                );
            });
        }
    }
}

fn cell(ui: &mut Ui, value: &str, highlighted: bool, save: &mut Option<Captured>) {
    let shown: String = value
        .chars()
        .take(500)
        .map(|ch| if matches!(ch, '\r' | '\n') { '↵' } else { ch })
        .collect();
    let mut text = RichText::new(shown).monospace();
    if highlighted {
        text = text.background_color(theme::ACCENT).color(theme::INPUT);
    }
    ui.add(egui::Label::new(text).truncate())
        .context_menu(|ui| value_menu(ui, value, "", save));
}

fn value_menu(ui: &mut Ui, value: &str, name: &str, save: &mut Option<Captured>) {
    if ui.button("Copy value").clicked() {
        ui.ctx().copy_text(value.into());
        ui.close_menu();
    }
    if ui.button("Save to environment…").clicked() {
        *save = Some(Captured {
            name: name.into(),
            value: value.into(),
        });
        ui.close_menu();
    }
}

fn capture(text: &str, range: Range<usize>) -> Captured {
    static KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"\\]+)"\s*:\s*"?$"#).unwrap());
    let mut indices = text
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()));
    let start = indices.nth(range.start).unwrap_or(text.len());
    let end = indices.nth(range.len() - 1).unwrap_or(text.len());
    let value = &text[start..end];
    let prefix = text[..start].rsplit('\n').next().unwrap_or_default();
    let Some(fields) = KEY.captures(prefix) else {
        return Captured {
            name: String::new(),
            value: value.into(),
        };
    };
    let mut name = String::new();
    let mut previous = false;
    for ch in fields[1].chars() {
        if previous && ch.is_ascii_uppercase() {
            name.push('_');
        }
        name.extend(ch.to_lowercase());
        previous = ch.is_ascii_lowercase() || ch.is_ascii_digit();
    }
    Captured {
        name,
        value: serde_json::from_str::<String>(value).unwrap_or_else(|_| value.into()),
    }
}
