//! Envs page: pick a project on the left, edit its variables for each env on the right.
use super::{empty_state, mono};
use crate::app::{App, EnvDraft, Row, ToastKind};
use crate::env::State;
use crate::kit::{self, Kind};
use crate::live::ProjectInfo;
use crate::theme::Palette;
use crate::vault::Var;
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, RichText, Sense, TextStyle, Ui, vec2};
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

/// Fills the height it is given: projects on the left, the selected one's variables on the right.
pub fn envs(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let has_envs = !app.cfg.envs.is_empty();
    kit::page_header(ui, &pal, "Envs", "Each project's variables by env, encrypted on this PC.", |ui| {
        if has_envs && kit::button(ui, &pal, Kind::Secondary, None, if app.env_manage { "Done" } else { "Edit envs" }).on_hover_text("Add, rename or delete env names").clicked() {
            app.env_manage = !app.env_manage;
            app.env_rename = None;
            app.confirm_delete = None;
        }
    });

    if let Some(e) = app.vault_error.clone() {
        kit::panel(ui, &pal, |ui| {
            ui.label(RichText::new("The env vault couldn't be opened").text_style(TextStyle::Name("title".into())).color(pal.err()));
            ui.label(RichText::new(format!("{e}. Nothing has been overwritten. To go back one save, close Tern and copy vault.bin.bak over vault.bin in {}.", app.paths.dir.display())).color(pal.text()));
        });
        return;
    }
    if app.cfg.projects.is_empty() {
        empty_state(ui, &pal, ic::FOLDER_SIMPLE, "No projects yet", "Add your projects first. Each one keeps its own variables for every env.");
        return;
    }
    if !has_envs {
        first_env(app, ui, &pal);
        return;
    }
    held_panel(app, ui);
    app.ensure_draft();

    let full = ui.available_rect_before_wrap();
    ui.allocate_rect(full, Sense::hover());
    let list_w = (full.width() * 0.28).clamp(196.0, 280.0);
    let (left, right) = full.split_left_right_at_x(full.left() + list_w);
    let right = egui::Rect::from_min_max(right.min + vec2(12.0, 0.0), right.max);
    let rad = CornerRadius::same(kit::radius(ui).nw.saturating_add(7));
    for r in [left, right] {
        ui.painter().rect_filled(r, rad, pal.mantle());
    }
    let mut lui = ui.new_child(egui::UiBuilder::new().id_salt("env-projects").max_rect(left.shrink(6.0)));
    project_list(app, &mut lui, &pal);
    let mut rui = ui.new_child(egui::UiBuilder::new().id_salt("env-editor").max_rect(right.shrink2(vec2(18.0, 14.0))));
    if app.env_manage {
        manage(app, &mut rui, &pal);
    } else {
        editor(app, &mut rui, &pal);
    }
}

fn first_env(app: &mut App, ui: &mut Ui, pal: &Palette) {
    empty_state(ui, pal, ic::KEY, "Name your first env", "Start with the one you use today, such as local. Then import each project's env file into it.");
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if kit::button(ui, pal, Kind::Primary, None, "Add local and staging").clicked() {
            app.cfg.envs = vec!["local".into(), "staging".into()];
        }
        ui.label(RichText::new("or").color(pal.sub()));
        add_field(app, ui, pal);
    });
}

fn add_field(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let r = kit::text_field(ui, &mut app.new_env, "Another name", 160.0, true);
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if kit::button(ui, pal, Kind::Secondary, Some(ic::PLUS), "Add env").clicked() || enter && !app.new_env.trim().is_empty() {
        app.add_env();
    }
}

// ── Projects ──────────────────────────────────────────────────────────────────

fn project_list(app: &mut App, ui: &mut Ui, pal: &Palette) {
    const ROW: f32 = 46.0;
    let infos = app.live.snap.lock().unwrap().projects.clone();
    if app.cfg.projects.len() > 8 {
        ui.add(egui::TextEdit::singleline(&mut app.env_filter).hint_text("Find a project").desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)));
        ui.add_space(2.0);
    } else {
        app.env_filter.clear();
    }
    let q = app.env_filter.trim().to_lowercase();
    let current = app.env_draft.as_ref().map(|d| (d.project_id.clone(), d.env.clone(), d.dirty()));
    let mut open: Option<String> = None;
    egui::ScrollArea::vertical().id_salt("env-project-list").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let shown: Vec<_> = app.cfg.projects.iter().filter(|p| q.is_empty() || p.key.to_lowercase().contains(&q) || p.title.to_lowercase().contains(&q)).collect();
        if shown.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("  No matches").color(pal.sub()));
        }
        for p in shown {
            let sel = current.as_ref().filter(|(id, ..)| *id == p.id);
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
            let bg = if sel.is_some() { pal.surface0() } else { pal.surface0().gamma_multiply(0.6 * t) };
            ui.painter().rect_filled(rect, kit::radius(ui), bg);
            let info = infos.get(&p.path);
            let empty = app.vault.sets(&p.id).is_none_or(|s| s.is_empty());
            let (text, col, tip) = if empty { ("nothing saved".to_string(), pal.faint(), "Open it to import its env file.") } else { live_label(pal, info) };
            let managed = !empty && matches!(info.and_then(|i| i.env.as_ref()), Some(State::Managed { .. }));
            let line = |s: &str, style: TextStyle, col: Color32, w: f32| {
                let mut job = egui::text::LayoutJob::simple_singleline(s.into(), style.resolve(ui.style()), col);
                job.wrap = egui::text::TextWrapping::truncate_at_width(w);
                ui.painter().layout_job(job)
            };
            let x = rect.left() + 12.0;
            let name = line(&p.key, TextStyle::Monospace, if sel.is_some() { pal.text() } else { pal.get("subtext1") }, rect.width() - 34.0);
            ui.painter().galley(egui::pos2(x, rect.top() + 7.0), name, pal.text());
            let mut sx = x;
            if managed {
                ui.painter().circle_filled(egui::pos2(x + 3.0, rect.bottom() - 14.0), 3.0, if col == pal.warn() { col } else { pal.ok() });
                sx += 12.0;
            }
            let state = line(&text, TextStyle::Small, col, rect.right() - sx - 10.0);
            ui.painter().galley(egui::pos2(sx, rect.bottom() - 14.0 - state.size().y / 2.0), state, col);
            if sel.is_some_and(|(_, _, dirty)| *dirty) {
                ui.painter().circle_filled(egui::pos2(rect.right() - 14.0, rect.center().y), 3.5, pal.accent);
            }
            let tip = if tip.is_empty() { p.title.clone() } else { format!("{}. {tip}", p.title) };
            if r.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                open = Some(p.id.clone());
            }
        }
    });
    if let Some(id) = open {
        // Keep the env, so you can walk through every project's staging, for example.
        let env = current.map(|(_, e, _)| e).unwrap_or_default();
        app.open_env(&id, &env);
    }
}

// ── Env names ─────────────────────────────────────────────────────────────────

fn manage(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let mut rename: Option<(String, String)> = None;
    let mut delete: Option<String> = None;
    ui.label(RichText::new("Your envs").text_style(TextStyle::Name("title".into())).color(pal.text()));
    ui.label(RichText::new("Every project can hold its own values for each of these.").color(pal.sub()));
    ui.add_space(8.0);
    egui::ScrollArea::vertical().id_salt("env-names").auto_shrink([false, false]).show(ui, |ui| {
        for e in app.cfg.envs.clone() {
            let key = format!("env:{e}");
            let used = match app.vault.projects.values().filter(|s| s.contains_key(&e)).count() {
                0 => "no projects".to_string(),
                1 => "1 project".to_string(),
                n => format!("{n} projects"),
            };
            ui.horizontal(|ui| {
                ui.set_min_height(ui.spacing().interact_size.y + 6.0);
                if let Some((_, new)) = app.env_rename.as_mut().filter(|(old, _)| *old == e) {
                    let r = kit::text_field(ui, new, "name", 180.0, true);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if kit::button(ui, pal, Kind::Secondary, None, "Rename").clicked() || enter {
                        rename = Some((e.clone(), new.clone()));
                    }
                    if kit::button(ui, pal, Kind::Ghost, None, "Cancel").clicked() {
                        app.env_rename = None;
                    }
                    return;
                }
                let asking = app.confirm_delete.as_deref() == Some(&key);
                kit::cell(ui, 130.0, mono(&e).color(pal.text()));
                let note = if asking { format!("Deletes the values in {used}") } else { used };
                ui.label(RichText::new(note).color(if asking { pal.warn() } else { pal.sub() }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if asking {
                        // Keep takes the place the bin was in, so a double click can't delete.
                        if kit::button(ui, pal, Kind::Ghost, None, "Keep").clicked() {
                            app.confirm_delete = None;
                        }
                        if kit::button(ui, pal, Kind::Danger, None, "Delete").clicked() {
                            delete = Some(e.clone());
                        }
                    } else {
                        if kit::icon_button(ui, pal, ic::TRASH, "Delete").clicked() {
                            app.confirm_delete = Some(key);
                        }
                        if kit::icon_button(ui, pal, ic::PENCIL_SIMPLE, "Rename").clicked() {
                            app.env_rename = Some((e.clone(), e.clone()));
                        }
                    }
                });
            });
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| add_field(app, ui, pal));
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

// ── Variables ─────────────────────────────────────────────────────────────────

enum Do {
    Open(String),
    Save,
    Discard,
    Import,
    ImportFile,
    Export,
    Paste(String),
    Delete,
    Use,
    KeepEdits,
    DropEdits,
    Restore,
}

const CONFIRM: &str = "envset";

fn plural(n: usize) -> String {
    format!("{n} variable{}", if n == 1 { "" } else { "s" })
}

fn editor(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let Some(d) = &app.env_draft else { return };
    let Some(p) = app.cfg.projects.iter().find(|p| p.id == d.project_id).cloned() else { return };
    let env = d.env.clone();
    let stored = app.vault.vars(&p.id, &env).is_some();
    let others: Vec<(String, Vec<Var>)> =
        app.vault.sets(&p.id).into_iter().flatten().filter(|(e, v)| **e != env && !v.is_empty()).map(|(e, v)| (e.clone(), v.clone())).collect();
    let file = crate::env::target(&p);
    let file_label = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let can_restore = crate::env::has_backup(&app.paths.env_backups, &p.id);
    let dirty = d.dirty();
    let live = app.live.snap.lock().unwrap().projects.get(&p.path).and_then(|i| i.env.clone());
    let in_use = matches!(&live, Some(State::Managed { env: e, .. }) if *e == env);
    let held = app.env_held.iter().any(|(k, _)| *k == p.key);
    let tabs: Vec<(String, Option<usize>)> = app.cfg.envs.iter().map(|e| (e.clone(), app.vault.vars(&p.id, e).map(Vec::len))).collect();
    let confirming = app.confirm_delete.as_deref() == Some(CONFIRM);
    let next = app.env_next.is_some();
    let mut confirm: Option<bool> = None;
    let mut act: Option<Do> = None;
    let Some(d) = app.env_draft.as_mut() else { return };

    // Title, and what you can do with this env.
    ui.allocate_ui_with_layout(vec2(ui.available_width(), ui.spacing().interact_size.y), Layout::right_to_left(Align::Center), |ui| {
        // With unsaved changes, saving comes first; its bar is at the bottom.
        if in_use {
            // Edited outside Tern, it isn't quite: the banner below says so.
            if stored && matches!(live, Some(State::Managed { edited: false, .. })) {
                kit::chip(ui, pal, Some(ic::CHECK), "In use", pal.ok());
            }
        } else if stored && !dirty && kit::button(ui, pal, Kind::Primary, None, &format!("Use {env}")).on_hover_text(format!("Write these values to {file_label}")).clicked() {
            act = Some(Do::Use);
        }
        let more = kit::icon_button(ui, pal, ic::DOTS_THREE, "More");
        egui::Popup::menu(&more).show(|ui| {
            if kit::menu_item(ui, pal, ic::COPY, "Copy all as text", !d.rows.is_empty()) {
                let text: String = d.rows.iter().map(|r| format!("{}={}\n", r.var.key, r.var.value)).collect();
                ui.ctx().copy_text(text);
            }
            if kit::menu_item(ui, pal, ic::EXPORT, "Export to an env file…", !d.rows.is_empty()) {
                act = Some(Do::Export);
            }
            if kit::menu_item(ui, pal, ic::ARROW_COUNTER_CLOCKWISE, &format!("Restore previous {file_label}"), can_restore) {
                act = Some(Do::Restore);
            }
            if kit::menu_item(ui, pal, ic::TRASH, &format!("Delete these {env} values"), stored) {
                confirm = Some(true);
            }
        });
        let add = kit::button(ui, pal, Kind::Secondary, Some(ic::PLUS), "Add from");
        egui::Popup::menu(&add).show(|ui| add_from(ui, pal, d, &others, &file_label, live.is_some(), &mut act));
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(&p.title).text_style(TextStyle::Name("title".into())).color(pal.text())).truncate());
        });
    });
    ui.add_space(2.0);

    // One tab per env. The dot marks the one the project's file holds.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (e, n) in &tabs {
            let on = match &live {
                Some(State::Managed { env: l, edited }) if l == e => Some(if *edited { pal.warn() } else { pal.ok() }),
                _ => None,
            };
            if env_tab(ui, pal, e, *n, *e == env, on).clicked() {
                act = Some(Do::Open(e.clone()));
            }
        }
    });

    // Anything about the file that needs a decision.
    if let Some(State::Managed { env: from, edited: true }) = live.as_ref().filter(|_| !held) {
        banner(ui, pal, pal.warn(), "Edited outside Tern", |ui| {
            if tabs.iter().any(|(e, _)| e == from) {
                if kit::button(ui, pal, Kind::Secondary, None, &format!("Save to {from}")).clicked() {
                    act = Some(Do::KeepEdits);
                }
                let saved = tabs.iter().any(|(e, n)| e == from && n.is_some());
                if saved && kit::button(ui, pal, Kind::Ghost, None, "Undo the edits").on_hover_text("Puts the saved values back. The edited file is kept as a backup.").clicked() {
                    act = Some(Do::DropEdits);
                }
            }
        });
    }
    if d.exposed() {
        banner(ui, pal, pal.warn(), &format!("Git could commit {file_label}. Add it to .gitignore."), |_| {});
    }
    if confirming {
        banner(ui, pal, pal.err(), &format!("Delete the saved {env} values for {}?", p.title), |ui| {
            if kit::button(ui, pal, Kind::Danger, None, "Delete").clicked() {
                act = Some(Do::Delete);
            }
            if kit::button(ui, pal, Kind::Ghost, None, "Keep").clicked() {
                confirm = Some(false);
            }
        });
    }
    ui.add_space(2.0);
    kit::divider(ui, pal);

    // The save bar takes its place first; the variables scroll in what's left.
    let mut area = ui.available_rect_before_wrap();
    if dirty {
        let bar = area.with_min_y(area.bottom() - ui.spacing().interact_size.y - 10.0);
        area.max.y = bar.top() - 4.0;
        ui.painter().hline(bar.x_range(), bar.top(), egui::Stroke::new(1.0, crate::theme::hairline(pal)));
        let mut b = ui.new_child(egui::UiBuilder::new().id_salt("env-save").max_rect(bar.with_min_y(bar.top() + 10.0)).layout(Layout::right_to_left(Align::Center)));
        if kit::button(&mut b, pal, Kind::Primary, None, if next { "Save and continue" } else { "Save" }).on_hover_text("Ctrl S").clicked() {
            act = Some(Do::Save);
        }
        if kit::button(&mut b, pal, Kind::Ghost, None, "Discard").clicked() {
            act = Some(Do::Discard);
        }
        let (text, col) = match (next, in_use) {
            (true, _) => (format!("Save your changes to {env} first?"), pal.warn()),
            (_, true) => (format!("Unsaved. Saving also updates {file_label}."), pal.sub()),
            _ => ("Unsaved changes".to_string(), pal.sub()),
        };
        b.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(text).color(col)).truncate()));
    }
    let mut body = ui.new_child(egui::UiBuilder::new().id_salt("env-vars").max_rect(area));
    let ui = &mut body;

    if let Some(text) = &mut d.paste {
        // A long paste scrolls, so the buttons below stay in view.
        egui::ScrollArea::vertical().id_salt("env-paste").max_height((area.height() - 60.0).clamp(80.0, 260.0)).show(ui, |ui| {
            let hint = "KEY=value lines, YAML (Kubernetes, Docker Compose) or JSON";
            let r = ui.add(egui::TextEdit::multiline(text).code_editor().hint_text(hint).desired_rows(5).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
            if std::mem::take(&mut d.focus_new) {
                r.request_focus();
            }
        });
        let mut close = false;
        ui.horizontal(|ui| {
            if kit::button(ui, pal, Kind::Secondary, None, "Add these").clicked() {
                act = Some(Do::Paste(text.clone()));
            }
            close = kit::button(ui, pal, Kind::Ghost, None, "Cancel").clicked();
        });
        if close {
            d.paste = None;
        }
        ui.add_space(6.0);
    } else if d.rows.is_empty() {
        ui.add_space(10.0);
        ui.label(RichText::new(format!("No {env} values yet")).text_style(TextStyle::Name("title".into())).color(pal.text()));
        ui.label(RichText::new("Start from one of these, then change what differs.").color(pal.sub()));
        ui.add_space(4.0);
        add_from(ui, pal, d, &others, &file_label, live.is_some(), &mut act);
        if kit::menu_item(ui, pal, ic::PLUS, "Type them in", true) {
            d.add_row();
        }
    }
    if !d.rows.is_empty() {
        variables(ui, pal, d, &others);
    }

    if let Some(on) = confirm {
        app.confirm_delete = on.then(|| CONFIRM.into());
    }
    match act {
        Some(Do::Open(e)) => app.open_env(&p.id, &e),
        Some(Do::Save) => app.save_env(),
        Some(Do::Discard) => app.discard_env(),
        Some(Do::Import) => app.import_env(),
        Some(Do::ImportFile) => {
            if let Some(f) = rfd::FileDialog::new().set_title("Choose an env file").set_directory(&p.path).pick_file() {
                app.import_env_file(&f);
            }
        }
        Some(Do::Export) => app.export_env(),
        Some(Do::Paste(t)) => {
            if t.trim().is_empty() {
                app.toast(ToastKind::Info, "Paste some variables first.");
            } else if app.merge_env_text(&t) {
                // Otherwise the text stays, to be fixed.
                if let Some(d) = &mut app.env_draft {
                    d.paste = None;
                }
            }
        }
        Some(Do::Delete) => app.delete_env_set(),
        Some(Do::Use) => app.switch_project(&p.key, &env, false),
        Some(Do::KeepEdits) => {
            if let Some(from) = app.edited_env(&p.key) {
                app.save_edits_and_switch(&p.key, &from, &from);
            }
        }
        Some(Do::DropEdits) => {
            if let Some(from) = app.edited_env(&p.key) {
                app.switch_project(&p.key, &from, true);
            }
        }
        Some(Do::Restore) => app.restore_env_file(&p.key),
        None => {}
    }
}

/// The ways to fill an env, shown in a menu and in the empty editor.
fn add_from(ui: &mut Ui, pal: &Palette, d: &mut EnvDraft, others: &[(String, Vec<Var>)], file_label: &str, has_file: bool, act: &mut Option<Do>) {
    if kit::menu_item(ui, pal, ic::FILE_TEXT, &format!("This project's {file_label}"), has_file) {
        *act = Some(Do::Import);
    }
    for (e, vars) in others {
        if kit::menu_item(ui, pal, ic::COPY, &format!("{e} ({})", plural(vars.len())), true) {
            d.merge(vars.clone());
        }
    }
    if kit::menu_item(ui, pal, ic::CLIPBOARD_TEXT, "Pasted lines", true) {
        d.paste = Some(String::new());
        d.focus_new = true;
    }
    if kit::menu_item(ui, pal, ic::FOLDER_OPEN, "Another env file…", true) {
        *act = Some(Do::ImportFile);
    }
}

fn env_tab(ui: &mut Ui, pal: &Palette, name: &str, n: Option<usize>, selected: bool, live: Option<Color32>) -> egui::Response {
    let col = if selected { pal.text() } else { pal.sub() };
    let g = ui.painter().layout_no_wrap(name.into(), TextStyle::Monospace.resolve(ui.style()), col);
    let c = ui.painter().layout_no_wrap(n.map(|n| n.to_string()).unwrap_or_else(|| "–".into()), egui::FontId::proportional(12.0), pal.sub());
    let dot = if live.is_some() { 14.0 } else { 0.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(24.0 + dot + g.size().x + 8.0 + c.size().x, ui.spacing().interact_size.y), Sense::click());
    let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.12);
    let bg = if selected { pal.surface1() } else { pal.surface0().gamma_multiply(t) };
    ui.painter().rect_filled(rect, kit::radius(ui), bg);
    let mut x = rect.left() + 12.0;
    if let Some(c) = live {
        ui.painter().circle_filled(egui::pos2(x + 3.0, rect.center().y), 3.5, c);
        x += dot;
    }
    let w = g.size().x;
    ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, col);
    ui.painter().galley(egui::pos2(x + w + 8.0, rect.center().y - c.size().y / 2.0), c, pal.sub());
    let tip = match (n, live) {
        (_, Some(_)) => "The project's env file is on this one".to_string(),
        (Some(n), _) => plural(n),
        (None, _) => "Nothing saved yet".to_string(),
    };
    r.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn banner(ui: &mut Ui, pal: &Palette, tint: Color32, text: &str, actions: impl FnOnce(&mut Ui)) {
    ui.add_space(2.0);
    egui::Frame::new().fill(crate::theme::mix(pal.mantle(), tint, 0.12)).corner_radius(kit::radius(ui)).inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
        ui.allocate_ui_with_layout(vec2(ui.available_width(), ui.spacing().interact_size.y), Layout::right_to_left(Align::Center), |ui| {
            actions(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(text).color(pal.text())).truncate()).on_hover_text(text);
            });
        });
    });
}

fn variables(ui: &mut Ui, pal: &Palette, d: &mut EnvDraft, others: &[(String, Vec<Var>)]) {
    ui.horizontal(|ui| {
        if d.rows.len() > 6 {
            kit::text_field(ui, &mut d.filter, "Find a variable", 180.0, false);
        } else {
            d.filter.clear();
            ui.label(RichText::new(plural(d.rows.len())).color(pal.sub()));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let all = d.rows.iter().all(|r| r.revealed);
            let (icon, label) = if all { (ic::EYE_SLASH, "Hide values") } else { (ic::EYE, "Show values") };
            if kit::button(ui, pal, Kind::Ghost, Some(icon), label).clicked() {
                d.rows.iter_mut().for_each(|r| r.revealed = !all);
            }
        });
    });

    let q = d.filter.trim().to_lowercase();
    let mut remove: Option<usize> = None;
    let mut add = false;
    let mut copy: Vec<Var> = vec![];
    let focus_new = std::mem::take(&mut d.focus_new);
    let last = d.rows.len() - 1;
    let names: Vec<String> = d.rows.iter().map(|r| r.var.key.trim().to_string()).collect();
    egui::ScrollArea::vertical().id_salt(("env-rows", &d.project_id, &d.env)).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let mut shown = 0;
        for (i, row) in d.rows.iter_mut().enumerate() {
            if !q.is_empty() && !names[i].to_lowercase().contains(&q) {
                continue;
            }
            shown += 1;
            let line = |ui: &mut Ui| {
                // Two icon buttons, the gaps between all four, and room for the scroll bar.
                let fields = ui.available_width() - 2.0 * ui.spacing().interact_size.y.max(32.0) - 3.0 * 6.0 - 12.0;
                let twice = !names[i].is_empty() && names.iter().filter(|n| **n == names[i]).count() > 1;
                let name = ui.add(
                    egui::TextEdit::singleline(&mut row.var.key)
                        .hint_text("NAME")
                        .font(TextStyle::Monospace)
                        .text_color(if twice { pal.err() } else { pal.text() })
                        .desired_width(fields * 0.44)
                        .align(egui::Align2::LEFT_CENTER)
                        .margin(vec2(8.0, 6.0)),
                );
                if focus_new && i == last {
                    name.request_focus();
                    name.scroll_to_me(None);
                }
                if twice {
                    name.on_hover_text("This name is listed twice");
                }
                let w = fields * 0.56;
                let lines = row.var.value.lines().count();
                if lines > 1 && !row.revealed {
                    kit::cell(ui, w, mono(format!("••••••••  ({lines} lines)")).color(pal.sub()));
                } else if lines > 1 {
                    ui.add(egui::TextEdit::multiline(&mut row.var.value).code_editor().desired_rows(3).desired_width(w).margin(vec2(8.0, 6.0)));
                } else {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut row.var.value)
                            .password(!row.revealed)
                            .hint_text("empty")
                            .font(TextStyle::Monospace)
                            .desired_width(w)
                            .align(egui::Align2::LEFT_CENTER)
                            .margin(vec2(8.0, 6.0)),
                    );
                    // Enter on the last one starts the next, for typing in several.
                    add |= i == last && !names[i].is_empty() && r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter));
                }
                let (icon, tip) = if row.revealed { (ic::EYE_SLASH, "Hide value") } else { (ic::EYE, "Show value") };
                if kit::icon_button_tinted(ui, pal, icon, tip, pal.faint()).clicked() {
                    row.revealed = !row.revealed;
                }
                if kit::icon_button_tinted(ui, pal, ic::X, "Remove variable", pal.faint()).clicked() {
                    remove = Some(i);
                }
            };
            ui.push_id(i, |ui| ui.horizontal(line));
        }
        if shown == 0 {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("No variable matches “{}”.", d.filter.trim())).color(pal.sub()));
        }
        ui.add_space(2.0);
        add |= kit::button(ui, pal, Kind::Ghost, Some(ic::PLUS), "Add variable").clicked();

        // A variable one env has and this one lacks is easy to miss until a switch breaks the app.
        for (e, vars) in others.iter().filter(|_| q.is_empty()) {
            let missing: Vec<&Var> = vars.iter().filter(|v| !names.contains(&v.key)).collect();
            if missing.is_empty() {
                continue;
            }
            let text = format!("Only in {e}: {}", missing.iter().map(|v| v.key.as_str()).collect::<Vec<_>>().join(", "));
            ui.allocate_ui_with_layout(vec2(ui.available_width(), ui.spacing().interact_size.y), Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                if kit::button(ui, pal, Kind::Ghost, None, "Add here").on_hover_text(format!("Adds them with {e}'s values, for you to change")).clicked() {
                    copy = missing.iter().map(|v| (*v).clone()).collect();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&text).color(pal.sub())).truncate()).on_hover_text(&text);
                });
            });
        }
        ui.add_space(8.0);
    });
    d.rows.extend(copy.into_iter().map(|var| Row { var, revealed: true }));
    if let Some(i) = remove {
        d.rows.remove(i);
    }
    if add {
        d.add_row();
    }
}
