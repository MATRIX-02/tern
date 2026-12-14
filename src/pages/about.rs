//! About: which Tern this is, whether there's a newer one, and where things are.
use crate::app::App;
use crate::kit::{self, Kind};
use crate::theme::Palette;
use crate::update::{CURRENT, Phase, RELEASES, REPO};
use eframe::egui::{self, CornerRadius, RichText, Ui, vec2};
use egui_phosphor::regular as ic;

pub fn about(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if let Some(t) = &app.logo {
            ui.add(egui::Image::new(t).fit_to_exact_size(vec2(56.0, 56.0)).corner_radius(CornerRadius::same(12)));
            ui.add_space(8.0);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(4.0);
            ui.heading(RichText::new(format!("Tern {CURRENT}")).color(pal.text()));
            ui.label(RichText::new("Your projects, sessions, envs and prompt in one place, for Windows Terminal and PowerShell.").color(pal.sub()));
        });
    });
    ui.add_space(18.0);

    updates(app, ui, &pal);
    kit::group(ui, &pal, "Help", "", |_| {}, |ui| {
        link(ui, &pal, "Source code", "Tern is on GitHub", REPO);
        link(ui, &pal, "Release notes", "What changed in each version", RELEASES);
        link(ui, &pal, "Report a problem", "Opens a new issue on GitHub. Anything you write there is public", &format!("{REPO}/issues/new"));
    });
    kit::group(ui, &pal, "On this PC", "", |_| {}, |ui| {
        folder(ui, &pal, "Settings", app.paths.config.parent());
        let exe = std::env::current_exe().ok();
        folder(ui, &pal, "Program", exe.as_ref().and_then(|e| e.parent()));
    });
}

fn updates(app: &mut App, ui: &mut Ui, pal: &Palette) {
    kit::group(ui, pal, "Updates", "", |_| {}, |ui| {
        let up = app.update.updater.state();
        let (title, help) = match (&up.phase, &up.release, &up.error) {
            (Phase::Checking, ..) => ("Checking for a new version".to_string(), ""),
            (_, Some(r), _) => (format!("Tern {} is out", r.version), ""),
            (_, _, Some(e)) => ("Couldn't check for a new version".into(), e.as_str()),
            _ if up.checked => ("You have the latest version".into(), ""),
            _ => ("Not checked yet".into(), ""),
        };
        kit::row(ui, pal, &title, help, |ui| {
            if up.release.is_some() {
                if kit::button(ui, pal, Kind::Primary, None, "See what's new").clicked() {
                    app.open_update();
                }
            } else {
                ui.add_enabled_ui(up.phase == Phase::Idle, |ui| {
                    if kit::button(ui, pal, Kind::Secondary, None, "Check now").clicked() {
                        app.check_for_update(ui.ctx(), false);
                    }
                });
            }
        });
        kit::switch_row(ui, pal, &mut app.cfg.check_updates, "Look for updates", "Asks GitHub every hour while Tern is open. Nothing installs until you say so");
    });
}

fn link(ui: &mut Ui, pal: &Palette, title: &str, help: &str, url: &str) {
    kit::row(ui, pal, title, help, |ui| {
        if kit::button(ui, pal, Kind::Ghost, Some(ic::ARROW_SQUARE_OUT), "Open").on_hover_text(url).clicked() {
            let _ = open::that(url);
        }
    });
}

fn folder(ui: &mut Ui, pal: &Palette, title: &str, dir: Option<&std::path::Path>) {
    let Some(dir) = dir.map(|d| d.display().to_string()) else { return };
    kit::row(ui, pal, title, &dir, |ui| {
        if kit::button(ui, pal, Kind::Ghost, Some(ic::FOLDER_OPEN), "Open").clicked() {
            let _ = crate::launch::open_explorer(&dir);
        }
    });
}
