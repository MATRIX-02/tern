//! Looking for new versions now and then, and restarting into one.
use super::{App, ToastKind};
use crate::update::{self, Phase, Updater};
use eframe::egui;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Default)]
pub struct Update {
    /// Open in place of the page.
    pub open: bool,
    pub updater: Updater,
    asked: Option<Instant>,
    /// Restart as soon as the new version is in place.
    restart: bool,
}

impl App {
    pub fn open_update(&mut self) {
        self.close_overlay();
        self.update.open = true;
    }

    pub fn check_for_update(&mut self, ctx: &egui::Context, quiet: bool) {
        self.update.asked = Some(Instant::now());
        self.update.updater.check(ctx, quiet);
    }

    pub fn install_update(&mut self, ctx: &egui::Context) {
        self.update.restart = true;
        self.update.updater.install(ctx);
    }

    pub fn env_unsaved(&self) -> bool {
        self.env_draft.as_ref().is_some_and(|d| d.dirty())
    }

    pub(super) fn tick_update(&mut self, ctx: &egui::Context) {
        if self.cfg.check_updates {
            let wait = self.update.asked.map_or(Duration::ZERO, |t| EVERY.saturating_sub(t.elapsed()));
            if wait.is_zero() {
                self.check_for_update(ctx, true);
            } else {
                ctx.request_repaint_after(wait);
            }
        }
        if self.update.restart && self.update.updater.state().phase == Phase::Ready {
            self.update.restart = false;
            // If they've moved on to something else, let them pick the moment.
            if self.update.open && !self.env_unsaved() {
                self.restart_into_update(ctx);
            }
        }
    }

    pub fn restart_into_update(&mut self, ctx: &egui::Context) {
        // Everything is on disk before the new version reads it.
        self.save_now();
        if self.save_error.is_some() {
            return;
        }
        match update::start_new() {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.toast(ToastKind::Err, format!("{e:#}. Close Tern and open it again.")),
        }
    }
}
