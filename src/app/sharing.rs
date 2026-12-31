use rota::sharing::{self, Selection};

use crate::{
    dialogs::{self, Dialog},
    editor::Editor,
};

use super::App;

impl App {
    pub(super) fn import(&mut self) {
        let Some(file) = rfd::FileDialog::new()
            .set_title("Import collection or environment")
            .add_filter("JSON files", &["json"])
            .pick_file()
        else {
            return;
        };
        let data = std::fs::read(file).map_err(rota::workspace::Error::from);
        let selected = self.state().selected.clone();
        match data
            .and_then(|data| sharing::Package::decode(&data))
            .and_then(|package| sharing::import(self.state_mut(), package, Some(&selected)))
        {
            Ok((items, environments)) => {
                let selected = self.state().selected.clone();
                self.reveal(&selected);
                self.editor = Editor::default();
                self.viewer.reset();
                self.changed();
                self.notify(
                    format!("Imported {items} item(s) and {environments} environment(s)."),
                    false,
                );
            }
            Err(error) => self.notify(format!("Import failed. {error}"), true),
        }
    }

    pub fn export(&mut self, selection: Selection) {
        match dialogs::ExportDraft::new(self.state(), selection) {
            Ok(draft) => self.dialog = Some(Dialog::Export(Box::new(draft))),
            Err(error) => self.notify(format!("Export failed. {error}"), true),
        }
    }
}
