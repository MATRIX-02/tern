use crate::app::{App, Page, PromptTab, ToastKind, layout_ansi};
use crate::config::{Alias, Command, Density, Project, Session, Tab};
use crate::kit::{self, Kind};
use crate::live::{Listener, port_in_command};
use crate::prompt::{KNOWN_MODULES, Scalar, Token};
use crate::theme::{self, Flavour, Palette, color_to_hex, hex_to_color, mix};
use crate::generate;
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, RichText, Sense, TextStyle, Ui, vec2};
use egui_phosphor::regular as ic;

fn mono(s: impl Into<String>) -> RichText {
    RichText::new(s).text_style(TextStyle::Monospace)
}

fn listener_for(snap: &[Listener], port: u16) -> Option<&Listener> {
    snap.iter().find(|l| l.port == port)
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

    let listeners = app.live.snap.lock().unwrap().listeners.clone();
    let project_keys: Vec<(String, String)> = app.cfg.projects.iter().map(|p| (p.key.clone(), p.title.clone())).collect();
    let mut launch: Option<usize> = None;
    let mut delete: Option<usize> = None;
    let mut duplicate: Option<usize> = None;

    for i in 0..app.cfg.sessions.len() {
        let editing = app.editing_session == Some(i);
        let s = app.cfg.sessions[i].clone();
        let ports: Vec<Option<u16>> = s.tabs.iter().map(|t| port_in_command(&t.command)).collect();
        let known = ports.iter().flatten().count();
        let up = ports.iter().flatten().filter(|p| listener_for(&listeners, **p).is_some()).count();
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
                        let (c, tip) = match ports[j] {
                            Some(p) => match listener_for(&listeners, p) {
                                Some(l) => (pal.ok(), format!("Port {p} is served by {} (PID {})", l.process, l.pid)),
                                None => (pal.surface1(), format!("Nothing is listening on port {p}")),
                            },
                            None => (pal.faint().gamma_multiply(0.5), "No port in this command".to_string()),
                        };
                        kit::dot(ui, c, &tip);
                        let missing = !project_keys.iter().any(|(k, _)| k == &t.project);
                        let kcol = if missing { pal.err() } else { pal.text() };
                        kit::cell(ui, 150.0, mono(&t.project).color(kcol))
                            .on_hover_text(if missing { "This project key doesn't exist. Add it under Projects or edit the tab." } else { "" });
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
                    let w = ui.available_width() - 3.0 * 36.0 - 8.0;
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
                    s.tabs.push(Tab { project: first, command: String::new() });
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
    kit::page_header(ui, &pal, "Projects", "Folders you jump to with g <key>. Click a row to preview your prompt there.", |ui| {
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
        app.cfg.projects.push(Project { key, title: name, path, color: tint });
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
            let selected = app.preview_project == p.key;
            let tint = pal.get(&p.color);
            let tint = if tint == Color32::MAGENTA { pal.accent } else { tint };
            let row_top = ui.cursor().min;

            let r = ui.horizontal(|ui| {
                kit::dot(ui, tint, "");
                kit::cell(ui, 130.0, mono(&p.key).color(if selected { pal.accent } else { pal.text() }));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.set_max_width((ui.available_width() - 360.0).max(160.0));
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
                    for s in info.stack.iter().rev() {
                        kit::chip(ui, &pal, None, s, pal.get("sapphire"));
                    }
                    if let Some(b) = &info.branch {
                        kit::chip(ui, &pal, Some(ic::GIT_BRANCH), b, pal.ok());
                    }
                });
            });
            let row_rect = egui::Rect::from_min_max(row_top, egui::pos2(ui.max_rect().right(), r.response.rect.bottom()));
            if ui.interact(row_rect, ui.id().with(("prow", i)), Sense::click()).clicked() {
                app.preview_project = p.key.clone();
            }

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

    // Map ports to session tabs so the table can say what each server belongs to.
    let mut owners: std::collections::HashMap<u16, String> = Default::default();
    for s in &app.cfg.sessions {
        for t in &s.tabs {
            if let Some(p) = port_in_command(&t.command) {
                owners.entry(p).or_insert_with(|| format!("{} › {}", s.name, t.project));
            }
        }
    }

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
        .filter(|l| !app.dev_only || owners.contains_key(&l.port) || is_dev(l, &project_paths))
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
                match owners.get(&l.port) {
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

// ── Prompt ───────────────────────────────────────────────────────────────────

pub fn prompt(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::page_header(ui, &pal, "Prompt", "Your Starship prompt. The preview runs the real starship binary in the chosen folder.", |ui| {
        let mut ok = app.preview_ok;
        if kit::segmented(ui, &pal, &mut ok, &[(true, "Last command ok"), (false, "Failed")]) {
            app.preview_ok = ok;
        }
        let keys: Vec<(String, String)> = app.cfg.projects.iter().map(|p| (p.key.clone(), p.title.clone())).collect();
        egui::ComboBox::from_id_salt("preview-in")
            .width(190.0)
            .selected_text(format!("{}  {}", ic::FOLDER_SIMPLE, app.cfg.project(&app.preview_project).map(|p| p.title.as_str()).unwrap_or("Home")))
            .show_ui(ui, |ui| {
                for (k, t) in keys {
                    ui.selectable_value(&mut app.preview_project, k, t);
                }
            });
    });

    if !app.profile_connected() {
        notice(ui, &pal, ic::LINK, "Edits here are saved to Tern's starship.toml. Your terminals use it after you connect your profile under Shell.", Some(("Go to Shell", Page::Shell)), app);
        ui.add_space(10.0);
    }
    if let Some(e) = &app.prompt.parse_error {
        notice(ui, &pal, ic::WARNING, &format!("Your starship.toml didn't parse, so the editor started empty: {e}"), None, app);
        ui.add_space(10.0);
    }

    // Terminal-like preview surface
    let term = app.term_palette();
    let state = app.preview.state.lock().unwrap();
    let (result, running) = (state.result.clone(), state.running);
    drop(state);
    egui::Frame::new()
        .fill(term.crust())
        .corner_radius(CornerRadius::same(kit::radius(ui).nw.saturating_add(8)))
        .inner_margin(egui::Margin::symmetric(20, 18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(64.0);
            match result {
                Some(Ok(spans)) => {
                    let mut job = layout_ansi(&spans, &term, 15.0);
                    job.wrap.max_width = ui.available_width();
                    let cursor_col = term.text();
                    let galley = ui.painter().layout_job(job);
                    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                    let last = galley.rows.last().map(|r| r.rect().translate(rect.min.to_vec2()));
                    ui.painter().galley(rect.min, galley, cursor_col);
                    // Blinking block cursor after the prompt: the one authored motion on this page.
                    let t = ui.input(|i| i.time);
                    let on = !app.cfg.appearance.motion || (t * 1.6).fract() < 0.6;
                    if let (true, Some(row)) = (on, last) {
                        let c = egui::Rect::from_min_size(egui::pos2(row.right() + 3.0, row.top() + 1.0), vec2(9.0, row.height() - 2.0));
                        ui.painter().rect_filled(c, CornerRadius::same(1), cursor_col.gamma_multiply(0.85));
                    }
                    if app.cfg.appearance.motion {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
                    }
                }
                Some(Err(e)) => {
                    ui.label(RichText::new(format!("{}  {e}", ic::WARNING)).color(pal.err()));
                }
                None => {
                    ui.label(RichText::new("Rendering your prompt…").color(pal.faint()));
                }
            }
            if running {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
            }
        });
    ui.add_space(16.0);

    let mut tab = app.prompt_tab;
    if kit::segmented(ui, &pal, &mut tab, &[(PromptTab::Modules, "Modules"), (PromptTab::Palette, "Palette"), (PromptTab::Toml, "starship.toml")]) {
        if tab == PromptTab::Toml {
            app.prompt_raw = app.prompt.text();
        }
        app.prompt_tab = tab;
    }
    ui.add_space(12.0);
    match app.prompt_tab {
        PromptTab::Modules => prompt_modules(app, ui),
        PromptTab::Palette => prompt_palette(app, ui),
        PromptTab::Toml => prompt_toml(app, ui),
    }
}

fn notice(ui: &mut Ui, pal: &Palette, icon: &str, text: &str, action: Option<(&str, Page)>, app: &mut App) {
    egui::Frame::new()
        .fill(mix(pal.base(), pal.get("blue"), 0.10))
        .corner_radius(CornerRadius::same(kit::radius(ui).nw.saturating_add(4)))
        .inner_margin(egui::Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).color(pal.get("blue")));
                ui.label(RichText::new(text).color(pal.text()));
                if let Some((label, page)) = action {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if kit::button(ui, pal, Kind::Ghost, None, label).clicked() {
                            app.page = page;
                        }
                    });
                }
            });
        });
}

fn prompt_modules(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let mut tokens = app.prompt.tokens();
    let mut changed_tokens = false;
    let mut toggles: Vec<(String, bool)> = vec![];

    ui.columns(2, |cols| {
        // Left: format order
        let ui = &mut cols[0];
        kit::panel(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                kit::label_caps(ui, &pal, "ORDER");
                ui.label(RichText::new("· the format line, top to bottom").small().color(pal.faint()));
            });
            ui.add_space(6.0);
            let n = tokens.len();
            let mut swap: Option<(usize, usize)> = None;
            let mut remove: Option<usize> = None;
            for i in 0..n {
                ui.horizontal(|ui| {
                    match &mut tokens[i] {
                        Token::Module(name) => {
                            let sel = app.sel_module.as_deref() == Some(name.as_str());
                            let enabled = app.prompt.enabled(name);
                            let mut on = enabled;
                            if kit::switch(ui, &pal, &mut on).changed() {
                                toggles.push((name.clone(), on));
                            }
                            let label = mono(format!("${name}")).color(if sel { pal.accent } else if enabled { pal.text() } else { pal.faint() });
                            let r = kit::select_cell(ui, &pal, 190.0, label, sel);
                            if r.clicked() {
                                app.sel_module = Some(name.clone());
                            }
                        }
                        Token::Text(t) => {
                            ui.add_space(42.0);
                            if kit::text_field(ui, t, "literal text", 150.0, true).changed() {
                                changed_tokens = true;
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if kit::icon_button(ui, &pal, ic::X, "Remove from format").clicked() {
                            remove = Some(i);
                        }
                        ui.add_enabled_ui(i + 1 < n, |ui| {
                            if kit::icon_button(ui, &pal, ic::CARET_DOWN, "Move later").clicked() {
                                swap = Some((i, i + 1));
                            }
                        });
                        ui.add_enabled_ui(i > 0, |ui| {
                            if kit::icon_button(ui, &pal, ic::CARET_UP, "Move earlier").clicked() {
                                swap = Some((i, i - 1));
                            }
                        });
                    });
                });
            }
            if let Some((a, b)) = swap {
                tokens.swap(a, b);
                changed_tokens = true;
            }
            if let Some(i) = remove {
                tokens.remove(i);
                changed_tokens = true;
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let present: Vec<String> = tokens.iter().filter_map(|t| if let Token::Module(m) = t { Some(m.clone()) } else { None }).collect();
                egui::ComboBox::from_id_salt("add-module")
                    .width(170.0)
                    .selected_text(if app.new_module.is_empty() { "Add module…".to_string() } else { app.new_module.clone() })
                    .show_ui(ui, |ui| {
                        for m in KNOWN_MODULES.iter().filter(|m| !present.iter().any(|p| p == *m)) {
                            ui.selectable_value(&mut app.new_module, m.to_string(), *m);
                        }
                    });
                ui.add_enabled_ui(!app.new_module.is_empty(), |ui| {
                    if kit::button(ui, &pal, Kind::Secondary, Some(ic::PLUS), "Add").clicked() {
                        // Insert before $line_break if there is one, so it lands on the first line.
                        let at = tokens.iter().position(|t| matches!(t, Token::Module(m) if m == "line_break")).unwrap_or(tokens.len());
                        tokens.insert(at, Token::Module(app.new_module.clone()));
                        app.sel_module = Some(std::mem::take(&mut app.new_module));
                        changed_tokens = true;
                    }
                });
                if kit::button(ui, &pal, Kind::Ghost, Some(ic::TEXT_AA), "Text").clicked() {
                    tokens.push(Token::Text(" ".into()));
                    changed_tokens = true;
                }
            });
        });

        // Right: options for the selected module
        let ui = &mut cols[1];
        kit::panel(ui, &pal, |ui| {
            let Some(module) = app.sel_module.clone() else {
                kit::label_caps(ui, &pal, "OPTIONS");
                ui.add_space(6.0);
                ui.label(RichText::new("Pick a module on the left to edit its format, style and symbols.").color(pal.sub()));
                return;
            };
            ui.horizontal(|ui| {
                ui.label(mono(format!("[{module}]")).color(pal.accent));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let url = format!("https://starship.rs/config/#{}", module.split('.').next().unwrap_or("").replace('_', "-"));
                    if kit::icon_button(ui, &pal, ic::ARROW_SQUARE_OUT, "Open Starship docs for this module").clicked() {
                        let _ = open::that(url);
                    }
                });
            });
            ui.add_space(6.0);
            let (opts, nested) = app.prompt.options(&module);
            if opts.is_empty() && nested.is_empty() {
                ui.label(RichText::new("Using Starship's defaults. Add an option below to override one.").color(pal.sub()));
            }
            let mut set: Vec<(String, Scalar)> = vec![];
            let mut del: Option<String> = None;
            egui::Grid::new(("opts", &module)).num_columns(3).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                for (k, v) in opts {
                    ui.label(mono(&k).color(pal.sub()));
                    match v {
                        Scalar::Str(mut s) => {
                            if kit::text_field(ui, &mut s, "", (ui.available_width() - 44.0).max(120.0), true).changed() {
                                set.push((k.clone(), Scalar::Str(s)));
                            }
                        }
                        Scalar::Bool(mut b) => {
                            if kit::switch(ui, &pal, &mut b).changed() {
                                set.push((k.clone(), Scalar::Bool(b)));
                            }
                        }
                        Scalar::Int(mut i) => {
                            if ui.add(egui::DragValue::new(&mut i)).changed() {
                                set.push((k.clone(), Scalar::Int(i)));
                            }
                        }
                        Scalar::Float(mut f) => {
                            if ui.add(egui::DragValue::new(&mut f).speed(0.1)).changed() {
                                set.push((k.clone(), Scalar::Float(f)));
                            }
                        }
                    }
                    if kit::icon_button(ui, &pal, ic::X, "Remove option (use default)").clicked() {
                        del = Some(k.clone());
                    }
                    ui.end_row();
                }
            });
            for (k, v) in set {
                app.prompt.set_option(&module, &k, &v);
            }
            if let Some(k) = del {
                app.prompt.remove_option(&module, &k);
            }
            for n in nested {
                if kit::button(ui, &pal, Kind::Ghost, Some(ic::CARET_RIGHT), &format!("[{n}]")).clicked() {
                    app.sel_module = Some(n);
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                kit::text_field(ui, &mut app.new_option, "option, e.g. style", 170.0, true);
                ui.add_enabled_ui(!app.new_option.trim().is_empty(), |ui| {
                    if kit::button(ui, &pal, Kind::Secondary, Some(ic::PLUS), "Add option").clicked() {
                        let k = std::mem::take(&mut app.new_option).trim().to_string();
                        let v = if k == "disabled" || k.starts_with("show_") || k.ends_with("_only") { Scalar::Bool(false) } else { Scalar::Str(String::new()) };
                        app.prompt.set_option(&module, &k, &v);
                    }
                });
            });
            if module.contains('.') {
                ui.add_space(4.0);
                let parent = module.rsplit_once('.').map(|(p, _)| p.to_string()).unwrap_or_default();
                if kit::button(ui, &pal, Kind::Ghost, Some(ic::CARET_UP), &format!("Back to [{parent}]")).clicked() {
                    app.sel_module = Some(parent);
                }
            }
        });
    });

    for (m, on) in toggles {
        app.prompt.set_enabled(&m, on);
    }
    if changed_tokens {
        app.prompt.set_tokens(&tokens);
    }
}

fn prompt_palette(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::panel(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            kit::label_caps(ui, &pal, "PALETTE");
            ui.label(mono(app.prompt.palette_name().unwrap_or_else(|| "none".into())).color(pal.accent));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::button(ui, &pal, Kind::Secondary, Some(ic::PALETTE), "Use Tern's theme colours").clicked() {
                    for k in theme::KEYS {
                        app.prompt.set_palette_color(k, &color_to_hex(pal.get(k)));
                    }
                    app.toast(ToastKind::Ok, "Copied the app theme into your prompt palette.");
                }
            });
        });
        ui.label(RichText::new("Starship styles can name these colours, e.g. style = \"bold mauve\".").small().color(pal.sub()));
        ui.add_space(10.0);
        let entries = app.prompt.palette();
        if entries.is_empty() {
            ui.label(RichText::new("No palette yet. Use Tern's theme colours to create one.").color(pal.sub()));
        }
        let mut set: Vec<(String, String)> = vec![];
        let per_row = ((ui.available_width() + 18.0) / 114.0).floor().max(1.0) as usize;
        for chunk in entries.chunks(per_row) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(18.0, 10.0);
                for (k, v) in chunk {
                    ui.vertical(|ui| {
                        ui.set_width(96.0);
                        let mut c = hex_to_color(v).unwrap_or(Color32::GRAY);
                        if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).changed() {
                            set.push((k.clone(), color_to_hex(c)));
                        }
                        ui.label(RichText::new(k).small().color(pal.text()));
                        ui.label(mono(v).size(11.0).color(pal.faint()));
                    });
                }
            });
            ui.add_space(6.0);
        }
        for (k, v) in set {
            app.prompt.set_palette_color(&k, &v);
        }
    });
}

fn prompt_toml(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::panel(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            kit::label_caps(ui, &pal, "STARSHIP.TOML");
            ui.label(mono(app.paths.starship.display().to_string()).size(11.5).color(pal.faint()));
        });
        ui.add_space(8.0);
        let r = ui.add(
            egui::TextEdit::multiline(&mut app.prompt_raw)
                .code_editor()
                .desired_rows(24)
                .desired_width(f32::INFINITY)
                .margin(vec2(10.0, 10.0)),
        );
        if r.changed() {
            match app.prompt_raw.parse::<toml_edit::DocumentMut>() {
                Ok(doc) => {
                    app.prompt.doc = doc;
                    app.prompt.parse_error = None;
                    app.prompt_raw_error = None;
                }
                Err(e) => app.prompt_raw_error = Some(e.to_string()),
            }
        }
        ui.add_space(6.0);
        match &app.prompt_raw_error {
            Some(e) => ui.label(RichText::new(format!("{}  Not applied: {}", ic::WARNING, e.lines().next().unwrap_or(""))).color(pal.err())),
            None => ui.label(RichText::new(format!("{}  Valid TOML, applied as you type.", ic::CHECK)).small().color(pal.sub())),
        };
    });
}

// ── Shell ────────────────────────────────────────────────────────────────────

pub fn shell(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::page_header(ui, &pal, "Shell", "PowerShell behaviour. Tern writes it to profile.ps1 every time you change something.", |_| {});

    // Profile connection
    let connected = app.profile_connected();
    kit::panel(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            kit::dot(ui, if connected { pal.ok() } else { pal.warn() }, "");
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(if connected { "Your profile loads Tern" } else { "Your profile doesn't load Tern yet" }).text_style(TextStyle::Name("title".into())).color(pal.text()));
                ui.label(mono(app.paths.user_profile.display().to_string()).size(11.5).color(pal.faint()));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if connected {
                    if kit::button(ui, &pal, Kind::Ghost, Some(ic::FILE_CODE), "Open profile.ps1").clicked() {
                        let _ = crate::launch::open_editor(&app.cfg, &app.paths.profile_out.display().to_string());
                    }
                } else if !app.confirm_profile && kit::button(ui, &pal, Kind::Primary, Some(ic::LINK), "Connect profile").clicked() {
                    app.confirm_profile = true;
                }
            });
        });
        if app.confirm_profile && !connected {
            ui.add_space(10.0);
            ui.label(RichText::new(format!(
                "Tern will copy your current profile to {} and replace it with a three-line hook that loads {}. Everything it did (projects, sessions, kill-port, act, predict, PSReadLine, Starship) now comes from Tern.",
                app.paths.backups.display(),
                app.paths.profile_out.display()
            )).color(pal.text()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if kit::button(ui, &pal, Kind::Primary, Some(ic::FLOPPY_DISK), "Back up and connect").clicked() {
                    connect_profile(app);
                }
                if kit::button(ui, &pal, Kind::Ghost, None, "Not now").clicked() {
                    app.confirm_profile = false;
                }
            });
        }
        if connected {
            ui.add_space(6.0);
            ui.label(RichText::new("Changes apply to new terminals. In an open one, run reload.").small().color(pal.sub()));
        }
    });
    ui.add_space(12.0);

    let sh = &mut app.cfg.shell;
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        kit::panel(ui, &pal, |ui| {
            kit::label_caps(ui, &pal, "COMMANDS");
            ui.add_space(4.0);
            kit::switch_row(ui, &pal, &mut sh.builtin_goto, "g · goto", "Jump to a project folder, with Tab completion");
            kit::switch_row(ui, &pal, &mut sh.builtin_sessions, "ss · Start-Session", "Open a session's tabs in Windows Terminal");
            kit::switch_row(ui, &pal, &mut sh.builtin_kill_port, "kill-port", "Stop whatever is holding a port");
            kit::switch_row(ui, &pal, &mut sh.builtin_act, "act", "Activate venv, .venv or env in this folder");
            kit::switch_row(ui, &pal, &mut sh.builtin_predict, "predict", "Switch between list and inline suggestions");
            kit::switch_row(ui, &pal, &mut sh.builtin_reload, "reload", "Re-run the profile in the current terminal");
        });
        ui.add_space(12.0);
        kit::panel(ui, &pal, |ui| {
            kit::label_caps(ui, &pal, "TERMINAL");
            ui.add_space(6.0);
            egui::Grid::new("term").num_columns(2).spacing(vec2(12.0, 8.0)).show(ui, |ui| {
                ui.label(RichText::new("Window").color(pal.text()));
                ui.horizontal(|ui| {
                    let mut w = match app.cfg.terminal.window.as_str() {
                        "0" => 0,
                        "new" => 1,
                        _ => 2,
                    };
                    if kit::segmented(ui, &pal, &mut w, &[(0, "Last used"), (1, "New"), (2, "Named")]) {
                        app.cfg.terminal.window = match w {
                            0 => "0".into(),
                            1 => "new".into(),
                            _ => "tern".into(),
                        };
                    }
                    if w == 2 {
                        kit::text_field(ui, &mut app.cfg.terminal.window, "tern", 90.0, true);
                    }
                });
                ui.end_row();
                ui.label(RichText::new("Shell").color(pal.text()));
                kit::text_field(ui, &mut app.cfg.terminal.shell, "pwsh", 140.0, true);
                ui.end_row();
                ui.label(RichText::new("Editor").color(pal.text()));
                kit::text_field(ui, &mut app.cfg.terminal.editor, "code", 140.0, true);
                ui.end_row();
            });
        });

        let ui = &mut cols[1];
        kit::panel(ui, &pal, |ui| {
            kit::label_caps(ui, &pal, "SUGGESTIONS · PSREADLINE");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Style").color(pal.text()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut v = sh.prediction_view == "list";
                    if kit::segmented(ui, &pal, &mut v, &[(false, "Inline"), (true, "List")]) {
                        sh.prediction_view = if v { "list".into() } else { "inline".into() };
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Source").color(pal.text()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut v = match sh.prediction_source.as_str() {
                        "HistoryAndPlugin" => 1,
                        "None" => 2,
                        _ => 0,
                    };
                    if kit::segmented(ui, &pal, &mut v, &[(0, "History"), (1, "+ Plugins"), (2, "Off")]) {
                        sh.prediction_source = ["History", "HistoryAndPlugin", "None"][v as usize].into();
                    }
                });
            });
            kit::switch_row(ui, &pal, &mut sh.history_no_duplicates, "Skip duplicate history", "");
            kit::switch_row(ui, &pal, &mut sh.tab_menu_complete, "Tab opens a completion menu", "");
            kit::switch_row(ui, &pal, &mut sh.arrow_history_search, "Up/Down search by prefix", "");
            kit::switch_row(ui, &pal, &mut sh.f2_toggles_prediction, "F2 switches suggestion style", "");
            ui.horizontal(|ui| {
                ui.label(RichText::new("History size").color(pal.text()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(egui::DragValue::new(&mut sh.max_history).range(100..=100_000).speed(50));
                });
            });
        });
        ui.add_space(12.0);
        kit::panel(ui, &pal, |ui| {
            kit::label_caps(ui, &pal, "STARSHIP");
            ui.add_space(4.0);
            kit::switch_row(ui, &pal, &mut sh.starship, "Load the Starship prompt", "Uses the prompt you edit on the Prompt page");
            ui.horizontal(|ui| {
                ui.label(RichText::new("STARSHIP_DISTRO").color(pal.text()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    kit::text_field(ui, &mut sh.starship_distro, "optional", 140.0, true);
                });
            });
        });
    });
    ui.add_space(12.0);

    // Custom commands
    kit::panel(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            kit::label_caps(ui, &pal, "YOUR COMMANDS");
            ui.label(RichText::new("· each becomes a PowerShell function").small().color(pal.faint()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::button(ui, &pal, Kind::Ghost, Some(ic::PLUS), "Command").clicked() {
                    app.cfg.commands.push(Command { name: "new-command".into(), ..Default::default() });
                }
            });
        });
        ui.add_space(6.0);
        let mut remove = None;
        for (i, c) in app.cfg.commands.iter_mut().enumerate() {
            if i > 0 {
                kit::divider(ui, &pal);
                ui.add_space(6.0);
            }
            ui.horizontal(|ui| {
                kit::text_field(ui, &mut c.name, "name", 160.0, true);
                kit::text_field(ui, &mut c.description, "What it does", ui.available_width() - 44.0, false);
                if kit::icon_button(ui, &pal, ic::TRASH, "Remove command").clicked() {
                    remove = Some(i);
                }
            });
            ui.add(egui::TextEdit::multiline(&mut c.body).code_editor().desired_rows(3).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
            ui.add_space(6.0);
        }
        if let Some(i) = remove {
            app.cfg.commands.remove(i);
        }
        if app.cfg.commands.is_empty() {
            ui.label(RichText::new("No custom commands. Add one to keep small helpers here instead of in your profile.").color(pal.sub()));
        }
    });
    ui.add_space(12.0);

    // Aliases + extra
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        kit::panel(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                kit::label_caps(ui, &pal, "ALIASES");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if kit::button(ui, &pal, Kind::Ghost, Some(ic::PLUS), "Alias").clicked() {
                        app.cfg.aliases.push(Alias::default());
                    }
                });
            });
            ui.add_space(6.0);
            let mut remove = None;
            for (i, a) in app.cfg.aliases.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    kit::text_field(ui, &mut a.name, "ll", 80.0, true);
                    ui.label(RichText::new("→").color(pal.faint()));
                    kit::text_field(ui, &mut a.target, "Get-ChildItem", ui.available_width() - 44.0, true);
                    if kit::icon_button(ui, &pal, ic::X, "Remove alias").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                app.cfg.aliases.remove(i);
            }
            if app.cfg.aliases.is_empty() {
                ui.label(RichText::new("Short names for commands you type often.").color(pal.sub()));
            }
        });
        let ui = &mut cols[1];
        kit::panel(ui, &pal, |ui| {
            kit::label_caps(ui, &pal, "EXTRA POWERSHELL");
            ui.label(RichText::new("Appended as-is, before Starship starts.").small().color(pal.faint()));
            ui.add_space(6.0);
            ui.add(egui::TextEdit::multiline(&mut app.cfg.shell.extra).code_editor().desired_rows(5).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
        });
    });
    ui.add_space(12.0);

    kit::panel(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            kit::label_caps(ui, &pal, "GENERATED PROFILE");
            ui.label(mono(app.paths.profile_out.display().to_string()).size(11.5).color(pal.faint()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if app.show_generated { "Hide" } else { "Show" };
                if kit::button(ui, &pal, Kind::Ghost, Some(ic::EYE), label).clicked() {
                    app.show_generated = !app.show_generated;
                }
            });
        });
        if app.show_generated {
            ui.add_space(8.0);
            let mut text = generate::profile(&app.cfg, &app.paths);
            ui.add(egui::TextEdit::multiline(&mut text).code_editor().interactive(false).desired_width(f32::INFINITY).margin(vec2(10.0, 10.0)));
        }
    });
}

fn connect_profile(app: &mut App) {
    let res = (|| -> anyhow::Result<String> {
        app.save_now();
        std::fs::create_dir_all(&app.paths.backups)?;
        let mut note = String::from("none (there was no profile)");
        if app.paths.user_profile.exists() {
            let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
            let dest = app.paths.backups.join(format!("Microsoft.PowerShell_profile.{ts}.ps1"));
            std::fs::copy(&app.paths.user_profile, &dest)?;
            note = dest.display().to_string();
        }
        crate::config::write_atomic(&app.paths.user_profile, &generate::hook_block(&app.paths))?;
        Ok(note)
    })();
    match res {
        Ok(backup) => app.toast(ToastKind::Ok, format!("Connected. Old profile saved to {backup}. Open a new terminal or run reload.")),
        Err(e) => app.toast(ToastKind::Err, format!("Couldn't connect the profile: {e:#}. Nothing was replaced.")),
    }
    app.confirm_profile = false;
}

// ── Appearance ───────────────────────────────────────────────────────────────

pub fn appearance(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::page_header(ui, &pal, "Appearance", "Make Tern yours. Changes apply instantly.", |ui| {
        if kit::button(ui, &pal, Kind::Ghost, Some(ic::ARROW_CLOCKWISE), "Reset all").clicked() {
            app.cfg.appearance = Default::default();
        }
    });
    let a = &mut app.cfg.appearance;

    kit::panel(ui, &pal, |ui| {
        kit::label_caps(ui, &pal, "THEME");
        ui.add_space(8.0);
        // Flavour cards: each shows its own base, surface and accent.
        ui.horizontal(|ui| {
            for f in Flavour::ALL {
                let d = Palette::defaults(f);
                let (rect, resp) = ui.allocate_exact_size(vec2(150.0, 84.0), Sense::click());
                let sel = a.flavour == f;
                let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                let rad = CornerRadius::same(kit::radius(ui).nw.saturating_add(4));
                ui.painter().rect_filled(rect, rad, d["base"]);
                let inner = rect.shrink(12.0);
                ui.painter().rect_filled(egui::Rect::from_min_size(inner.min, vec2(inner.width() * 0.62, 8.0)), CornerRadius::same(4), d["surface1"]);
                ui.painter().rect_filled(egui::Rect::from_min_size(inner.min + vec2(0.0, 14.0), vec2(inner.width() * 0.4, 8.0)), CornerRadius::same(4), d["surface0"]);
                for (j, k) in ["mauve", "blue", "teal", "peach"].iter().enumerate() {
                    ui.painter().circle_filled(inner.left_bottom() + vec2(6.0 + j as f32 * 16.0, -6.0), 5.0, d[k]);
                }
                ui.painter().text(inner.right_bottom(), egui::Align2::RIGHT_BOTTOM, f.label(), egui::FontId::proportional(13.0), d["text"]);
                let stroke = if sel { egui::Stroke::new(2.0, pal.accent) } else { egui::Stroke::new(1.0, mix(pal.surface0(), pal.surface1(), t)) };
                ui.painter().rect_stroke(rect, rad, stroke, egui::StrokeKind::Outside);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    a.flavour = f;
                }
                ui.add_space(4.0);
            }
        });
        ui.add_space(14.0);
        kit::label_caps(ui, &pal, "ACCENT");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for k in theme::ACCENTS {
                if swatch(ui, &pal, pal.get(k), a.accent == k && !a.overrides.contains_key("accent"), k).clicked() {
                    a.accent = k.to_string();
                    a.overrides.remove("accent");
                }
            }
            ui.add_space(10.0);
            let mut c = pal.accent;
            if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).on_hover_text("Any colour").changed() {
                a.overrides.insert("accent".into(), color_to_hex(c));
            }
        });
    });
    ui.add_space(12.0);

    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        kit::panel(ui, &pal, |ui| {
            kit::label_caps(ui, &pal, "LAYOUT");
            ui.add_space(6.0);
            egui::Grid::new("layout").num_columns(2).spacing(vec2(16.0, 10.0)).show(ui, |ui| {
                ui.label(RichText::new("Density").color(pal.text()));
                kit::segmented(ui, &pal, &mut a.density, &[(Density::Compact, "Compact"), (Density::Comfortable, "Comfortable"), (Density::Spacious, "Spacious")]);
                ui.end_row();
                ui.label(RichText::new("Zoom").color(pal.text()));
                ui.add(egui::Slider::new(&mut a.scale, 0.8..=1.6).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                ui.end_row();
                ui.label(RichText::new("Corner radius").color(pal.text()));
                ui.add(egui::Slider::new(&mut a.radius, 0..=14).suffix(" px"));
                ui.end_row();
                ui.label(RichText::new("Animations").color(pal.text()));
                kit::switch(ui, &pal, &mut a.motion);
                ui.end_row();
                ui.label(RichText::new("Mica backdrop").color(pal.text()))
                    .on_hover_text("Windows 11: let the desktop tint show through the sidebar and title bar");
                kit::switch(ui, &pal, &mut a.translucent);
                ui.end_row();
                ui.label(RichText::new("Sidebar").color(pal.text())).on_hover_text("Ctrl B");
                kit::switch(ui, &pal, &mut a.sidebar_open);
                ui.end_row();
                ui.label(RichText::new("Open on").color(pal.text()));
                egui::ComboBox::from_id_salt("start").selected_text(Page::from_key(&a.start_page).label()).show_ui(ui, |ui| {
                    for p in Page::ALL {
                        ui.selectable_value(&mut a.start_page, p.key().to_string(), p.label());
                    }
                });
                ui.end_row();
            });
        });
        let ui = &mut cols[1];
        kit::panel(ui, &pal, |ui| {
            kit::label_caps(ui, &pal, "FONTS");
            ui.add_space(6.0);
            let fonts: Vec<String> = app.font_index.keys().cloned().collect();
            egui::Grid::new("fonts").num_columns(2).spacing(vec2(16.0, 10.0)).show(ui, |ui| {
                for (label, val) in [("Interface", &mut a.ui_font), ("Code", &mut a.mono_font), ("Prompt (Nerd Font)", &mut a.prompt_font)] {
                    ui.label(RichText::new(label).color(pal.text()));
                    font_picker(ui, label, val, &fonts);
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Fonts installed for all users and for you are listed.").small().color(pal.faint()));
        });
    });
    ui.add_space(12.0);

    kit::panel(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            kit::label_caps(ui, &pal, "COLOURS");
            ui.label(RichText::new("· override any colour of the current flavour").small().color(pal.faint()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(a.overrides.keys().any(|k| k != "accent"), |ui| {
                    if kit::button(ui, &pal, Kind::Ghost, None, "Clear overrides").clicked() {
                        a.overrides.retain(|k, _| k == "accent");
                    }
                });
            });
        });
        ui.add_space(8.0);
        let per_row = ((ui.available_width() + 14.0) / 96.0).floor().max(1.0) as usize;
        for chunk in theme::KEYS.chunks(per_row) {
          ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(14.0, 10.0);
            for &k in chunk {
                ui.vertical(|ui| {
                    ui.set_width(82.0);
                    let mut c = pal.get(k);
                    ui.horizontal(|ui| {
                        if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).changed() {
                            a.overrides.insert(k.to_string(), color_to_hex(c));
                        }
                        if a.overrides.contains_key(k) && kit::icon_button(ui, &pal, ic::ARROW_CLOCKWISE, "Reset to flavour default").clicked() {
                            a.overrides.remove(k);
                        }
                    });
                    let col = if a.overrides.contains_key(k) { pal.accent } else { pal.sub() };
                    ui.label(RichText::new(k).small().color(col));
                });
            }
          });
          ui.add_space(6.0);
        }
    });
}

fn font_picker(ui: &mut Ui, id: &str, val: &mut String, fonts: &[String]) {
    egui::ComboBox::from_id_salt(("font", id)).width(220.0).selected_text(val.as_str()).height(360.0).show_ui(ui, |ui| {
        for f in fonts {
            ui.selectable_value(val, f.clone(), f);
        }
    });
}
