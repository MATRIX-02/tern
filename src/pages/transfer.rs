//! Export and import, shown in place of the page they were opened from.
use crate::app::{App, Transfer};
use crate::kit::{self, Kind};
use crate::theme::Palette;
use crate::transfer::{Bundle, MIN_PASSWORD, Parts};
use eframe::egui::{self, Align, Key, Layout, RichText, TextStyle, Ui, vec2};
use egui_phosphor::regular as ic;

enum Do {
    Close,
    Export,
    Unlock,
    Apply,
    Projects,
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

pub fn transfer(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let Some(mut t) = app.transfer.take() else { return };
    let act = match &mut t {
        Transfer::Export { parts, password, again, show } => export(app, ui, &pal, parts, password, again, show),
        Transfer::Locked { file, password, show, error, .. } => {
            let mut act = None;
            header(ui, &pal, "Import", &file.display().to_string(), &mut act);
            kit::group(ui, &pal, "This file is encrypted", "Enter the password it was exported with.", |_| {}, |ui| {
                let enter = password_row(ui, &pal, "Password", "", password, show, true);
                if let Some(e) = error {
                    note(ui, ic::WARNING, e, pal.err());
                }
                actions(ui, |ui| {
                    ui.add_enabled_ui(!password.is_empty(), |ui| {
                        if kit::button(ui, &pal, Kind::Primary, Some(ic::LOCK_SIMPLE_OPEN), "Open").clicked() || enter && !password.is_empty() {
                            act = Some(Do::Unlock);
                        }
                    });
                });
            });
            act
        }
        Transfer::Review { file, bundle, parts } => review(app, ui, &pal, &file.display().to_string(), bundle, parts),
        Transfer::Done { outcome, .. } => {
            let mut act = None;
            header(ui, &pal, "Imported", "Your settings from before are in Tern's backups folder too.", &mut act);
            kit::group(ui, &pal, "What changed", "", |_| {}, |ui| {
                let done = match (outcome.values, outcome.new_projects) {
                    (0, 0) => "The settings you picked are in use.".to_string(),
                    (v, 0) => format!("Saved {}.", count(v, "env value")),
                    (0, p) => format!("Added {}.", count(p, "project")),
                    (v, p) => format!("Added {} and saved {}.", count(p, "project"), count(v, "env value")),
                };
                note(ui, ic::CHECK, &done, pal.ok());
                if !outcome.no_folder.is_empty() {
                    note(ui, ic::FOLDER_SIMPLE, &format!("These projects' folders aren't on this PC. Set them on Projects: {}.", outcome.no_folder.join(", ")), pal.warn());
                }
                if !outcome.skipped.is_empty() {
                    note(ui, ic::WARNING, &format!("Env values left out: {}.", outcome.skipped.join("; ")), pal.warn());
                }
                actions(ui, |ui| {
                    if kit::button(ui, &pal, Kind::Primary, None, "Done").clicked() {
                        act = Some(Do::Close);
                    }
                    if !outcome.no_folder.is_empty() && kit::button(ui, &pal, Kind::Secondary, None, "Go to Projects").clicked() {
                        act = Some(Do::Projects);
                    }
                });
            });
            act
        }
    };
    app.transfer = Some(t);
    // Asked after the state is back in place, since it compares with it.
    if app.can_undo_import() && kit::button(ui, &pal, Kind::Ghost, Some(ic::ARROW_COUNTER_CLOCKWISE), "Undo the import").clicked() {
        return app.undo_import();
    }
    match act {
        Some(Do::Close) => app.transfer = None,
        Some(Do::Export) => app.export_to_file(),
        Some(Do::Unlock) => app.unlock_import(),
        Some(Do::Apply) => app.apply_import(),
        Some(Do::Projects) => {
            app.transfer = None;
            app.page = crate::app::Page::Projects;
        }
        None => {}
    }
}

fn header(ui: &mut Ui, pal: &Palette, title: &str, sub: &str, act: &mut Option<Do>) {
    kit::page_header(ui, pal, title, sub, |ui| {
        if kit::icon_button(ui, pal, ic::X, "Close").clicked() {
            *act = Some(Do::Close);
        }
    });
}

/// The group's buttons, at the bottom right.
fn actions(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(8.0);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), ui.spacing().interact_size.y), Layout::right_to_left(Align::Center), add);
    ui.add_space(10.0);
}

fn note(ui: &mut Ui, icon: &str, text: &str, col: egui::Color32) {
    ui.add_space(8.0);
    ui.add(egui::Label::new(RichText::new(format!("{icon}  {text}")).color(col)).wrap());
}

/// True when Enter was pressed in the field.
fn password_row(ui: &mut Ui, pal: &Palette, title: &str, help: &str, text: &mut String, show: &mut bool, eye: bool) -> bool {
    kit::row(ui, pal, title, help, |ui| {
        if eye {
            let (icon, tip) = if *show { (ic::EYE_SLASH, "Hide password") } else { (ic::EYE, "Show password") };
            if kit::icon_button(ui, pal, icon, tip).clicked() {
                *show = !*show;
            }
        } else {
            ui.add_space(ui.spacing().interact_size.y.max(32.0) + ui.spacing().item_spacing.x);
        }
        let empty = text.is_empty();
        let te = egui::TextEdit::singleline(text).password(!*show).font(TextStyle::Monospace).desired_width(220.0).align(egui::Align2::LEFT_CENTER).margin(vec2(10.0, 6.0));
        let r = ui.add(te);
        // Ready to type into when the page opens.
        if eye && empty && ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
    })
}

fn export(app: &App, ui: &mut Ui, pal: &Palette, parts: &mut Parts, password: &mut String, again: &mut String, show: &mut bool) -> Option<Do> {
    let mut act = None;
    header(ui, pal, "Export all of Tern", "One file to keep as a backup or open in Tern on another PC.", &mut act);
    let c = &app.cfg;
    let sets: Vec<_> = app.vault.projects.values().filter(|s| !s.is_empty()).collect();
    let values: usize = sets.iter().flat_map(|s| s.values()).map(Vec::len).sum();
    kit::group(ui, pal, "What to include", "", |_| {}, |ui| {
        kit::switch_row(ui, pal, &mut parts.projects, "Projects and sessions", &format!("{} and {}", count(c.projects.len(), "project"), count(c.sessions.len(), "session")));
        if app.vault_error.is_some() || values == 0 {
            kit::row(ui, pal, "Envs", if values == 0 && app.vault_error.is_none() { "No values saved yet" } else { "The env vault couldn't be opened" }, |_| {});
        } else {
            kit::switch_row(ui, pal, &mut parts.envs, "Envs", &format!("{} in {}. Encrypted", count(values, "value"), count(sets.len(), "project")));
        }
        kit::switch_row(ui, pal, &mut parts.prompt, "Prompt", "Your starship.toml");
        kit::switch_row(ui, pal, &mut parts.shell, "Shell", &format!("Suggestions, terminal, updates, {} and {}", count(c.commands.len(), "command"), if c.aliases.len() == 1 { "1 alias".into() } else { format!("{} aliases", c.aliases.len()) }));
        kit::switch_row(ui, pal, &mut parts.appearance, "Appearance", "Theme, fonts and spacing");
    });

    let mut ready = parts.any();
    let mut enter = false;
    if parts.envs {
        kit::group(ui, pal, "Password", "Encrypts the file. You need it to import, and Tern can't recover it.", |_| {}, |ui| {
            enter |= password_row(ui, pal, "Password", &format!("At least {MIN_PASSWORD} characters"), password, show, true);
            enter |= password_row(ui, pal, "Repeat it", "", again, show, false);
            if !again.is_empty() && !password.starts_with(again.as_str()) {
                note(ui, ic::WARNING, "The passwords don't match.", pal.warn());
                ui.add_space(8.0);
            }
        });
        ready &= password.chars().count() >= MIN_PASSWORD && password == again;
    } else {
        let t = "Without envs the file is plain text. Commands can hold secrets too, so look through it before you share it.";
        ui.label(RichText::new(t).color(pal.sub()));
        ui.add_space(14.0);
    }
    ui.add_enabled_ui(ready, |ui| {
        if kit::button(ui, pal, Kind::Primary, Some(ic::EXPORT), "Choose where to save").clicked() || ready && enter {
            act = Some(Do::Export);
        }
    });
    act
}

fn review(app: &App, ui: &mut Ui, pal: &Palette, file: &str, b: &Bundle, parts: &mut Parts) -> Option<Do> {
    let mut act = None;
    header(ui, pal, "Import", file, &mut act);
    let help = "Where both have the same thing, the file wins. Anything only in this Tern stays.";
    let unknown = b.unknown_projects(&app.cfg);
    let mut has_commands = false;
    kit::group(ui, pal, "What to import", help, |_| {}, |ui| {
        if let Some(w) = &b.work {
            has_commands |= w.sessions.iter().any(|s| s.tabs.iter().any(|t| !t.command.trim().is_empty()));
            let text = format!("{} and {}. Projects you have keep their folder", count(w.projects.len(), "project"), count(w.sessions.len(), "session"));
            kit::switch_row(ui, pal, &mut parts.projects, "Projects and sessions", &text);
        }
        if let Some(envs) = &b.envs {
            let values: usize = envs.iter().flat_map(|e| e.sets.values()).map(Vec::len).sum();
            let text = format!("{} in {}: {}", count(values, "value"), count(envs.len(), "project"), b.env_names.join(", "));
            if app.vault_error.is_some() {
                kit::row(ui, pal, "Envs", "Can't be imported while the env vault won't open", |_| {});
            } else {
                kit::switch_row(ui, pal, &mut parts.envs, "Envs", &text);
            }
        }
        if b.prompt.is_some() {
            has_commands = true;
            kit::switch_row(ui, pal, &mut parts.prompt, "Prompt", "Replaces your starship.toml");
        }
        if let Some(s) = &b.shell {
            has_commands = true;
            kit::switch_row(ui, pal, &mut parts.shell, "Shell", &format!("Suggestions, terminal, updates and {}. Replaces your options", count(s.commands.len(), "command")));
        }
        if b.appearance.is_some() {
            kit::switch_row(ui, pal, &mut parts.appearance, "Appearance", "Replaces your theme, fonts and spacing");
        }
    });
    if !unknown.is_empty() && parts.envs && !(parts.projects && b.work.is_some()) {
        let more = if b.work.is_some() { " Include Projects and sessions to add them." } else { " Add them on Projects first to keep their values." };
        ui.label(RichText::new(format!("{}  Not one of your projects, so left out: {}.{more}", ic::WARNING, unknown.join(", "))).color(pal.warn()));
        ui.add_space(8.0);
    }
    if has_commands && (parts.projects || parts.shell || parts.prompt) {
        ui.label(RichText::new("These settings can run commands in your terminals. Only import files you trust.").color(pal.sub()));
        ui.add_space(8.0);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_enabled_ui(parts.any(), |ui| {
            if kit::button(ui, pal, Kind::Primary, Some(ic::DOWNLOAD_SIMPLE), "Import").clicked() {
                act = Some(Do::Apply);
            }
        });
        if kit::button(ui, pal, Kind::Ghost, None, "Cancel").clicked() {
            act = Some(Do::Close);
        }
    });
    act
}
