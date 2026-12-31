#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod collections;
mod dialogs;
mod editor;
mod theme;
mod viewer;

use eframe::egui;
use rota::workspace::Workspace;

fn main() -> eframe::Result {
    let result = Workspace::open_default()
        .map_err(|error| error.to_string())
        .and_then(|workspace| app::App::new(workspace).map_err(|error| error.to_string()));
    let app = match result {
        Ok(app) => app,
        Err(error) => {
            rfd::MessageDialog::new()
                .set_title("Rota")
                .set_level(rfd::MessageLevel::Error)
                .set_description(format!("Unable to open the workspace.\n\n{error}"))
                .show();
            return Ok(());
        }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([800.0, 600.0])
            .with_icon(theme::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Rota",
        options,
        Box::new(|creation| {
            theme::apply(&creation.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
