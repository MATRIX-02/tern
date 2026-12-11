//! Envs page: named setups, and each project's variables in them.
use super::{empty_state, mono};
use crate::app::{App, ToastKind};
use crate::env::State;
use crate::kit::{self, Kind};
use crate::live::ProjectInfo;
use crate::theme::Palette;
use crate::vault::Var;
use eframe::egui::{self, Align, Color32, Layout, RichText, TextStyle, Ui, vec2};
use egui_phosphor::regular as ic;

/// What an env file holds right now, in a word or two.
pub fn live_label(pal: &Palette, info: Option<&ProjectInfo>) -> (String, Color32, &'static str) {
    match info.and_then(|i| i.env.as_ref()) {
        None => ("no env file".into(), pal.faint(), ""),
        Some(State::Unmanaged) => ("not managed".into(), pal.faint(), "This file wasn't written by Tern."),
        Some(State::Managed { env, edited: false }) => (env.clone(), pal.sub(), "The env in this project's file right now."),
        Some(State::Managed { env, edited: true }) => (format!("{env}, edited"), pal.warn(), "The file was changed outside Tern after it was switched."),
    }
}

/// Files a switch left alone, each with a choice. Shown wherever you can switch from.
pub fn held_panel(app: &mut App, ui: &mut Ui) {
    if app.env_held.is_empty() {
        return;
    }
    let pal = app.pal.clone();
    kit::panel(ui, &pal, |ui| {
        ui.label(RichText::new("These env files weren't switched").text_style(TextStyle::Name("title".into())).color(pal.text()));
        ui.label(RichText::new("They have changes Tern hasn't saved. Replacing one keeps an encrypted backup.").small().color(pal.sub()));
        ui.add_space(4.0);
        for (key, env) in app.env_held.clone() {
            ui.horizontal(|ui| {
                kit::dot(ui, pal.warn(), "");
                kit::cell(ui, 150.0, mono(&key).color(pal.text()));
                ui.label(RichText::new(format!("to {env}")).color(pal.sub()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if kit::icon_button(ui, &pal, ic::X, "Leave it as it is").clicked() {
                        app.env_held.retain(|(k, _)| *k != key);
                    }
                    if kit::button(ui, &pal, Kind::Danger, None, "Replace").clicked() {
                        app.switch_project(&key, &env, true);
                    }
                    match app.edited_env(&key) {
                        Some(from) => {
                            if kit::button(ui, &pal, Kind::Secondary, None, &format!("Save edits to {from}")).clicked() {
                                app.save_edits_and_switch(&key, &from, &env);
                            }
                        }
                        None => {
                            ui.label(RichText::new("To keep it, import it into an env on the Envs page.").small().color(pal.sub()));
                        }
                    }
                });
            });
        }
    });
    ui.add_space(10.0);
}

pub fn envs(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::page_header(ui, &pal, "Envs", "Named setups for your projects' env files, encrypted on this PC. Switch a whole session from its card.", |ui| {
        let add = kit::button(ui, &pal, Kind::Secondary, Some(ic::PLUS), "Add env");
        let r = kit::text_field(ui, &mut app.new_env, "e.g. staging", 150.0, true);
        if add.clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
            app.add_env();
        }
    });

    if let Some(e) = app.vault_error.clone() {
        kit::panel(ui, &pal, |ui| {
            ui.label(RichText::new("The env vault couldn't be opened").text_style(TextStyle::Name("title".into())).color(pal.err()));
            ui.label(RichText::new(format!("{e}. Nothing has been overwritten. To go back one save, close Tern and copy vault.bin.bak over vault.bin in {}.", app.paths.dir.display())).color(pal.text()));
        });
        return;
    }
    if app.cfg.envs.is_empty() {
        empty_state(ui, &pal, ic::KEY, "No envs yet", "Name your first one above, such as local. Then open it for a project and import the env file you use today. Commented-out lines are left behind.");
        return;
    }
    held_panel(app, ui);
    names(app, ui, &pal);
    ui.add_space(10.0);
    if app.cfg.projects.is_empty() {
        empty_state(ui, &pal, ic::FOLDER_SIMPLE, "No projects yet", "Add your projects first. Each one keeps its own variables for every env.");
        return;
    }
    editor(app, ui, &pal);
    matrix(app, ui, &pal);
}

fn names(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let mut rename: Option<(String, String)> = None;
    let mut delete: Option<String> = None;
    kit::panel(ui, pal, |ui| {
        ui.horizontal_wrapped(|ui| {
            for e in app.cfg.envs.clone() {
                let key = format!("env:{e}");
                if let Some((_, new)) = app.env_rename.as_mut().filter(|(old, _)| *old == e) {
                    let r = kit::text_field(ui, new, "name", 130.0, true);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if kit::icon_button(ui, pal, ic::CHECK, "Rename").clicked() || enter {
                        rename = Some((e.clone(), new.clone()));
                    }
                } else if app.confirm_delete.as_deref() == Some(&key) {
                    if kit::button(ui, pal, Kind::Danger, Some(ic::TRASH), &format!("Delete {e} and its saved values")).clicked() {
                        delete = Some(e.clone());
                    }
                    if kit::button(ui, pal, Kind::Ghost, None, "Keep").clicked() {
                        app.confirm_delete = None;
                    }
                } else {
                    ui.label(mono(&e).color(pal.text()));
                    if kit::icon_button(ui, pal, ic::PENCIL_SIMPLE, "Rename").clicked() {
                        app.env_rename = Some((e.clone(), e.clone()));
                    }
                    if kit::icon_button(ui, pal, ic::TRASH, "Delete").clicked() {
                        app.confirm_delete = Some(key);
                    }
                }
                ui.add_space(14.0);
            }
        });
    });
    if let Some((old, new)) = rename {
        if app.rename_env(&old, &new) {
            app.env_rename = None;
        }
    }
    if let Some(e) = delete {
        app.confirm_delete = None;
        app.delete_env(&e);
    }
}

fn matrix(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let infos = app.live.snap.lock().unwrap().projects.clone();
    let mut open: Option<(String, String)> = None;
    kit::panel(ui, pal, |ui| {
        egui::ScrollArea::horizontal().id_salt("env-matrix").show(ui, |ui| {
            let head = |ui: &mut Ui, w: f32, t: &str| {
                kit::cell(ui, w, RichText::new(t).text_style(TextStyle::Name("label".into())).color(pal.sub()));
            };
            ui.horizontal(|ui| {
                head(ui, 170.0, "PROJECT");
                head(ui, 130.0, "LIVE NOW");
                for e in &app.cfg.envs {
                    ui.add_space(10.0);
                    head(ui, 100.0, e);
                }
            });
            for p in &app.cfg.projects {
                let info = infos.get(&p.path);
                ui.horizontal(|ui| {
                    kit::cell(ui, 170.0, mono(&p.key).color(pal.text())).on_hover_text(&p.title);
                    let (text, col, tip) = live_label(pal, info);
                    kit::cell(ui, 130.0, RichText::new(text).color(col)).on_hover_text(tip);
                    for e in &app.cfg.envs {
                        let editing = app.env_draft.as_ref().is_some_and(|d| d.project_id == p.id && d.env == *e);
                        let text = match app.vault.vars(&p.id, e) {
                            Some(v) => RichText::new(format!("{} var{}", v.len(), if v.len() == 1 { "" } else { "s" })).color(pal.text()),
                            None => RichText::new("add").color(pal.faint()),
                        };
                        if kit::select_cell(ui, pal, 110.0, text, editing).on_hover_text(format!("Edit {e} for {}", p.title)).clicked() {
                            open = Some((p.id.clone(), e.clone()));
                        }
                    }
                });
            }
        });
    });
    if let Some((id, e)) = open {
        app.open_env(&id, &e);
    }
}

enum Do {
    Save,
    Cancel,
    Import,
    Paste(String),
    Delete,
    Use,
    Restore,
}

fn editor(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let Some(d) = &app.env_draft else { return };
    let Some(p) = app.cfg.projects.iter().find(|p| p.id == d.project_id).cloned() else {
        app.env_draft = None;
        return;
    };
    let stored = app.vault.vars(&p.id, &d.env).is_some();
    let others: Vec<(String, Vec<Var>)> =
        app.vault.sets(&p.id).into_iter().flatten().filter(|(e, _)| **e != d.env).map(|(e, v)| (e.clone(), v.clone())).collect();
    let file = crate::env::target(&p);
    let file_label = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let can_restore = crate::env::has_backup(&app.paths.env_backups, &p.id);
    let dirty = d.dirty();
    let mut act: Option<Do> = None;

    kit::panel(ui, pal, |ui| {
        let Some(d) = app.env_draft.as_mut() else { return };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} · {}", p.title, d.env)).text_style(TextStyle::Name("title".into())).color(pal.text()));
            ui.label(mono(&file_label).color(pal.faint())).on_hover_text(file.display().to_string());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::button(ui, pal, Kind::Primary, Some(ic::LOCK_SIMPLE), "Save").clicked() {
                    act = Some(Do::Save);
                }
                if kit::button(ui, pal, Kind::Ghost, None, if dirty { "Cancel" } else { "Close" }).clicked() {
                    act = Some(Do::Cancel);
                }
                ui.add_enabled_ui(stored && !dirty, |ui| {
                    if kit::button(ui, pal, Kind::Ghost, Some(ic::ARROWS_LEFT_RIGHT), "Switch to this").clicked() {
                        act = Some(Do::Use);
                    }
                });
            });
        });
        if d.exposed {
            ui.label(RichText::new(format!("{}  Git isn't ignoring {file_label}, so its values could be committed. Add it to .gitignore.", ic::WARNING)).color(pal.warn()));
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if kit::button(ui, pal, Kind::Secondary, Some(ic::DOWNLOAD_SIMPLE), "Import current file").on_hover_text("Adds the file's active lines. Commented-out lines are ignored.").clicked() {
                act = Some(Do::Import);
            }
            for (e, vars) in &others {
                if kit::button(ui, pal, Kind::Secondary, Some(ic::COPY), &format!("Copy from {e}")).clicked() {
                    d.merge(vars.clone());
                }
            }
            if kit::button(ui, pal, Kind::Secondary, Some(ic::CLIPBOARD_TEXT), "Paste lines").clicked() {
                d.paste = if d.paste.is_some() { None } else { Some(String::new()) };
            }
        });
        if let Some(text) = &mut d.paste {
            ui.add_space(6.0);
            ui.add(egui::TextEdit::multiline(text).code_editor().hint_text("KEY=value, one per line").desired_rows(5).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
            if kit::button(ui, pal, Kind::Secondary, Some(ic::PLUS), "Add these").clicked() {
                act = Some(Do::Paste(std::mem::take(text)));
            }
        }
        ui.add_space(8.0);
        kit::divider(ui, pal);
        ui.add_space(8.0);

        let mut remove: Option<usize> = None;
        for (i, row) in d.rows.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                kit::text_field(ui, &mut row.var.key, "NAME", 290.0, true);
                let w = (ui.available_width() - 2.0 * 40.0 - 20.0).max(120.0);
                let lines = row.var.value.lines().count();
                if lines > 1 && !row.revealed {
                    kit::cell(ui, w, mono(format!("••••••••  ({lines} lines)")).color(pal.sub()));
                } else if lines > 1 {
                    ui.add(egui::TextEdit::multiline(&mut row.var.value).code_editor().desired_rows(3).desired_width(w).margin(vec2(8.0, 6.0)));
                } else {
                    ui.add(
                        egui::TextEdit::singleline(&mut row.var.value)
                            .password(!row.revealed)
                            .hint_text("empty")
                            .font(TextStyle::Monospace)
                            .desired_width(w)
                            .margin(vec2(8.0, 6.0)),
                    );
                }
                let (icon, tip) = if row.revealed { (ic::EYE_SLASH, "Hide value") } else { (ic::EYE, "Show value") };
                if kit::icon_button(ui, pal, icon, tip).clicked() {
                    row.revealed = !row.revealed;
                }
                if kit::icon_button(ui, pal, ic::X, "Remove variable").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            d.rows.remove(i);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if kit::button(ui, pal, Kind::Ghost, Some(ic::PLUS), "Add variable").clicked() {
                d.rows.push(crate::app::Row { var: Var::default(), revealed: true });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if stored {
                    if app.confirm_delete.as_deref() == Some("envset") {
                        if kit::button(ui, pal, Kind::Danger, Some(ic::TRASH), "Confirm delete").clicked() {
                            act = Some(Do::Delete);
                        }
                        if kit::button(ui, pal, Kind::Ghost, None, "Keep").clicked() {
                            app.confirm_delete = None;
                        }
                    } else if kit::button(ui, pal, Kind::Ghost, Some(ic::TRASH), &format!("Delete {} here", d.env)).clicked() {
                        app.confirm_delete = Some("envset".into());
                    }
                }
                if can_restore
                    && kit::button(ui, pal, Kind::Ghost, Some(ic::ARROW_COUNTER_CLOCKWISE), "Restore previous file")
                        .on_hover_text(format!("Put back the last {file_label} that Tern replaced. Use it again to undo."))
                        .clicked()
                {
                    act = Some(Do::Restore);
                }
            });
        });
    });
    ui.add_space(10.0);

    match act {
        Some(Do::Save) => app.save_env(),
        Some(Do::Cancel) => app.env_draft = None,
        Some(Do::Import) => app.import_env(),
        Some(Do::Paste(t)) => {
            if t.trim().is_empty() {
                app.toast(ToastKind::Info, "Paste some KEY=value lines first.");
            } else {
                app.merge_env_text(&t);
                if let Some(d) = &mut app.env_draft {
                    d.paste = None;
                }
            }
        }
        Some(Do::Delete) => app.delete_env_set(),
        Some(Do::Use) => {
            let env = app.env_draft.as_ref().map(|d| d.env.clone()).unwrap_or_default();
            app.switch_project(&p.key, &env, false);
        }
        Some(Do::Restore) => app.restore_env_file(&p.key),
        None => {}
    }
}
