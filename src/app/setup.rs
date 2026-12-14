//! Getting a new PC ready: what's missing, and what to do when an install finishes.
use super::{App, ToastKind, scan_fonts};
use crate::setup::{self, Installer, Status, Tool};
use eframe::egui;
use std::time::{Duration, Instant};

pub struct Setup {
    /// Open in place of the page.
    pub open: bool,
    pub status: Status,
    pub installer: Installer,
    checked: Instant,
}

impl Setup {
    pub fn new(status: Status) -> Self {
        Self { open: false, status, installer: Installer::default(), checked: Instant::now() }
    }
}

impl App {
    /// Something is open in place of the page: Setup, Update, Export or Import.
    pub fn overlay(&self) -> bool {
        self.setup.open || self.update.open || self.transfer.is_some()
    }

    pub fn close_overlay(&mut self) {
        self.setup.open = false;
        self.update.open = false;
        self.transfer = None;
    }

    pub fn open_setup(&mut self) {
        self.close_overlay();
        self.setup.open = true;
        self.check_setup();
    }

    /// Look again, and start using anything that has turned up.
    pub fn check_setup(&mut self) {
        setup::refresh_path();
        self.font_index = scan_fonts();
        let now = setup::check(&self.font_index, self.profile_connected());
        self.setup.checked = Instant::now();
        if now == self.setup.status {
            return;
        }
        let had = std::mem::replace(&mut self.setup.status, now);
        if !had.has(Tool::Starship) && self.setup.status.has(Tool::Starship) {
            self.preview_sig.clear(); // render the preview that couldn't be drawn before
        }
        if let Some(f) = self.setup.status.font.clone().filter(|_| !self.font_index.contains_key(&self.cfg.appearance.prompt_font)) {
            self.cfg.appearance.prompt_font = f;
        }
    }

    /// Each frame: react to finished installs, and while Setup is open notice things installed by hand.
    pub(super) fn tick_setup(&mut self, ctx: &egui::Context) {
        let finished = self.setup.installer.take_finished();
        if finished || self.setup.open && self.setup.checked.elapsed() > Duration::from_secs(3) {
            self.check_setup();
        }
        if finished && !self.setup.installer.busy() {
            let failed = Tool::ALL.iter().any(|t| matches!(self.setup.installer.job(*t), Some(setup::Job::Failed(_))));
            // With Setup open, the reason is already on the page.
            if failed && !self.setup.open {
                self.toast(ToastKind::Err, "Something didn't install. Requirements shows why.");
            } else if !failed {
                self.toast(ToastKind::Ok, "Installed and ready to use.");
            }
        }
        if self.setup.open {
            ctx.request_repaint_after(Duration::from_secs(3));
        }
    }

    /// After a terminal wouldn't open: go to Setup when a missing program is the reason.
    pub(super) fn explain_launch_failure(&mut self) {
        self.check_setup();
        let shell = &self.cfg.terminal.shell;
        let needs_shell = shell.trim_end_matches(".exe") == "pwsh" && !self.setup.status.has(Tool::PowerShell);
        if needs_shell || !self.setup.status.has(Tool::Terminal) {
            self.open_setup();
        }
    }

    pub fn use_font_in_terminal(&mut self) {
        let Some(file) = self.setup.status.font.as_ref().and_then(|f| self.font_index.get(f)).cloned() else { return };
        match setup::set_terminal_font(&file) {
            Ok(family) => self.toast(ToastKind::Ok, format!("Windows Terminal will use {family} for PowerShell. Reopen it to see the change.")),
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't set the font: {e:#}")),
        }
        self.check_setup();
    }
}
