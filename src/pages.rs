mod about;
mod backup;
mod customize;
mod envs;
mod prompt_parts;
mod setup;
mod transfer;
mod update;
pub use about::about;
pub use backup::backup;
pub use customize::{appearance, prompt, shell};
pub use envs::envs;
pub use setup::setup;
pub use transfer::transfer;
pub use update::update;
use envs::{held_panel, live_label};
use crate::app::{App, ToastKind};
use crate::config::{Project, Session, Tab};
use crate::kit::{self, Kind};
use crate::live::{self, Listener, TabState};
use crate::prompt::{Scalar, Token};
use crate::theme::{self, Palette, color_to_hex, hex_to_color, mix};
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, RichText, Sense, TextStyle, Ui, vec2};
use egui_phosphor::regular as ic;

fn mono(s: impl Into<String>) -> RichText {
    RichText::new(s).text_style(TextStyle::Monospace)
}

// ── Sessions ─────────────────────────────────────────────────────────────────

pub fn sessions(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let mut add = false;
    kit::page_header(ui, &pal, "Sessions", "Sets of terminal tabs you start together. In a terminal, ss <name> does the same.", |ui| {
        add = kit::button(ui, &pal, Kind::Secondary, Some(ic::PLUS), "New session").clicked();
    });
    if add {
        app.cfg.sessions.push(Session { name: unique_name(&app.cfg.sessions.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), "session"), ..Default::default() });
        app.editing_session = Some(app.cfg.sessions.len() - 1);
    }

    if app.cfg.sessions.is_empty() {
        empty_state(ui, &pal, ic::ROCKET_LAUNCH, "No sessions yet", "A session opens one Windows Terminal tab per project and runs a command in each, such as your dev servers. Create one, then launch it here, from Ctrl K, or with ss <name>.");
        return;
    }

    held_panel(app, ui);
    let (listeners, infos) = {
        let s = app.live.snap.lock().unwrap();
        (s.listeners.clone(), s.projects.clone())
    };
    let env_names = app.cfg.envs.clone();
    let mut switch: Option<(usize, String)> = None;
    let project_keys: Vec<(String, String)> = app.cfg.projects.iter().map(|p| (p.key.clone(), p.title.clone())).collect();
    let mut launch: Option<usize> = None;
    let mut delete: Option<usize> = None;
    let mut duplicate: Option<usize> = None;

    for i in 0..app.cfg.sessions.len() {
        let editing = app.editing_session == Some(i);
        let s = app.cfg.sessions[i].clone();
        let states: Vec<TabState> = s.tabs.iter().map(|t| live::tab_state(&app.cfg, &s.name, t, &listeners)).collect();
        let known = states.iter().filter(|t| !matches!(t, TabState::NoPort)).count();
        let up = states.iter().filter(|t| matches!(t, TabState::Running(_))).count();
        let state_col = if known == 0 { pal.faint() } else if up == known { pal.ok() } else if up > 0 { pal.warn() } else { pal.surface1() };

        kit::panel(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                kit::dot(ui, state_col, if known == 0 { "No ports to watch in these commands" } else { "" });
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let name = if s.name.is_empty() { "untitled" } else { s.name.as_str() };
                    ui.label(RichText::new(name).text_style(TextStyle::Name("title".into())).color(pal.text()));
                    let mut meta = format!("{} tab{}", s.tabs.len(), if s.tabs.len() == 1 { "" } else { "s" });
                    if known > 0 {
                        meta.push_str(&format!(" · {up} of {known} running"));
                    }
                    if !s.description.is_empty() {
                        meta.push_str(&format!(" · {}", s.description));
                    }
                    ui.label(RichText::new(meta).small().color(pal.sub()));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!s.tabs.is_empty(), |ui| {
                        if kit::button(ui, &pal, Kind::Primary, Some(ic::PLAY), "Launch").clicked() {
                            launch = Some(i);
                        }
                    });
                    if !env_names.is_empty() {
                        let mut pick = s.env.clone();
                        egui::ComboBox::from_id_salt(("sessenv", i))
                            .width(130.0)
                            .selected_text(if pick.is_empty() { RichText::new("No env").color(pal.sub()) } else { mono(&pick) })
                            .show_ui(ui, |ui| {
                                for e in &env_names {
                                    // Picking the current one again re-applies it, e.g. after another session changed a shared project.
                                    if ui.selectable_value(&mut pick, e.clone(), mono(e)).clicked() {
                                        switch = Some((i, e.clone()));
                                    }
                                }
                                if ui.selectable_value(&mut pick, String::new(), "No env (leave files alone)").clicked() {
                                    switch = Some((i, String::new()));
                                }
                            })
                            .response
                            .on_hover_text("Switch every project in this session. Launch applies it too.");
                    }
                    let (icon, tip) = if editing { (ic::CHECK, "Done editing") } else { (ic::PENCIL_SIMPLE, "Edit session") };
                    if kit::icon_button(ui, &pal, icon, tip).clicked() {
                        app.editing_session = if editing { None } else { Some(i) };
                    }
                });
            });

            ui.add_space(6.0);
            if !editing {
                for (j, t) in s.tabs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        let (c, tip) = match &states[j] {
                            TabState::Running(l) => (pal.ok(), format!("Port {} is served by {} (PID {})", l.port, l.process, l.pid)),
                            TabState::Taken(l) => (pal.surface1(), format!("Not running here. Port {} is used by {} (PID {})", l.port, l.process, l.pid)),
                            TabState::Down(p) => (pal.surface1(), format!("Nothing is listening on port {p}")),
                            TabState::NoPort => (pal.faint().gamma_multiply(0.5), "No port in this command".to_string()),
                        };
                        kit::dot(ui, c, &tip);
                        let missing = !project_keys.iter().any(|(k, _)| k == &t.project);
                        let kcol = if missing { pal.err() } else { pal.text() };
                        kit::cell(ui, 150.0, mono(&t.project).color(kcol))
                            .on_hover_text(if missing { "This project key doesn't exist. Add it under Projects or edit the tab." } else { "" });
                        if !env_names.is_empty() && !missing {
                            let info = app.cfg.project(&t.project).and_then(|p| infos.get(&p.path));
                            let (text, col, tip) = live_label(&pal, info);
                            kit::cell(ui, 120.0, RichText::new(text).color(col)).on_hover_text(tip);
                        }
                        if let TabState::Taken(l) = &states[j] {
                            let by = live::owner(&app.cfg, l).unwrap_or_else(|| l.process.clone());
                            ui.label(RichText::new(format!("{} in use by {by}", l.port)).small().color(pal.warn())).on_hover_text(&tip);
                            ui.add_space(6.0);
                        }
                        ui.add(egui::Label::new(mono(&t.command).color(pal.sub())).truncate());
                    });
                }
                return;
            }

            // Editing
            ui.add_space(4.0);
            kit::divider(ui, &pal);
            ui.add_space(10.0);
            let s = &mut app.cfg.sessions[i];
            ui.horizontal(|ui| {
                kit::label_caps(ui, &pal, "NAME");
                kit::text_field(ui, &mut s.name, "e.g. daily", 180.0, true);
                ui.add_space(12.0);
                kit::label_caps(ui, &pal, "NOTE");
                kit::text_field(ui, &mut s.description, "What this session is for", ui.available_width(), false);
            });
            ui.add_space(8.0);
            let mut remove: Option<usize> = None;
            let mut swap: Option<(usize, usize)> = None;
            let n = s.tabs.len();
            for (j, t) in s.tabs.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(("tabproj", i, j))
                        .width(160.0)
                        .selected_text(mono(if t.project.is_empty() { "project" } else { &t.project }))
                        .show_ui(ui, |ui| {
                            for (k, title) in &project_keys {
                                ui.selectable_value(&mut t.project, k.clone(), format!("{k}  ·  {title}"));
                            }
                        });
                    if !env_names.is_empty() {
                        egui::ComboBox::from_id_salt(("tabenv", i, j))
                            .width(110.0)
                            .selected_text(if t.env.is_empty() { RichText::new("session env").color(pal.sub()) } else { mono(&t.env) })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut t.env, String::new(), "session env");
                                for e in &env_names {
                                    ui.selectable_value(&mut t.env, e.clone(), format!("always {e}"));
                                }
                            })
                            .response
                            .on_hover_text("Keep this project on one env, whatever the session uses");
                    }
                    let w = ui.available_width() - 3.0 * 36.0 - 24.0;
                    kit::text_field(ui, &mut t.command, "Command, e.g. npm run dev -- --port 3000 (empty opens a shell)", w, true);
                    ui.add_enabled_ui(j > 0, |ui| {
                        if kit::icon_button(ui, &pal, ic::CARET_UP, "Move up").clicked() {
                            swap = Some((j, j - 1));
                        }
                    });
                    ui.add_enabled_ui(j + 1 < n, |ui| {
                        if kit::icon_button(ui, &pal, ic::CARET_DOWN, "Move down").clicked() {
                            swap = Some((j, j + 1));
                        }
                    });
                    if kit::icon_button(ui, &pal, ic::X, "Remove tab").clicked() {
                        remove = Some(j);
                    }
                });
            }
            if let Some((a, b)) = swap {
                s.tabs.swap(a, b);
            }
            if let Some(j) = remove {
                s.tabs.remove(j);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if kit::button(ui, &pal, Kind::Ghost, Some(ic::PLUS), "Add tab").clicked() {
                    let first = project_keys.first().map(|p| p.0.clone()).unwrap_or_default();
                    s.tabs.push(Tab { project: first, ..Default::default() });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let key = format!("session:{i}");
                    if app.confirm_delete.as_deref() == Some(&key) {
                        if kit::button(ui, &pal, Kind::Danger, Some(ic::TRASH), "Confirm delete").clicked() {
                            delete = Some(i);
                        }
                        if kit::button(ui, &pal, Kind::Ghost, None, "Keep").clicked() {
                            app.confirm_delete = None;
                        }
                    } else {
                        if kit::button(ui, &pal, Kind::Ghost, Some(ic::TRASH), "Delete").clicked() {
                            app.confirm_delete = Some(key);
                        }
                        if kit::button(ui, &pal, Kind::Ghost, Some(ic::COPY), "Duplicate").clicked() {
                            duplicate = Some(i);
                        }
                    }
                });
            });
        });
        ui.add_space(10.0);
    }

    if let Some((i, e)) = switch {
        app.switch_session(i, &e);
    }
    if let Some(i) = launch {
        app.launch_session(i);
    }
    if let Some(i) = duplicate {
        let mut s = app.cfg.sessions[i].clone();
        s.name = unique_name(&app.cfg.sessions.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), &s.name);
        app.cfg.sessions.insert(i + 1, s);
        app.editing_session = Some(i + 1);
    }
    if let Some(i) = delete {
        let name = app.cfg.sessions.remove(i).name;
        app.editing_session = None;
        app.confirm_delete = None;
        app.toast(ToastKind::Info, format!("Deleted session “{name}”."));
    }
}

fn unique_name(existing: &[String], base: &str) -> String {
    let base = base.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
    let base = if base.is_empty() { "item" } else { base };
    if !existing.iter().any(|e| e == base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base}-{n}")).find(|c| !existing.contains(c)).unwrap()
}

fn empty_state(ui: &mut Ui, pal: &Palette, icon: &str, title: &str, body: &str) {
    kit::panel(ui, pal, |ui| {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(icon).size(30.0).color(pal.accent));
            ui.add_space(6.0);
            ui.label(RichText::new(title).text_style(TextStyle::Name("title".into())).color(pal.text()));
            ui.add_space(2.0);
            ui.set_max_width(460.0);
            ui.label(RichText::new(body).color(pal.sub()));
        });
        ui.add_space(24.0);
    });
}

// ── Projects ─────────────────────────────────────────────────────────────────

pub fn projects(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let mut add_path: Option<String> = None;
    kit::page_header(ui, &pal, "Projects", "Folders you jump to with g <key>. Click one to change it.", |ui| {
        if kit::button(ui, &pal, Kind::Secondary, Some(ic::FOLDER_PLUS), "Add project").clicked() {
            if let Some(dir) = rfd::FileDialog::new().set_title("Choose a project folder").pick_folder() {
                add_path = Some(dir.display().to_string());
            }
        }
    });
    if let Some(path) = add_path {
        let name = std::path::Path::new(&path).file_name().and_then(|s| s.to_str()).unwrap_or("project").to_string();
        let key = unique_name(&app.cfg.projects.iter().map(|p| p.key.clone()).collect::<Vec<_>>(), &name.to_lowercase().replace([' ', '_'], "-"));
        let tint = theme::ACCENTS[app.cfg.projects.len() % theme::ACCENTS.len()].to_string();
        app.cfg.projects.push(Project { key, title: name, path, color: tint, ..Default::default() });
        app.cfg.ensure_ids();
        app.editing_project = Some(app.cfg.projects.len() - 1);
    }

    if app.cfg.projects.is_empty() {
        empty_state(ui, &pal, ic::FOLDER_SIMPLE, "No projects yet", "Add a folder and give it a short key. Then g <key> jumps there from any terminal, and sessions can open tabs in it.");
        return;
    }

    ui.horizontal(|ui| {
        ui.label(RichText::new(ic::MAGNIFYING_GLASS).color(pal.sub()));
        kit::text_field(ui, &mut app.project_filter, "Filter by key, title or path", 320.0, false);
    });
    ui.add_space(10.0);

    let infos = app.live.snap.lock().unwrap().projects.clone();
    let q = app.project_filter.to_lowercase();
    let mut action: Option<(u8, String)> = None;
    let mut delete: Option<usize> = None;
    let mut browse: Option<usize> = None;

    kit::panel(ui, &pal, |ui| {
        let visible: Vec<usize> = (0..app.cfg.projects.len())
            .filter(|&i| {
                let p = &app.cfg.projects[i];
                q.is_empty() || p.key.to_lowercase().contains(&q) || p.title.to_lowercase().contains(&q) || p.path.to_lowercase().contains(&q)
            })
            .collect();
        if visible.is_empty() {
            ui.label(RichText::new(format!("No project matches “{}”.", app.project_filter)).color(pal.sub()));
        }
        for (n, &i) in visible.iter().enumerate() {
            if n > 0 {
                ui.add_space(4.0);
                kit::divider(ui, &pal);
                ui.add_space(4.0);
            }
            let p = app.cfg.projects[i].clone();
            let info = infos.get(&p.path).cloned().unwrap_or_default();
            let tint = pal.get(&p.color);
            let tint = if tint == Color32::MAGENTA { pal.accent } else { tint };
            let row_top = ui.cursor().min;
            // Register the row-wide click first (using last frame's height) so the buttons drawn on top win.
            let row_id = ui.scope_id().with(("prow", i));
            let prev_h: f32 = ui.data(|d| d.get_temp(row_id)).unwrap_or(0.0);
            if prev_h > 0.0 {
                let rr = egui::Rect::from_min_size(row_top, vec2(ui.max_rect().right() - row_top.x, prev_h));
                if ui.interact(rr, row_id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.editing_project = if app.editing_project == Some(i) { None } else { Some(i) };
                }
            }

            let r = ui.horizontal(|ui| {
                kit::dot(ui, tint, "");
                kit::cell(ui, 130.0, mono(&p.key).color(pal.text()));
                // The branch and stack labels show only where they leave the name enough room.
                let label_w = |s: &str| ui.painter().layout_no_wrap(s.to_string(), egui::FontId::proportional(12.0), pal.text()).size().x + 14.0 + ui.spacing().item_spacing.x;
                let mut room = ui.available_width() - 4.0 * (ui.spacing().interact_size.y.max(32.0) + ui.spacing().item_spacing.x) - 24.0;
                let branch = info.branch.as_ref().filter(|b| room - label_w(&format!("{} {b}", ic::GIT_BRANCH)) > 130.0);
                room -= branch.map_or(0.0, |b| label_w(&format!("{} {b}", ic::GIT_BRANCH)));
                let stack_w: f32 = info.stack.iter().map(|s| label_w(s)).sum();
                let show_stack = room - stack_w > 200.0;
                room -= if show_stack { stack_w } else { 0.0 };
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.set_max_width(room.max(120.0));
                    ui.add(egui::Label::new(RichText::new(&p.title).color(pal.text())).truncate());
                    let path_col = if info.exists || infos.is_empty() { pal.faint() } else { pal.err() };
                    ui.add(egui::Label::new(mono(&p.path).size(11.5).color(path_col)).truncate())
                        .on_hover_text(if info.exists || infos.is_empty() { p.path.clone() } else { format!("{} doesn't exist", p.path) });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if kit::icon_button(ui, &pal, ic::PENCIL_SIMPLE, "Edit").clicked() {
                        app.editing_project = if app.editing_project == Some(i) { None } else { Some(i) };
                    }
                    if kit::icon_button(ui, &pal, ic::FOLDER_OPEN, "Reveal in Explorer").clicked() {
                        action = Some((2, p.key.clone()));
                    }
                    if kit::icon_button(ui, &pal, ic::CODE, "Open in editor").clicked() {
                        action = Some((1, p.key.clone()));
                    }
                    if kit::icon_button(ui, &pal, ic::TERMINAL_WINDOW, "Open a terminal tab here").clicked() {
                        action = Some((0, p.key.clone()));
                    }
                    ui.add_space(8.0);
                    for s in info.stack.iter().rev().filter(|_| show_stack) {
                        kit::chip(ui, &pal, None, s, pal.get("sapphire"));
                    }
                    if let Some(b) = branch {
                        kit::chip(ui, &pal, Some(ic::GIT_BRANCH), b, pal.ok());
                    }
                });
            });
            let h = r.response.rect.bottom() - row_top.y;
            ui.data_mut(|d| d.insert_temp(row_id, h));

            if app.editing_project == Some(i) {
                ui.add_space(8.0);
                let pr = &mut app.cfg.projects[i];
                egui::Grid::new(("pedit", i)).num_columns(2).spacing(vec2(12.0, 8.0)).show(ui, |ui| {
                    kit::label_caps(ui, &pal, "KEY");
                    kit::text_field(ui, &mut pr.key, "short key for g <key>", 200.0, true);
                    ui.end_row();
                    kit::label_caps(ui, &pal, "TITLE");
                    kit::text_field(ui, &mut pr.title, "Shown in tab titles", 360.0, false);
                    ui.end_row();
                    kit::label_caps(ui, &pal, "PATH");
                    ui.horizontal(|ui| {
                        kit::text_field(ui, &mut pr.path, r"D:\path\to\project", 480.0, true);
                        if kit::icon_button(ui, &pal, ic::FOLDER_OPEN, "Browse…").clicked() {
                            browse = Some(i);
                        }
                    });
                    ui.end_row();
                    kit::label_caps(ui, &pal, "ENV FILE");
                    kit::text_field(ui, &mut pr.env_file, &format!("{} (automatic)", crate::env::file_name(std::path::Path::new(&pr.path), "")), 200.0, true);
                    ui.end_row();
                    kit::label_caps(ui, &pal, "TINT");
                    ui.horizontal(|ui| {
                        for k in theme::ACCENTS {
                            if swatch(ui, &pal, pal.get(k), pr.color == k, k).clicked() {
                                pr.color = k.to_string();
                            }
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if kit::button(ui, &pal, Kind::Secondary, Some(ic::CHECK), "Done").clicked() {
                        app.editing_project = None;
                    }
                    let used: Vec<String> = app.cfg.sessions.iter().filter(|s| s.tabs.iter().any(|t| t.project == app.cfg.projects[i].key)).map(|s| s.name.clone()).collect();
                    let key = format!("project:{i}");
                    if app.confirm_delete.as_deref() == Some(&key) {
                        if kit::button(ui, &pal, Kind::Danger, Some(ic::TRASH), "Confirm delete").clicked() {
                            delete = Some(i);
                        }
                        let envs = app.vault.sets(&p.id).map_or(0, |s| s.len());
                        if envs > 0 {
                            ui.label(RichText::new(format!("Also deletes its {envs} saved env{}", if envs == 1 { "" } else { "s" })).small().color(pal.warn()));
                        }
                        if !used.is_empty() {
                            ui.label(RichText::new(format!("Used by: {}", used.join(", "))).small().color(pal.warn()));
                        }
                    } else if kit::button(ui, &pal, Kind::Ghost, Some(ic::TRASH), "Delete").clicked() {
                        app.confirm_delete = Some(key);
                    }
                });
                ui.add_space(4.0);
            }
        }
    });

    if let Some(i) = browse {
        if let Some(dir) = rfd::FileDialog::new().set_directory(&app.cfg.projects[i].path).pick_folder() {
            app.cfg.projects[i].path = dir.display().to_string();
        }
    }
    if let Some(i) = delete {
        let p = app.cfg.projects.remove(i);
        app.forget_project(&p.id);
        app.editing_project = None;
        app.confirm_delete = None;
        app.toast(ToastKind::Info, format!("Removed project “{}”. The folder wasn't touched.", p.key));
    }
    match action {
        Some((0, k)) => app.open_terminal(&k),
        Some((1, k)) => app.open_editor(&k),
        Some((2, k)) => app.open_explorer(&k),
        _ => {}
    }
}

fn swatch(ui: &mut Ui, pal: &Palette, c: Color32, selected: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    if selected {
        ui.painter().circle_stroke(rect.center(), 12.0, egui::Stroke::new(2.0, pal.text()));
    }
    ui.painter().circle_filled(rect.center(), 8.0 + 1.0 * t, c);
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ── Ports ────────────────────────────────────────────────────────────────────

/// Process names that are almost always something a developer started.
const DEV_RUNTIMES: &[&str] = &[
    "node", "python", "python3", "pythonw", "uvicorn", "gunicorn", "deno", "bun", "java", "javaw", "dotnet", "go", "ruby", "php",
    "php-cgi", "cargo", "rustc", "nginx", "httpd", "caddy", "postgres", "mysqld", "mongod", "redis-server", "docker", "com.docker.backend",
    "wslrelay", "vite", "esbuild", "air", "flask", "celery", "pwsh", "powershell",
];

fn is_dev(l: &Listener, project_paths: &[String]) -> bool {
    let name = l.process.to_ascii_lowercase();
    DEV_RUNTIMES.iter().any(|d| name == *d)
        || project_paths.iter().any(|p| !p.is_empty() && l.cmd.to_ascii_lowercase().contains(&p.to_ascii_lowercase()))
}

pub fn ports(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let mut refresh = false;
    let mut free: Option<u16> = None;
    kit::page_header(ui, &pal, "Ports", "Processes listening for connections on this machine. Refreshes every few seconds.", |ui| {
        if kit::icon_button(ui, &pal, ic::ARROW_CLOCKWISE, "Refresh now").clicked() {
            refresh = true;
        }
        let go = kit::button(ui, &pal, Kind::Danger, Some(ic::PROHIBIT), "Free port");
        let r = kit::text_field(ui, &mut app.free_port, "3000", 72.0, true);
        if go.clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
            match app.free_port.trim().parse::<u16>() {
                Ok(p) => free = Some(p),
                Err(_) => app.toast(ToastKind::Err, "Enter a port number between 1 and 65535."),
            }
        }
    });
    if refresh {
        app.live.refresh();
    }

    let (listeners, error, updated) = {
        let s = app.live.snap.lock().unwrap();
        (s.listeners.clone(), s.error.clone(), s.updated)
    };
    if let Some(p) = free {
        let pids: Vec<u32> = listeners.iter().filter(|l| l.port == p).map(|l| l.pid).collect();
        if pids.is_empty() {
            app.toast(ToastKind::Info, format!("Nothing is listening on port {p}."));
        }
        for pid in pids {
            app.kill(pid, p);
        }
        app.free_port.clear();
    }

    // Say which session and project each server belongs to.
    let owners: std::collections::HashMap<(u16, u32), String> =
        listeners.iter().filter_map(|l| Some(((l.port, l.pid), live::owner(&app.cfg, l)?))).collect();

    ui.horizontal(|ui| {
        kit::segmented(ui, &pal, &mut app.dev_only, &[(true, "Dev servers"), (false, "Everything")]);
        ui.add_space(8.0);
        ui.label(RichText::new(ic::MAGNIFYING_GLASS).color(pal.sub()));
        kit::text_field(ui, &mut app.port_filter, "Filter by port or process", 220.0, false);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(t) = updated {
                ui.label(RichText::new(format!("updated {}s ago", t.elapsed().as_secs())).small().color(pal.faint()));
            }
        });
    });
    ui.add_space(10.0);
    if let Some(e) = error {
        ui.label(RichText::new(format!("{}  {e}", ic::WARNING)).color(pal.err()));
    }

    let q = app.port_filter.to_lowercase();
    let project_paths: Vec<String> = app.cfg.projects.iter().map(|p| p.path.clone()).collect();
    let rows: Vec<&Listener> = listeners
        .iter()
        .filter(|l| !app.dev_only || owners.contains_key(&(l.port, l.pid)) || is_dev(l, &project_paths))
        .filter(|l| q.is_empty() || l.port.to_string().contains(&q) || l.process.to_lowercase().contains(&q))
        .collect();

    kit::panel(ui, &pal, |ui| {
        if rows.is_empty() {
            ui.label(RichText::new(if updated.is_none() { "Reading the port table…" } else { "Nothing matches. Switch to Everything to include system services." }).color(pal.sub()));
            return;
        }
        let w = ui.available_width();
        let cols = [86.0, 170.0, 80.0, 90.0];
        ui.horizontal(|ui| {
            for (label, cw) in ["PORT", "PROCESS", "PID", "MEMORY"].iter().zip(cols) {
                kit::cell(ui, cw, RichText::new(*label).text_style(TextStyle::Name("label".into())).color(pal.faint()));
            }
            ui.label(RichText::new("BELONGS TO").text_style(TextStyle::Name("label".into())).color(pal.faint()));
        });
        ui.add_space(2.0);
        for l in rows {
            kit::divider(ui, &pal);
            ui.horizontal(|ui| {
                ui.set_width(w);
                let h = ui.spacing().interact_size.y;
                kit::cell(ui, cols[0], mono(format!(":{}", l.port)).color(pal.text()));
                kit::cell(ui, cols[1], RichText::new(&l.process).color(pal.text()))
                    .on_hover_text(if l.cmd.is_empty() { l.process.clone() } else { l.cmd.clone() });
                kit::cell(ui, cols[2], mono(l.pid.to_string()).color(pal.sub()));
                let mem = if l.memory_mb < 0.5 { "—".to_string() } else { format!("{:.0} MB", l.memory_mb) };
                kit::cell(ui, cols[3], mono(mem).color(pal.sub())).on_hover_text("Working set. — means Windows didn't let Tern read it.");
                match owners.get(&(l.port, l.pid)) {
                    Some(o) => kit::chip(ui, &pal, Some(ic::ROCKET_LAUNCH), o, pal.accent),
                    None => {
                        ui.label(RichText::new(format!("{} {}", l.addr, "")).small().color(pal.faint()));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.confirm_kill == Some(l.pid) {
                        if kit::button(ui, &pal, Kind::Danger, None, "Confirm stop").clicked() {
                            app.kill(l.pid, l.port);
                        }
                        if kit::button(ui, &pal, Kind::Ghost, None, "Cancel").clicked() {
                            app.confirm_kill = None;
                        }
                    } else if kit::icon_button_tinted(ui, &pal, ic::STOP, &format!("Stop {} (PID {})", l.process, l.pid), pal.err()).clicked() {
                        app.confirm_kill = Some(l.pid);
                    }
                });
            });
        }
    });
}
