//! Backup: all of Tern in one file, out and back in.
use crate::app::App;
use crate::kit::{self, Kind};
use eframe::egui::Ui;
use egui_phosphor::regular as ic;

pub fn backup(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::page_header(ui, &pal, "Backup", "All of Tern in one file, to keep safe or open on another PC.", |_| {});
    let (mut export, mut import) = (false, false);
    kit::group(ui, &pal, "Your file", "", |_| {}, |ui| {
        kit::row(ui, &pal, "Export", "Sessions, projects, envs, prompt, shell and appearance. Leave out any you like", |ui| {
            export = kit::button(ui, &pal, Kind::Primary, Some(ic::EXPORT), "Export").clicked();
        });
        kit::row(ui, &pal, "Import", "Shows what's in the file first, and you can undo it", |ui| {
            import = kit::button(ui, &pal, Kind::Secondary, Some(ic::DOWNLOAD_SIMPLE), "Import").clicked();
        });
    });
    kit::group(ui, &pal, "Kept on this PC", "", |_| {}, |ui| {
        kit::row(ui, &pal, "Earlier copies", "Tern saves your settings here before each import", |ui| {
            if kit::button(ui, &pal, Kind::Secondary, Some(ic::FOLDER_OPEN), "Open folder").clicked() {
                let _ = std::fs::create_dir_all(&app.paths.backups);
                let _ = crate::launch::open_explorer(&app.paths.backups.display().to_string());
            }
        });
    });
    if export {
        app.start_export();
    }
    if import {
        app.start_import();
    }
}
