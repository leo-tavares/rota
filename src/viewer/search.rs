use std::ops::Range;

use eframe::egui::{self, Align, Key, Modifiers, TextEdit, Ui};
use regex::{Regex, RegexBuilder};
use rota::response::{Preview, View};

use crate::theme;

#[derive(Default)]
pub(super) struct Search {
    pub(super) open: bool,
    term: String,
    pub(super) found: Vec<Found>,
    pub(super) current: usize,
    pub(super) jump: bool,
    pub(super) focus: bool,
    pub(super) reindex: bool,
}

pub(super) enum Found {
    Text(Range<usize>),
    Cell(usize, usize),
}

impl Search {
    pub(super) fn matching_cell(&self, row: usize, column: usize) -> bool {
        matches!(self.found.get(self.current), Some(Found::Cell(r, c)) if *r == row && *c == column)
    }

    pub(super) fn target_row(&self) -> Option<usize> {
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

pub(super) fn search_bar(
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
