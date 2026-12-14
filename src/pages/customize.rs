//! The Customize pages: Prompt, Shell and Appearance.
//! Prompt keeps its live preview fixed above the editor. Shell and Appearance are one
//! column of named groups, each a list of rows with the control on the right.
use super::prompt_parts::prompt_modules;
use super::{mono, swatch};
use crate::app::{App, Page, PromptTab, ShellTab, ToastKind, layout_ansi};
use crate::config::{Alias, Command, Density};
use crate::generate;
use crate::kit::{self, Kind};
use crate::setup::Tool;
use crate::update::{CURRENT, Phase};
use crate::theme::{self, Flavour, Palette, color_to_hex, hex_to_color, mix};
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, RichText, Sense, TextStyle, Ui, vec2};
use egui_phosphor::regular as ic;

// ── Prompt ───────────────────────────────────────────────────────────────────

/// Fills the height it is given: header, preview and toolbar stay put, the editor scrolls.
pub fn prompt(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::page_header(ui, &pal, "Prompt", "Drag parts to reorder them. Click one to change it.", |ui| {
        let mut tab = app.prompt_tab;
        if kit::segmented(ui, &pal, &mut tab, &[(PromptTab::Modules, "Parts"), (PromptTab::Palette, "Colours"), (PromptTab::Toml, "File")]) {
            if tab == PromptTab::Toml {
                app.prompt_raw = app.prompt.text();
                app.prompt_raw_error = None;
            }
            app.prompt_tab = tab;
        }
    });

    if !app.profile_connected() {
        notice(ui, &pal, ic::LINK, "Your terminals use this prompt after you connect your profile.", Some(("Go to Shell", Page::Shell)), app);
        ui.add_space(8.0);
    }
    if let Some(e) = &app.prompt.parse_error {
        notice(ui, &pal, ic::WARNING, &format!("Your starship.toml didn't parse, so the editor started empty: {e}"), None, app);
        ui.add_space(8.0);
    }

    if app.prompt.parse_error.is_none() && app.prompt.is_one_block() {
        kit::panel(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("This prompt is Starship's all-in-one default, so there are no parts to change yet.").color(pal.text()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if kit::button(ui, &pal, Kind::Secondary, None, "Split into parts").clicked() {
                        app.prompt.split_block();
                        app.mark_prompt_dirty();
                    }
                });
            });
        });
        ui.add_space(8.0);
    }
    preview(app, ui);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Preview in").color(pal.sub()));
        let keys: Vec<(String, String)> = app.cfg.projects.iter().map(|p| (p.key.clone(), p.title.clone())).collect();
        egui::ComboBox::from_id_salt("preview-in")
            .width(170.0)
            .selected_text(app.cfg.project(&app.preview_project).map(|p| p.title.as_str()).unwrap_or("Home"))
            .show_ui(ui, |ui| {
                for (k, t) in keys {
                    ui.selectable_value(&mut app.preview_project, k, t);
                }
            });
        ui.label(RichText::new("after a command that").color(pal.sub()));
        kit::segmented(ui, &pal, &mut app.preview_ok, &[(true, "Worked"), (false, "Failed")]);
        if app.prompt_tab == PromptTab::Modules {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::button(ui, &pal, if app.module_picker { Kind::Secondary } else { Kind::Primary }, Some(ic::PLUS), "Add a part").clicked() {
                    app.module_picker = !app.module_picker;
                    app.new_module.clear();
                }
            });
        }
    });
    ui.add_space(4.0);

    match app.prompt_tab {
        PromptTab::Modules => prompt_modules(app, ui),
        PromptTab::Palette => {
            egui::ScrollArea::vertical().id_salt("prompt-colours").auto_shrink([false, false]).show(ui, |ui| prompt_palette(app, ui));
        }
        PromptTab::Toml => prompt_toml(app, ui),
    }
}

/// The real `starship` output on a terminal-coloured surface.
fn preview(app: &mut App, ui: &mut Ui) {
    let term = app.term_palette();
    let state = app.preview.state.lock().unwrap();
    let (result, running) = (state.result.clone(), state.running);
    drop(state);
    egui::Frame::new()
        .fill(term.crust())
        .corner_radius(CornerRadius::same(kit::radius(ui).nw.saturating_add(7)))
        .inner_margin(egui::Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Room for a wrapped first line, so editing doesn't make the page jump.
            ui.set_min_height(54.0);
            match result {
                Some(Ok(spans)) => {
                    let mut job = layout_ansi(&spans, &term, 15.0);
                    job.wrap.max_width = ui.available_width();
                    let cursor_col = term.text();
                    let galley = ui.painter().layout_job(job);
                    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                    let last = galley.rows.last().map(|r| r.rect().translate(rect.min.to_vec2()));
                    ui.painter().galley(rect.min, galley, cursor_col);
                    // Blinking block cursor after the prompt: the one ambient motion in the app.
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
                _ if !app.setup.status.has(Tool::Starship) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Install Starship to see your prompt here and in your terminals.").color(term.text()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if kit::button(ui, &app.pal.clone(), Kind::Secondary, None, "Set up").clicked() {
                                app.open_setup();
                            }
                        });
                    });
                }
                Some(Err(e)) => {
                    ui.label(RichText::new(format!("{}  {e}", ic::WARNING)).color(term.err()));
                }
                None => {
                    ui.label(RichText::new("Rendering your prompt…").color(term.faint()));
                }
            }
            if running {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
            }
        });
}

fn notice(ui: &mut Ui, pal: &Palette, icon: &str, text: &str, action: Option<(&str, Page)>, app: &mut App) {
    egui::Frame::new()
        .fill(mix(pal.base(), pal.get("blue"), 0.10))
        .corner_radius(CornerRadius::same(kit::radius(ui).nw.saturating_add(4)))
        .inner_margin(egui::Margin::symmetric(14, 6))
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

fn prompt_palette(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    kit::panel(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new("The colours you pick from").text_style(TextStyle::Name("title".into())).color(pal.text()));
                ui.label(RichText::new("Change one here and every part that uses it follows.").small().color(pal.sub()));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::button(ui, &pal, Kind::Secondary, None, "Match Tern's theme").clicked() {
                    for k in theme::KEYS {
                        app.prompt.set_palette_color(k, &color_to_hex(pal.get(k)));
                    }
                    app.toast(ToastKind::Ok, "Your prompt now uses Tern's theme colours.");
                }
            });
        });
        ui.add_space(12.0);
        let entries = app.prompt.palette();
        if entries.is_empty() {
            ui.label(RichText::new("No colours of its own yet, so your prompt uses your terminal's. Match Tern's theme to start a set.").color(pal.sub()));
        }
        let mut set: Vec<(String, String)> = vec![];
        colour_grid(ui, entries.iter().map(|(k, v)| (k.as_str(), hex_to_color(v).unwrap_or(Color32::GRAY))), |ui, k, c| {
            if egui::color_picker::color_edit_button_srgba(ui, c, egui::color_picker::Alpha::Opaque).changed() {
                set.push((k.to_string(), color_to_hex(*c)));
            }
            ui.label(RichText::new(k).small().color(pal.sub()));
        });
        for (k, v) in set {
            app.prompt.set_palette_color(&k, &v);
        }
    });
}

/// Colour cells in as many equal columns as fit.
fn colour_grid<'a>(ui: &mut Ui, colours: impl Iterator<Item = (&'a str, Color32)>, mut cell: impl FnMut(&mut Ui, &str, &mut Color32)) {
    let all: Vec<_> = colours.collect();
    let per_row = (ui.available_width() / 96.0).floor().max(1.0) as usize;
    for chunk in all.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(14.0, 4.0);
            for (k, c) in chunk {
                ui.vertical(|ui| {
                    ui.set_width(82.0);
                    let mut c = *c;
                    cell(ui, k, &mut c);
                });
            }
        });
        ui.add_space(6.0);
    }
}

fn prompt_toml(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    ui.horizontal(|ui| {
        match &app.prompt_raw_error {
            Some(e) => ui.label(RichText::new(format!("{}  Not applied: {}", ic::WARNING, e.lines().next().unwrap_or(""))).color(pal.err())),
            None => ui.label(RichText::new("Valid, and applied as you type.").color(pal.sub())),
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(egui::Label::new(mono(app.paths.starship.display().to_string()).size(11.5).color(pal.faint())).truncate());
        });
    });
    egui::ScrollArea::vertical().id_salt("prompt-file").auto_shrink([false, false]).show(ui, |ui| {
        let r = ui.add(
            egui::TextEdit::multiline(&mut app.prompt_raw)
                .code_editor()
                .desired_rows(16)
                .desired_width(f32::INFINITY)
                .margin(vec2(14.0, 12.0)),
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
    });
}

// ── Shell ────────────────────────────────────────────────────────────────────

pub fn shell(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let connected = app.profile_connected();
    let sub = if connected {
        "Your profile loads Tern. Changes reach new terminals; in an open one, run reload."
    } else {
        "How PowerShell behaves. Connect your profile to use any of this."
    };
    kit::page_header(ui, &pal, "Shell", sub, |_| {});
    if !connected {
        connect_panel(app, ui, &pal);
        ui.add_space(14.0);
    }

    let tabs = [(ShellTab::Commands, "Commands"), (ShellTab::Suggestions, "Suggestions"), (ShellTab::Terminal, "Terminal"), (ShellTab::Advanced, "Advanced")];
    kit::segmented(ui, &pal, &mut app.shell_tab, &tabs);
    ui.add_space(14.0);
    match app.shell_tab {
        ShellTab::Commands => shell_commands(app, ui, &pal),
        ShellTab::Suggestions => shell_suggestions(app, ui, &pal),
        ShellTab::Terminal => shell_terminal(app, ui, &pal),
        ShellTab::Advanced => shell_advanced(app, ui, &pal),
    }
}

fn connect_panel(app: &mut App, ui: &mut Ui, pal: &Palette) {
    kit::panel(ui, pal, |ui| {
        ui.horizontal(|ui| {
            kit::dot(ui, pal.warn(), "");
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new("Your profile doesn't load Tern yet").text_style(TextStyle::Name("title".into())).color(pal.text()));
                ui.label(mono(app.paths.user_profile.display().to_string()).size(11.5).color(pal.faint()));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !app.setup.status.has(Tool::PowerShell) {
                    if kit::button(ui, pal, Kind::Primary, None, "Install PowerShell 7").clicked() {
                        app.open_setup();
                    }
                } else if !app.confirm_profile && kit::button(ui, pal, Kind::Primary, None, "Connect profile").clicked() {
                    app.confirm_profile = true;
                }
            });
        });
        if app.confirm_profile {
            connect_confirm(app, ui, pal);
        }
    });
}

pub(super) fn connect_confirm(app: &mut App, ui: &mut Ui, pal: &Palette) {
            ui.add_space(8.0);
            ui.label(RichText::new(format!(
                "Tern will copy your current profile to {} and replace it with a three-line hook that loads {}. Everything it did (projects, sessions, kill-port, act, predict, PSReadLine, Starship) now comes from Tern.",
                app.paths.backups.display(),
                app.paths.profile_out.display()
            )).color(pal.text()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if kit::button(ui, pal, Kind::Primary, None, "Back up and connect").clicked() {
                    connect_profile(app);
                }
                if kit::button(ui, pal, Kind::Ghost, None, "Not now").clicked() {
                    app.confirm_profile = false;
                }
            });
}

fn shell_commands(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let sh = &mut app.cfg.shell;
    kit::group(ui, pal, "Built in", "Type these in any terminal.", |_| {}, |ui| {
        kit::switch_row(ui, pal, &mut sh.builtin_goto, "g", "Jump to a project folder, with Tab completion");
        kit::switch_row(ui, pal, &mut sh.builtin_sessions, "ss", "Open a session's tabs in Windows Terminal");
        kit::switch_row(ui, pal, &mut sh.builtin_env, "swenv", "Switch a session or this folder's project to another env");
        kit::switch_row(ui, pal, &mut sh.builtin_kill_port, "kill-port", "Stop whatever is holding a port");
        kit::switch_row(ui, pal, &mut sh.builtin_act, "act", "Activate venv, .venv or env in this folder");
        kit::switch_row(ui, pal, &mut sh.builtin_predict, "predict", "Switch between list and inline suggestions");
        kit::switch_row(ui, pal, &mut sh.builtin_reload, "reload", "Load your latest changes into this terminal");
    });

    let mut add = false;
    let mut remove = None;
    kit::group(
        ui,
        pal,
        "Your commands",
        "Small PowerShell functions of your own.",
        |ui| add = kit::button(ui, pal, Kind::Secondary, None, "New command").clicked(),
        |ui| {
            for (i, c) in app.cfg.commands.iter_mut().enumerate() {
                let open = app.open_command == Some(i);
                let name = if c.name.is_empty() { "untitled" } else { c.name.as_str() };
                let clicked = kit::row(ui, pal, name, &c.description, |ui| {
                    kit::button(ui, pal, if open { Kind::Secondary } else { Kind::Ghost }, None, if open { "Done" } else { "Edit" }).clicked()
                });
                if clicked {
                    app.open_command = if open { None } else { Some(i) };
                }
                if open {
                    ui.horizontal(|ui| {
                        kit::text_field(ui, &mut c.name, "name", 160.0, true);
                        let w = ui.available_width();
                        kit::text_field(ui, &mut c.description, "What it does", w, false);
                    });
                    ui.add_space(8.0);
                    ui.add(egui::TextEdit::multiline(&mut c.body).hint_text("PowerShell").code_editor().desired_rows(5).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                    ui.add_space(8.0);
                    let asking = format!("command:{i}");
                    if app.confirm_delete.as_deref() == Some(asking.as_str()) {
                        ui.horizontal(|ui| {
                            if kit::button(ui, pal, Kind::Ghost, None, "Keep it").clicked() {
                                app.confirm_delete = None;
                            }
                            if kit::button(ui, pal, Kind::Danger, None, "Confirm delete").clicked() {
                                app.confirm_delete = None;
                                remove = Some(i);
                            }
                        });
                    } else if kit::button(ui, pal, Kind::Ghost, None, "Delete command").clicked() {
                        app.confirm_delete = Some(asking);
                    }
                    ui.add_space(12.0);
                }
            }
            if app.cfg.commands.is_empty() {
                kit::row(ui, pal, "None yet", "Keep small helpers here instead of in your profile", |_| {});
            }
        },
    );
    if add {
        app.cfg.commands.push(Command { name: "new-command".into(), ..Default::default() });
        app.open_command = Some(app.cfg.commands.len() - 1);
    }
    if let Some(i) = remove {
        app.cfg.commands.remove(i);
        app.open_command = None;
    }

    let mut add = false;
    let mut remove = None;
    kit::group(
        ui,
        pal,
        "Aliases",
        "Short names for commands you type often.",
        |ui| add = kit::button(ui, pal, Kind::Secondary, None, "New alias").clicked(),
        |ui| {
            for (i, a) in app.cfg.aliases.iter_mut().enumerate() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    kit::text_field(ui, &mut a.name, "ll", 110.0, true);
                    ui.label(RichText::new("runs").color(pal.sub()));
                    let w = ui.available_width() - 48.0;
                    kit::text_field(ui, &mut a.target, "Get-ChildItem", w, true);
                    if kit::icon_button(ui, pal, ic::X, "Remove alias").clicked() {
                        remove = Some(i);
                    }
                });
                ui.add_space(6.0);
            }
            if app.cfg.aliases.is_empty() {
                kit::row(ui, pal, "None yet", "For example, ll for Get-ChildItem", |_| {});
            }
        },
    );
    if add {
        app.cfg.aliases.push(Alias::default());
    }
    if let Some(i) = remove {
        app.cfg.aliases.remove(i);
    }
}

fn shell_suggestions(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let sh = &mut app.cfg.shell;
    kit::group(ui, pal, "While you type", "PowerShell suggests commands as you go.", |_| {}, |ui| {
        kit::row(ui, pal, "Suggest from", "", |ui| {
            let mut v = match sh.prediction_source.as_str() {
                "HistoryAndPlugin" => 1,
                "None" => 2,
                _ => 0,
            };
            if kit::segmented(ui, pal, &mut v, &[(0, "History"), (1, "History and plugins"), (2, "Off")]) {
                sh.prediction_source = ["History", "HistoryAndPlugin", "None"][v as usize].into();
            }
        });
        kit::row(ui, pal, "Show as", "", |ui| {
            let mut v = sh.prediction_view == "list";
            if kit::segmented(ui, pal, &mut v, &[(false, "Grey text inline"), (true, "List below")]) {
                sh.prediction_view = if v { "list".into() } else { "inline".into() };
            }
        });
        kit::switch_row(ui, pal, &mut sh.f2_toggles_prediction, "F2 switches between the two", "");
    });
    kit::group(ui, pal, "Keys and history", "", |_| {}, |ui| {
        kit::switch_row(ui, pal, &mut sh.tab_menu_complete, "Tab opens a menu", "Instead of cycling through matches one by one");
        kit::switch_row(ui, pal, &mut sh.arrow_history_search, "Up and Down search history", "Only commands that start with what you've typed");
        kit::switch_row(ui, pal, &mut sh.history_no_duplicates, "Skip repeated commands", "");
        kit::row(ui, pal, "Commands to remember", "", |ui| {
            ui.add(egui::DragValue::new(&mut sh.max_history).range(100..=100_000).speed(50));
        });
    });
}

fn shell_terminal(app: &mut App, ui: &mut Ui, pal: &Palette) {
    let t = &mut app.cfg.terminal;
    kit::group(ui, pal, "Opening terminals", "Used when you launch a session or open a project.", |_| {}, |ui| {
        kit::row(ui, pal, "New tabs go in", "", |ui| {
            let mut w = match t.window.as_str() {
                "0" => 0,
                "new" => 1,
                _ => 2,
            };
            if kit::segmented(ui, pal, &mut w, &[(0, "Last window"), (1, "New window"), (2, "Named window")]) {
                t.window = match w {
                    0 => "0".into(),
                    1 => "new".into(),
                    _ => "tern".into(),
                };
            }
        });
        if !matches!(t.window.as_str(), "0" | "new") {
            kit::row(ui, pal, "Window name", "Tabs always gather in the window with this name", |ui| {
                kit::text_field(ui, &mut t.window, "tern", 160.0, true);
            });
        }
        kit::row(ui, pal, "Shell", "The command each tab starts", |ui| {
            kit::text_field(ui, &mut t.shell, "pwsh", 160.0, true);
        });
        kit::row(ui, pal, "Editor", "The command that opens a project", |ui| {
            kit::text_field(ui, &mut t.editor, "code", 160.0, true);
        });
    });
    let sh = &mut app.cfg.shell;
    kit::group(ui, pal, "Prompt", "", |_| {}, |ui| {
        kit::switch_row(ui, pal, &mut sh.starship, "Use the prompt from the Prompt page", "Off leaves PowerShell's own prompt");
        kit::row(ui, pal, "Distro text", "For prompts that show $env:STARSHIP_DISTRO", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut sh.starship_distro)
                    .hint_text("optional")
                    .desired_width(160.0)
                    .margin(vec2(10.0, 6.0))
                    .align(egui::Align2::LEFT_CENTER)
                    .font(egui::FontId::new(14.0, egui::FontFamily::Name("nerd".into()))),
            );
        });
    });
}

fn shell_advanced(app: &mut App, ui: &mut Ui, pal: &Palette) {
    kit::group(ui, pal, "This PC", "", |_| {}, |ui| {
        kit::row(ui, pal, "Setup", "Install and connect what Tern uses", |ui| {
            if kit::button(ui, pal, Kind::Secondary, None, "Open").clicked() {
                app.open_setup();
            }
        });
        kit::row(ui, pal, "Settings and envs in one file", "Pick what goes in. Env values are encrypted with a password", |ui| {
            if kit::button(ui, pal, Kind::Secondary, None, "Export").clicked() {
                app.start_export();
            }
            if kit::button(ui, pal, Kind::Secondary, None, "Import").clicked() {
                app.start_import();
            }
        });
    });
    kit::group(ui, pal, "Updates", "", |_| {}, |ui| {
        let up = app.update.updater.state();
        let about = match (&up.phase, &up.release, &up.error) {
            (Phase::Checking, ..) => "Checking".to_string(),
            (_, Some(r), _) => format!("{} is out", r.version),
            (_, _, Some(e)) => e.clone(),
            _ if up.checked => "This is the latest version".into(),
            _ => String::new(),
        };
        kit::row(ui, pal, &format!("Tern {CURRENT}"), &about, |ui| {
            if up.release.is_some() {
                if kit::button(ui, pal, Kind::Secondary, None, "See what's new").clicked() {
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
    kit::group(ui, pal, "Extra PowerShell", "Runs as written, just before the prompt starts.", |_| {}, |ui| {
        ui.add_space(10.0);
        ui.add(egui::TextEdit::multiline(&mut app.cfg.shell.extra).code_editor().desired_rows(8).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
        ui.add_space(10.0);
    });
    kit::group(ui, pal, "The generated profile", "Tern rewrites this file on every change, so edit the settings instead.", |_| {}, |ui| {
        kit::row(ui, pal, "profile.ps1", &app.paths.profile_out.display().to_string(), |ui| {
            if kit::button(ui, pal, Kind::Ghost, None, "Open in editor").clicked() {
                let _ = crate::launch::open_editor(&app.cfg, &app.paths.profile_out.display().to_string());
            }
            if kit::button(ui, pal, Kind::Ghost, None, if app.show_generated { "Hide" } else { "Show" }).clicked() {
                app.show_generated = !app.show_generated;
            }
        });
        if app.show_generated {
            let mut text = generate::profile(&app.cfg, &app.paths);
            ui.add(egui::TextEdit::multiline(&mut text).code_editor().interactive(false).desired_width(f32::INFINITY).margin(vec2(10.0, 10.0)));
            ui.add_space(12.0);
        }
    });
}

pub(super) fn connect_profile(app: &mut App) {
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
    app.check_setup();
}

// ── Appearance ───────────────────────────────────────────────────────────────

pub fn appearance(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    const RESET: &str = "appearance";
    kit::page_header(ui, &pal, "Appearance", "How Tern itself looks. Changes apply as you make them.", |ui| {
        if app.confirm_delete.as_deref() == Some(RESET) {
            // Cancel takes the place Reset was in, so a double click can't reset by accident.
            if kit::button(ui, &pal, Kind::Ghost, None, "Cancel").clicked() {
                app.confirm_delete = None;
            }
            if kit::button(ui, &pal, Kind::Danger, None, "Reset everything").clicked() {
                app.cfg.appearance = Default::default();
                app.confirm_delete = None;
            }
        } else if kit::button(ui, &pal, Kind::Ghost, None, "Reset").clicked() {
            app.confirm_delete = Some(RESET.into());
        }
    });
    let a = &mut app.cfg.appearance;

    kit::group(ui, &pal, "Theme", "", |_| {}, |ui| {
        ui.add_space(14.0);
        flavour_cards(ui, &pal, &mut a.flavour);
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Accent").color(pal.text()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let mut c = pal.accent;
                ui.scope(|ui| {
                    ui.spacing_mut().interact_size = vec2(34.0, 24.0);
                    let r = egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque);
                    if a.overrides.contains_key("accent") {
                        ui.painter().rect_stroke(r.rect.expand(2.0), CornerRadius::same(7), egui::Stroke::new(2.0, pal.text()), egui::StrokeKind::Outside);
                    }
                    if r.on_hover_text("Any colour").changed() {
                        a.overrides.insert("accent".into(), color_to_hex(c));
                    }
                });
                ui.add_space(6.0);
                for k in theme::ACCENTS.iter().rev() {
                    if swatch(ui, &pal, pal.get(k), a.accent == *k && !a.overrides.contains_key("accent"), k).clicked() {
                        a.accent = k.to_string();
                        a.overrides.remove("accent");
                    }
                }
            });
        });
        ui.add_space(10.0);
    });

    kit::group(ui, &pal, "Window", "", |_| {}, |ui| {
        kit::row(ui, &pal, "Spacing", "", |ui| {
            kit::segmented(ui, &pal, &mut a.density, &[(Density::Compact, "Compact"), (Density::Comfortable, "Comfortable"), (Density::Spacious, "Spacious")]);
        });
        kit::row(ui, &pal, "Size", "", |ui| {
            kit::slider(ui, egui::Slider::new(&mut a.scale, 0.8..=1.6).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
        });
        kit::row(ui, &pal, "Corner roundness", "", |ui| {
            kit::slider(ui, egui::Slider::new(&mut a.radius, 0..=14).suffix(" px"));
        });
        kit::row(ui, &pal, "Open on", "The page you see when Tern starts", |ui| {
            egui::ComboBox::from_id_salt("start").width(160.0).selected_text(Page::from_key(&a.start_page).label()).show_ui(ui, |ui| {
                for p in Page::ORDER {
                    ui.selectable_value(&mut a.start_page, p.key().to_string(), p.label());
                }
            });
        });
        kit::switch_row(ui, &pal, &mut a.sidebar_open, "Names in the sidebar", "Off shows icons only. Ctrl B switches");
        kit::switch_row(ui, &pal, &mut a.motion, "Animations", "");
        kit::switch_row(ui, &pal, &mut a.translucent, "Let the desktop tint through", "Windows 11's Mica effect");
    });

    let fonts: Vec<String> = app.font_index.keys().cloned().collect();
    kit::group(ui, &pal, "Fonts", "", |_| {}, |ui| {
        for (label, help, val) in [
            ("Interface", "", &mut a.ui_font),
            ("Code", "Paths, commands and ports", &mut a.mono_font),
            ("Prompt", "Pick a Nerd Font so its symbols show", &mut a.prompt_font),
        ] {
            kit::row(ui, &pal, label, help, |ui| font_picker(ui, label, val, &fonts));
        }
    });

    let changed = a.overrides.keys().filter(|k| *k != "accent").count();
    let help = match changed {
        0 => "Fine-tune any colour of the theme.".to_string(),
        1 => "1 colour changed from the theme.".to_string(),
        n => format!("{n} colours changed from the theme."),
    };
    let show = &mut app.show_colours;
    kit::group(ui, &pal, "Theme colours", "", |_| {}, |ui| {
        kit::row(ui, &pal, "Individual colours", &help, |ui| {
            if kit::button(ui, &pal, Kind::Ghost, None, if *show { "Hide" } else { "Show" }).clicked() {
                *show = !*show;
            }
            if changed > 0 && kit::button(ui, &pal, Kind::Ghost, None, "Undo changes").clicked() {
                a.overrides.retain(|k, _| k == "accent");
            }
        });
        if *show {
            ui.add_space(8.0);
            colour_grid(ui, theme::KEYS.iter().map(|k| (*k, pal.get(k))), |ui, k, c| {
                let set = a.overrides.contains_key(k);
                ui.horizontal(|ui| {
                    if egui::color_picker::color_edit_button_srgba(ui, c, egui::color_picker::Alpha::Opaque).changed() {
                        a.overrides.insert(k.to_string(), color_to_hex(*c));
                    }
                    if set && kit::icon_button(ui, &pal, ic::ARROW_COUNTER_CLOCKWISE, "Back to the theme's colour").clicked() {
                        a.overrides.remove(k);
                    }
                });
                ui.label(RichText::new(k).small().color(if set { pal.text() } else { pal.sub() }));
            });
            ui.add_space(6.0);
        }
    });
}

/// Theme cards, three to a row: each is drawn in its own colours.
fn flavour_cards(ui: &mut Ui, pal: &Palette, flavour: &mut Flavour) {
    const GAP: f32 = 12.0;
    let w = ((ui.available_width() - 2.0 * GAP) / 3.0).floor();
    for (n, line) in Flavour::ALL.chunks(3).enumerate() {
        if n > 0 {
            ui.add_space(GAP);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for &f in line {
                let d = Palette::defaults(f);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 76.0), Sense::click());
                let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                let rad = CornerRadius::same(kit::radius(ui).nw.saturating_add(2));
                ui.painter().rect_filled(rect, rad, d["base"]);
                let inner = rect.shrink(14.0);
                let bar = |y: f32, frac: f32, c: Color32| {
                    let r = egui::Rect::from_min_size(inner.min + vec2(0.0, y), vec2(inner.width() * frac, 7.0));
                    ui.painter().rect_filled(r, CornerRadius::same(4), c);
                };
                bar(0.0, 0.5, d["surface1"]);
                bar(12.0, 0.32, d["surface0"]);
                for (j, k) in ["mauve", "blue", "teal", "peach"].iter().enumerate() {
                    ui.painter().circle_filled(inner.right_top() + vec2(-5.0 - j as f32 * 14.0, 4.0), 4.5, d[k]);
                }
                ui.painter().text(inner.left_bottom(), egui::Align2::LEFT_BOTTOM, f.label(), egui::FontId::proportional(13.0), d["text"]);
                let stroke = if *flavour == f { egui::Stroke::new(2.0, pal.accent) } else { egui::Stroke::new(1.0, mix(pal.surface0(), pal.sub(), 0.6 * t)) };
                ui.painter().rect_stroke(rect, rad, stroke, egui::StrokeKind::Outside);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *flavour = f;
                }
            }
        });
    }
}

fn font_picker(ui: &mut Ui, id: &str, val: &mut String, fonts: &[String]) {
    egui::ComboBox::from_id_salt(("font", id)).width(230.0).selected_text(val.as_str()).height(360.0).show_ui(ui, |ui| {
        for f in fonts {
            ui.selectable_value(val, f.clone(), f);
        }
    });
}
