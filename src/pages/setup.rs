//! Requirements: what Tern needs, whether this PC has it, and a button to fix what's missing.
//! Also where a new PC starts.
use super::customize::{connect_confirm, connect_profile};
use crate::app::App;
use crate::kit::{self, Kind};
use crate::setup::{Job, Status, Tool};
use crate::theme::Palette;
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as ic;

pub fn setup(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let st = app.setup.status.clone();
    let todo = st.todo();
    let sub = match todo {
        0 => format!("All {} are met.", Status::TOTAL),
        n => format!("{} of {} met. Tern opens without the rest, but the parts that use them won't work.", Status::TOTAL - n, Status::TOTAL),
    };
    let mut close = false;
    // The button ends the first run. After that this is a page like any other.
    let first = !app.cfg.setup_done;
    kit::page_header(ui, &pal, "Requirements", &sub, |ui| {
        close = first && kit::button(ui, &pal, if todo == 0 { Kind::Primary } else { Kind::Secondary }, None, if todo == 0 { "Start using Tern" } else { "Skip for now" }).clicked();
    });

    let free: Vec<Tool> = st.missing.iter().copied().filter(|t| !matches!(app.setup.installer.job(*t), Some(Job::Waiting | Job::Running))).collect();
    let (mut all, mut install): (bool, Vec<Tool>) = (false, vec![]);
    let help = if st.winget && !st.missing.is_empty() { "Installed with winget. Installing one accepts its licence, and Windows may ask for permission." } else { "" };
    kit::group(
        ui,
        &pal,
        "Software",
        help,
        |ui| {
            if st.winget && free.len() > 1 {
                all = kit::button(ui, &pal, Kind::Primary, Some(ic::DOWNLOAD_SIMPLE), "Install all").clicked();
            }
        },
        |ui| {
            let build = if st.windows_ok() { format!("Build {}", st.windows) } else { format!("Needs Windows 10 version 2004 or later. This is build {}", st.windows) };
            kit::row(ui, &pal, "Windows", &build, |ui| if st.windows_ok() { ready(ui, &pal, "Supported") } else { missing(ui, &pal, "Too old") });
            for t in Tool::ALL {
                let job = app.setup.installer.job(t);
                let mut about = t.about().to_string();
                if t == Tool::Font {
                    if let Some(f) = &st.font {
                        about = f.trim_end_matches("-Regular").to_string();
                    }
                }
                kit::row(ui, &pal, t.label(), &about, |ui| match &job {
                    _ if st.has(t) => ready(ui, &pal, "Installed"),
                    Some(Job::Waiting) => quiet(ui, &pal, "Waiting"),
                    Some(Job::Running) => {
                        quiet(ui, &pal, "Installing");
                        ui.add(egui::Spinner::new().size(16.0).color(pal.accent));
                    }
                    _ => {
                        if st.winget && kit::button(ui, &pal, Kind::Secondary, None, if job.is_some() { "Try again" } else { "Install" }).clicked() {
                            install = vec![t];
                        }
                        if (!st.winget || job.is_some()) && kit::button(ui, &pal, Kind::Ghost, Some(ic::ARROW_SQUARE_OUT), "Website").clicked() {
                            let _ = open::that(t.site());
                        }
                        missing(ui, &pal, "Missing");
                    }
                });
                if let Some(Job::Failed(e)) = job.filter(|_| !st.has(t)) {
                    ui.add(egui::Label::new(RichText::new(format!("{}  {e}", ic::WARNING)).color(pal.err())).wrap());
                    ui.add_space(10.0);
                }
            }
            if !st.winget {
                kit::row(ui, &pal, "winget", "With Microsoft's App Installer, Tern can install the rest for you", |ui| {
                    if kit::button(ui, &pal, Kind::Secondary, Some(ic::ARROW_SQUARE_OUT), "Get it").clicked() {
                        let _ = open::that("https://aka.ms/getwinget");
                    }
                });
            }
        },
    );
    if all {
        install = free;
    }
    if !install.is_empty() {
        app.setup.installer.install(ui.ctx(), &install);
    }

    let (mut connect, mut font, mut import, mut project) = (false, false, false, false);
    let replaces = app.paths.user_profile.exists();
    kit::group(ui, &pal, "Connections", "", |_| {}, |ui| {
        let about = if st.has(Tool::PowerShell) { "New terminals get your prompt and Tern's commands" } else { "Install PowerShell 7 first" };
        kit::row(ui, &pal, "PowerShell profile", about, |ui| {
            if st.connected {
                ready(ui, &pal, "Connected");
            } else if !app.confirm_profile {
                ui.add_enabled_ui(st.has(Tool::PowerShell), |ui| connect = kit::button(ui, &pal, Kind::Secondary, None, "Connect").clicked());
                missing(ui, &pal, "Not connected");
            }
        });
        if app.confirm_profile && !st.connected {
            connect_confirm(app, ui, &pal);
            ui.add_space(12.0);
        }
        let about = if st.font.is_some() { "Without it, icons in a prompt show as boxes" } else { "Install a Nerd Font first" };
        kit::row(ui, &pal, "Nerd Font in Windows Terminal", about, |ui| {
            if st.terminal_font {
                ready(ui, &pal, "In use");
            } else {
                ui.add_enabled_ui(st.font.is_some(), |ui| font = kit::button(ui, &pal, Kind::Secondary, None, "Use it").clicked());
                missing(ui, &pal, "Not set");
            }
        });
    });
    if first {
        kit::group(ui, &pal, "Your projects", "", |_| {}, |ui| {
            let n = app.cfg.projects.len();
            let about = if n == 0 { "The folders you work in, to open and jump to".to_string() } else { format!("{n} so far") };
            kit::row(ui, &pal, "Add a project", &about, |ui| project = kit::button(ui, &pal, Kind::Secondary, None, "Go to Projects").clicked());
            kit::row(ui, &pal, "Used Tern on another PC?", "Bring your settings and envs from an exported file", |ui| {
                import = kit::button(ui, &pal, Kind::Secondary, None, "Import").clicked();
            });
        });
    }

    if connect {
        // With no profile to replace there is nothing to ask about.
        if replaces { app.confirm_profile = true } else { connect_profile(app) }
        app.check_setup();
    }
    if font {
        app.use_font_in_terminal();
    }
    if import {
        app.start_import();
    }
    if close || project {
        app.cfg.setup_done = true;
        app.confirm_profile = false;
        app.close_overlay();
        if project {
            app.page = crate::app::Page::Projects;
        }
    }
}

fn ready(ui: &mut Ui, pal: &Palette, text: &str) {
    kit::chip(ui, pal, Some(ic::CHECK), text, pal.ok());
}

fn missing(ui: &mut Ui, pal: &Palette, text: &str) {
    kit::chip(ui, pal, Some(ic::WARNING), text, pal.warn());
}

fn quiet(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(RichText::new(text).color(pal.sub()));
}
