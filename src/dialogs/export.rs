use std::{collections::BTreeSet, ops::Range};

use eframe::egui::{ScrollArea, TextEdit, Ui};
use rota::{
    model::State,
    sharing::{self, Package, Selection},
    workspace::{self, Error},
};

use crate::theme;

use super::{Action, ResultState, confirm_controls, show_feedback};

pub struct ExportDraft {
    selection: Selection,
    name: String,
    package: Package,
    text: String,
    preview_id: String,
    omitted: BTreeSet<String>,
    include: bool,
    edited: bool,
    reset: bool,
    feedback: String,
}

impl ExportDraft {
    pub fn new(state: &State, selection: Selection) -> Result<Self, Error> {
        let name = match &selection {
            Selection::Item(id) => state.path(id).last().map(|node| node.name.clone()),
            Selection::Environment(id) => state.environment(id).map(|env| env.name.clone()),
        }
        .unwrap_or_else(|| "Rota".into());
        let (package, omitted) = sharing::export(state, &selection, false)?;
        Ok(Self {
            selection,
            name,
            text: package.preview()?,
            preview_id: rota::model::id(),
            package,
            omitted,
            include: false,
            edited: false,
            reset: false,
            feedback: String::new(),
        })
    }

    fn change_mode(&mut self, state: &State) -> Result<(), Error> {
        let include = !self.include;
        let (package, omitted) = sharing::export(state, &self.selection, include)?;
        self.text = package.preview()?;
        self.preview_id = rota::model::id();
        self.package = package;
        self.omitted = omitted;
        self.include = include;
        self.edited = false;
        self.reset = false;
        self.feedback.clear();
        Ok(())
    }

    fn mask(&mut self, range: Option<Range<usize>>) -> Result<(), Error> {
        let range = range.ok_or_else(|| Error::Invalid("Select a value in the preview.".into()))?;
        self.package.mask(range, self.include, &mut self.omitted)?;
        self.text = self.package.preview()?;
        self.preview_id = rota::model::id();
        self.edited = true;
        self.feedback = "Selection redacted in the export.".into();
        Ok(())
    }
}

pub(super) fn export_dialog(
    ui: &mut Ui,
    state: &State,
    draft: &mut ExportDraft,
    output: &mut ResultState,
) {
    ui.label(&draft.name);
    let mut include = draft.include;
    if ui
        .checkbox(
            &mut include,
            "Include passwords, tokens, and secret variables",
        )
        .changed()
    {
        if draft.edited {
            draft.reset = true;
        } else if let Err(error) = draft.change_mode(state) {
            draft.feedback = error.to_string();
        }
    }
    if draft.reset {
        ui.horizontal(|ui| {
            ui.label("Changing this setting clears your manual redactions.");
            if ui.button("Reset preview").clicked()
                && let Err(error) = draft.change_mode(state)
            {
                draft.feedback = error.to_string();
            }
            if ui.button("Keep edits").clicked() {
                draft.reset = false;
            }
        });
    }
    if draft.include {
        ui.colored_label(
            theme::WARNING,
            "The exported file will include the secrets shown below.",
        );
    } else if !draft.omitted.is_empty() {
        ui.label(theme::subdued(format!(
            "Automatically redacted {} sensitive field(s).",
            draft.omitted.len()
        )))
        .on_hover_text(draft.omitted.iter().cloned().collect::<Vec<_>>().join("\n"));
    }
    ui.label(theme::subdued(
        "Select a value in the preview to redact it.",
    ));
    let selected = ScrollArea::both()
        .max_height(330.0)
        .show(ui, |ui| {
            let mut text = draft.text.as_str();
            let edit = TextEdit::multiline(&mut text)
                .code_editor()
                .id_salt(&draft.preview_id)
                .desired_width(595.0)
                .desired_rows(13)
                .show(ui);
            edit.state
                .cursor
                .range(&edit.galley)
                .map(|range| range.as_sorted_char_range())
                .filter(|range| !range.is_empty())
        })
        .inner;
    show_feedback(ui, &draft.feedback);
    if ui.button("Redact selection").clicked()
        && let Err(error) = draft.mask(selected)
    {
        draft.feedback = error.to_string();
    }
    if confirm_controls(ui, "Save export…", output) {
        let name: String = draft
            .name
            .chars()
            .take(100)
            .map(|ch| {
                if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                    '_'
                } else {
                    ch
                }
            })
            .collect();
        let name = name.trim_matches([' ', '.']);
        let name = if name.is_empty() { "rota" } else { name };
        if let Some(file) = rfd::FileDialog::new()
            .set_title("Save export")
            .set_file_name(format!("{name}.rota.json"))
            .add_filter("JSON files", &["json"])
            .save_file()
        {
            match workspace::write_atomic(&file, draft.text.as_bytes()) {
                Ok(()) => output.close(Some(Action::Notify("Export saved.".into(), false))),
                Err(error) => draft.feedback = error.to_string(),
            }
        }
    }
}
