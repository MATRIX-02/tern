//! Export and import: the state behind the one-file backup.
use super::{App, ToastKind};
use crate::env::{self, Report, State};
use crate::prompt::Prompt;
use crate::transfer::{self, Bundle, Opened, Outcome, Parts};
use crate::vault::Vault;
use anyhow::{Context, Result};
use std::path::PathBuf;

/// Where the export or import page is up to.
pub enum Transfer {
    Export { parts: Parts, password: String, again: String, show: bool },
    /// An encrypted file waiting for its password.
    Locked { file: PathBuf, text: String, password: String, show: bool, error: Option<String> },
    /// Opened, with nothing changed yet.
    Review { file: PathBuf, bundle: Box<Bundle>, parts: Parts },
    Done { outcome: Outcome, before: Box<Snapshot>, after: Box<Snapshot> },
}

/// Everything an import can change, for Undo.
#[derive(Clone, PartialEq)]
pub struct Snapshot {
    cfg: crate::config::Config,
    vault: Vault,
    prompt: String,
}

impl App {
    fn snapshot(&self) -> Snapshot {
        Snapshot { cfg: self.cfg.clone(), vault: self.vault.clone(), prompt: self.prompt.text() }
    }

    /// Both directions work on saved values, so unsaved ones have to be settled first.
    fn env_changes_pending(&mut self) -> bool {
        let pending = self.env_draft.as_ref().is_some_and(|d| d.dirty());
        if pending {
            self.page = super::Page::Envs;
            self.toast(ToastKind::Info, "Save or discard your env changes first.");
        }
        pending
    }

    pub fn start_export(&mut self) {
        if !self.env_changes_pending() {
            let parts = Parts { envs: self.vault_error.is_none() && self.vault.projects.values().any(|s| !s.is_empty()), ..Parts::ALL };
            self.close_overlay();
            self.page = super::Page::Backup;
            self.transfer = Some(Transfer::Export { parts, password: String::new(), again: String::new(), show: false });
        }
    }

    pub fn export_to_file(&mut self) {
        let Some(Transfer::Export { parts, password, .. }) = &self.transfer else { return };
        let (bundle, password) = (transfer::collect(&self.cfg, &self.vault, &self.prompt.text(), *parts), password.clone());
        let picked = rfd::FileDialog::new().set_title("Save Tern's settings").add_filter("Tern export", &["tern"]).set_file_name("tern-backup.tern").save_file();
        let Some(file) = picked else { return };
        let saved = transfer::write(&bundle, &password).and_then(|t| std::fs::write(&file, t).with_context(|| format!("writing {}", file.display())));
        match saved {
            Ok(()) => {
                self.transfer = None;
                let note = if bundle.envs.is_some() { " Keep the password: without it the file can't be opened." } else { "" };
                self.toast(ToastKind::Ok, format!("Exported to {}.{note}", file.display()));
            }
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't export: {e:#}")),
        }
    }

    pub fn start_import(&mut self) {
        if self.env_changes_pending() {
            return;
        }
        let picked = rfd::FileDialog::new().set_title("Choose a Tern export").add_filter("Tern export", &["tern"]).add_filter("All files", &["*"]).pick_file();
        if let Some(file) = picked {
            self.open_import(file);
        }
    }

    pub fn open_import(&mut self, file: PathBuf) {
        self.close_overlay();
        self.page = super::Page::Backup;
        let opened = std::fs::read(&file).map_err(anyhow::Error::from).and_then(|b| {
            let text = String::from_utf8_lossy(&b).into_owned();
            transfer::open(&text).map(|o| (o, text))
        });
        match opened {
            Ok((Opened::Plain(b), _)) => self.review(file, b),
            Ok((Opened::Locked, text)) => self.transfer = Some(Transfer::Locked { file, text, password: String::new(), show: false, error: None }),
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't open the file. {e:#}")),
        }
    }

    fn review(&mut self, file: PathBuf, bundle: Bundle) {
        let mut parts = bundle.parts();
        parts.envs &= self.vault_error.is_none();
        self.transfer = Some(Transfer::Review { file, bundle: Box::new(bundle), parts });
    }

    pub fn unlock_import(&mut self) {
        let Some(Transfer::Locked { file, text, password, error, .. }) = &mut self.transfer else { return };
        match transfer::unlock(text, password) {
            Ok(b) => {
                let file = std::mem::take(file);
                self.review(file, b);
            }
            Err(e) => *error = Some(format!("{e:#}")),
        }
    }

    pub fn apply_import(&mut self) {
        let Some(Transfer::Review { bundle, parts, .. }) = &self.transfer else { return };
        let before = self.snapshot();
        let mut next = before.clone();
        let mut prompt = Prompt::from_str(&before.prompt);
        let outcome = match transfer::apply(bundle, *parts, &mut next.cfg, &mut next.vault, &mut prompt) {
            Ok(o) => o,
            Err(e) => return self.toast(ToastKind::Err, format!("Nothing was imported. {e:#}")),
        };
        next.prompt = prompt.text();
        self.save_now();
        if let Err(e) = self.back_up_settings() {
            return self.toast(ToastKind::Err, format!("Nothing was imported, because the backup failed: {e:#}"));
        }
        if self.adopt(&next) {
            let after = Box::new(self.snapshot());
            self.transfer = Some(Transfer::Done { outcome, before: Box::new(before), after });
        }
    }

    /// Undo is offered until something else changes.
    pub fn can_undo_import(&self) -> bool {
        matches!(&self.transfer, Some(Transfer::Done { after, .. }) if **after == self.snapshot())
    }

    pub fn undo_import(&mut self) {
        let Some(Transfer::Done { before, .. }) = &self.transfer else { return };
        let before = (**before).clone();
        if self.adopt(&before) {
            self.transfer = None;
            self.toast(ToastKind::Ok, "Put everything back as it was before the import.");
        }
    }

    /// Switch to another whole state, then bring env files that Tern manages up to date.
    fn adopt(&mut self, next: &Snapshot) -> bool {
        let old = self.vault.clone();
        if next.vault != old && !self.edit_vault(|v| *v = next.vault.clone()) {
            return false;
        }
        self.cfg = next.cfg.clone();
        if self.prompt.text() != next.prompt {
            self.prompt = Prompt::from_str(&next.prompt);
            self.mark_prompt_dirty();
            self.sel_module = None;
        }
        // These point into lists that may have changed.
        (self.editing_session, self.editing_project, self.open_command, self.confirm_delete) = (None, None, None, None);
        (self.env_draft, self.env_next, self.env_rename) = (None, None, None);
        self.env_held.clear();
        self.save_now();

        let mut r = Report::default();
        for p in &self.cfg.projects {
            let Some(State::Managed { env, edited: false }) = env::live_state(&env::target(p)) else { continue };
            if self.vault.vars(&p.id, &env).is_some_and(|v| Some(v) != old.vars(&p.id, &env)) {
                r.add(&self.cfg, &self.vault, &self.paths, &self.listeners(), p, &env, false);
            }
        }
        self.finish(r, true);
        true
    }

    /// The vault copy stays encrypted for this PC.
    fn back_up_settings(&self) -> Result<()> {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
        let dir = self.paths.backups.join(format!("before-import.{secs}"));
        std::fs::create_dir_all(&dir)?;
        for f in [&self.paths.config, &self.paths.starship, &self.paths.vault] {
            if let Some(name) = f.file_name().filter(|_| f.exists()) {
                std::fs::copy(f, dir.join(name)).with_context(|| format!("copying {}", f.display()))?;
            }
        }
        Ok(())
    }
}
