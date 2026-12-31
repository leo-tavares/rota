use std::{ops::Range, sync::LazyLock};

use eframe::egui::{
    self, Align, CollapsingHeader, FontId, RichText, ScrollArea, TextEdit, Ui,
    text::{CCursor, LayoutJob},
};
use egui_extras::{Column, TableBuilder};
use regex::Regex;
use rota::response::{Mode, View, XmlRow};

use crate::theme;

use super::{
    Captured,
    search::{Found, Search},
};

pub(super) fn text(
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

pub(super) fn table(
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

pub(super) fn xml(ui: &mut Ui, rows: &[XmlRow], search: &Search, save: &mut Option<Captured>) {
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
