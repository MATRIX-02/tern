//! Env actions: everything the UI does with the vault and the projects' env files.
use super::{App, Page, ToastKind};
use crate::env::{self, Report, State};
use crate::vault::{Var, Vault};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// An env being edited. Nothing is stored until it's saved.
pub struct EnvDraft {
    pub project_id: String,
    pub env: String,
    pub rows: Vec<Row>,
    original: Vec<Var>,
    /// The paste box, when open.
    pub paste: Option<String>,
    /// Shows only variables whose name contains this.
    pub filter: String,
    /// The paste box or a row was just added, and should take the keyboard.
    pub focus_new: bool,
    /// Git would commit the env file. Filled in from a background check.
    exposed: Arc<AtomicBool>,
}

pub struct Row {
    pub var: Var,
    pub revealed: bool,
}

impl EnvDraft {
    pub fn vars(&self) -> Vec<Var> {
        self.rows.iter().map(|r| r.var.clone()).collect()
    }

    pub fn dirty(&self) -> bool {
        self.vars() != self.original
    }

    pub fn exposed(&self) -> bool {
        self.exposed.load(Ordering::Relaxed)
    }

    pub fn add_row(&mut self) {
        self.filter.clear();
        self.focus_new = true;
        self.rows.push(Row { var: Var::default(), revealed: true });
    }

    /// Take the saved values again, keeping what is revealed.
    fn reload(&mut self, saved: Vec<Var>) {
        let shown: Vec<String> = self.rows.iter().filter(|r| r.revealed).map(|r| r.var.key.trim().to_string()).collect();
        self.rows = saved.iter().map(|v| Row { var: v.clone(), revealed: shown.contains(&v.key) }).collect();
        self.original = saved;
    }

    /// Add variables, replacing the values of ones already listed.
    pub fn merge(&mut self, vars: Vec<Var>) {
        for v in vars {
            match self.rows.iter_mut().find(|r| r.var.key == v.key) {
                Some(r) => r.var.value = v.value,
                None => self.rows.push(Row { var: v, revealed: false }),
            }
        }
    }
}

fn skipped_note(skipped: &[usize]) -> String {
    if skipped.is_empty() {
        return String::new();
    }
    let n = skipped.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
    format!(" Couldn't read line {n}.")
}

impl App {
    /// Change the vault on disk first, then in memory. False when it couldn't be saved.
    pub(super) fn edit_vault(&mut self, f: impl FnOnce(&mut Vault)) -> bool {
        if let Some(e) = &self.vault_error {
            let e = format!("The env vault is locked: {e}");
            self.toast(ToastKind::Err, e);
            return false;
        }
        let mut next = self.vault.clone();
        f(&mut next);
        match next.save(&self.paths.vault) {
            Ok(()) => {
                self.vault = next;
                // An editor without changes of its own follows what was saved.
                if self.env_draft.as_ref().is_some_and(|d| !d.dirty()) {
                    self.reload_draft();
                }
                true
            }
            Err(e) => {
                self.toast(ToastKind::Err, format!("Couldn't save the env vault: {e:#}"));
                false
            }
        }
    }

    pub(super) fn finish(&mut self, r: Report, quiet: bool) {
        for (k, e) in &r.held {
            self.env_held.retain(|(x, _)| x != k);
            self.env_held.push((k.clone(), e.clone()));
        }
        self.env_held.retain(|(k, _)| !r.switched.contains(k) && !r.unchanged.contains(k));
        let kind = match (r.ok(), r.missing.is_empty()) {
            (false, _) => ToastKind::Err,
            (true, false) => ToastKind::Info,
            (true, true) => ToastKind::Ok,
        };
        let text = r.summary();
        let nothing_new = r.ok() && r.switched.is_empty() && r.missing.is_empty();
        if !text.is_empty() && !(quiet && nothing_new) {
            self.toast(kind, text);
        }
        self.live.refresh();
    }

    pub(super) fn listeners(&self) -> Vec<crate::live::Listener> {
        self.live.snap.lock().unwrap().listeners.clone()
    }

    /// Choose a session's env and write it to all of its projects now.
    pub fn switch_session(&mut self, i: usize, env: &str) {
        let Some(s) = self.cfg.sessions.get_mut(i) else { return };
        s.env = env.into();
        if !env.is_empty() {
            self.apply_session_env(i, false);
        }
    }

    pub fn apply_session_env(&mut self, i: usize, quiet: bool) {
        let Some(s) = self.cfg.sessions.get(i).filter(|s| env::session_uses_env(s)).cloned() else { return };
        if let Some(e) = &self.vault_error {
            let e = format!("Env files weren't changed. The vault is locked: {e}");
            self.toast(ToastKind::Err, e);
            return;
        }
        let r = env::apply_session(&self.cfg, &self.vault, &self.paths, &self.listeners(), &s, None, false);
        self.finish(r, quiet);
    }

    pub fn switch_project(&mut self, key: &str, env: &str, force: bool) {
        let Some(p) = self.cfg.project(key).cloned() else { return };
        let mut r = Report::default();
        r.add(&self.cfg, &self.vault, &self.paths, &self.listeners(), &p, env, force);
        self.finish(r, false);
    }

    /// The env a hand-edited file came from, if its edits can be saved back there.
    pub fn edited_env(&self, key: &str) -> Option<String> {
        match env::live_state(&env::target(self.cfg.project(key)?)) {
            Some(State::Managed { env, edited: true }) if self.cfg.envs.contains(&env) => Some(env),
            _ => None,
        }
    }

    /// Keep outside edits in the env they were made to, then carry on with the switch.
    pub fn save_edits_and_switch(&mut self, key: &str, from: &str, to: &str) {
        let Some(p) = self.cfg.project(key).cloned() else { return };
        if self.env_draft.as_ref().is_some_and(|d| d.project_id == p.id && d.env == from && d.dirty()) {
            self.toast(ToastKind::Info, format!("You have unsaved changes to {key} ({from}) on the Envs page. Save or discard them first."));
            return;
        }
        match std::fs::read(env::target(&p)) {
            Ok(b) => {
                let (vars, _) = env::parse(&String::from_utf8_lossy(&b));
                if self.edit_vault(|v| v.set(&p.id, from, vars)) {
                    // Forced, because lines that can't be parsed would hold it again. Those stay in the backup.
                    self.switch_project(key, to, true);
                }
            }
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't read the env file: {e}")),
        }
    }

    // ── Env names ─────────────────────────────────────────────────────────────

    fn check_name(&mut self, name: &str) -> bool {
        let problem = if !env::valid_name(name) {
            "Use letters, numbers, dashes, dots or underscores, such as staging."
        } else if self.cfg.envs.iter().any(|e| e.eq_ignore_ascii_case(name)) {
            "There's already an env with that name."
        } else {
            return true;
        };
        self.toast(ToastKind::Err, problem);
        false
    }

    pub fn add_env(&mut self) {
        let name = self.new_env.trim().to_string();
        if self.check_name(&name) {
            self.cfg.envs.push(name);
            self.new_env.clear();
        }
    }

    pub fn rename_env(&mut self, old: &str, new: &str) -> bool {
        let new = new.trim();
        if new == old {
            return true;
        }
        if !self.check_name(new) || !self.edit_vault(|v| v.rename_env(old, new)) {
            return false;
        }
        let swap = |s: &mut String| {
            if s == old {
                *s = new.to_string();
            }
        };
        self.cfg.envs.iter_mut().for_each(swap);
        if let Some(d) = &mut self.env_draft {
            swap(&mut d.env);
            let saved = self.vault.vars(&d.project_id, &d.env).cloned().unwrap_or_default();
            if !d.dirty() {
                d.reload(saved);
            }
        }
        if let Some((_, e)) = &mut self.env_next {
            swap(e);
        }
        for s in &mut self.cfg.sessions {
            swap(&mut s.env);
            s.tabs.iter_mut().for_each(|t| swap(&mut t.env));
        }
        self.env_held.clear();
        self.save_now();
        // Files that are live on it carry the name in their first line.
        for p in self.cfg.projects.clone() {
            let live = matches!(env::live_state(&env::target(&p)), Some(State::Managed { env, edited: false }) if env == old);
            if let Some(sets) = self.vault.sets(&p.id).filter(|s| live && s.contains_key(new)) {
                if let Err(e) = env::apply(&self.paths.env_backups, &p, sets, new, false) {
                    self.toast(ToastKind::Err, format!("{}: {e:#}", p.key));
                }
            }
        }
        self.live.refresh();
        true
    }

    pub fn delete_env(&mut self, name: &str) {
        if !self.edit_vault(|v| v.remove_env(name)) {
            return;
        }
        self.cfg.envs.retain(|e| e != name);
        for s in &mut self.cfg.sessions {
            if s.env == name {
                s.env.clear();
            }
            s.tabs.iter_mut().filter(|t| t.env == name).for_each(|t| t.env.clear());
        }
        if let Some(id) = self.env_draft.as_ref().filter(|d| d.env == name).map(|d| d.project_id.clone()) {
            self.env_draft = None;
            self.env_next = None;
            if let Some(first) = self.cfg.envs.first().cloned() {
                self.load_draft(&id, &first);
            }
        }
        self.env_next = self.env_next.take().filter(|(_, e)| e != name);
        self.env_held.retain(|(_, e)| e != name);
        self.save_now();
        self.toast(ToastKind::Info, format!("Deleted “{name}”. Env files in your projects weren't touched."));
    }

    /// Drop a removed project's saved envs.
    pub fn forget_project(&mut self, id: &str) {
        if self.env_draft.as_ref().is_some_and(|d| d.project_id == id) {
            self.env_draft = None;
            self.env_next = None;
        }
        if self.vault.projects.contains_key(id) {
            self.edit_vault(|v| {
                v.projects.remove(id);
            });
        }
    }

    // ── Editing ───────────────────────────────────────────────────────────────

    /// Show a project's env in the editor. With unsaved changes, the save bar asks about them first.
    pub fn open_env(&mut self, project_id: &str, env: &str) {
        self.page = Page::Envs;
        self.env_manage = false;
        self.env_next = None;
        match &self.env_draft {
            Some(d) if d.project_id == project_id && d.env == env => {}
            Some(d) if d.dirty() => self.env_next = Some((project_id.into(), env.into())),
            _ => self.load_draft(project_id, env),
        }
    }

    /// The editor always has something open once there are projects and envs.
    pub fn ensure_draft(&mut self) {
        let valid = self.env_draft.as_ref().is_some_and(|d| self.cfg.envs.contains(&d.env) && self.cfg.projects.iter().any(|p| p.id == d.project_id));
        if valid {
            return;
        }
        self.env_draft = None;
        let Some(p) = self.cfg.projects.first() else { return };
        let live = match env::live_state(&env::target(p)) {
            Some(State::Managed { env, .. }) if self.cfg.envs.contains(&env) => Some(env),
            _ => None,
        };
        if let Some(e) = live.or_else(|| self.cfg.envs.first().cloned()) {
            let id = p.id.clone();
            self.load_draft(&id, &e);
        }
    }

    fn reload_draft(&mut self) {
        if let Some(d) = &mut self.env_draft {
            d.reload(self.vault.vars(&d.project_id, &d.env).cloned().unwrap_or_default());
        }
    }

    /// Go where a click was headed before the save bar asked.
    fn follow_next(&mut self) {
        if let Some((id, env)) = self.env_next.take() {
            self.load_draft(&id, &env);
        }
    }

    pub fn discard_env(&mut self) {
        self.reload_draft();
        self.follow_next();
    }

    fn load_draft(&mut self, project_id: &str, env: &str) {
        let Some(p) = self.cfg.projects.iter().find(|p| p.id == project_id) else { return };
        let original = self.vault.vars(project_id, env).cloned().unwrap_or_default();
        let file = env::target(p);
        let exposed = Arc::new(AtomicBool::new(false));
        let (flag, dir, live) = (exposed.clone(), p.path.clone(), self.live.clone());
        std::thread::spawn(move || {
            // 1 = not ignored. Outside a repo git answers 128, and there's nothing to warn about.
            let s = crate::launch::run_hidden("git", &["-C", &dir, "check-ignore", "-q"]).arg(&file).status();
            if s.is_ok_and(|s| s.code() == Some(1)) {
                flag.store(true, Ordering::Relaxed);
                live.refresh(); // repaints when it's done
            }
        });
        self.env_draft = Some(EnvDraft {
            project_id: project_id.into(),
            env: env.into(),
            rows: original.iter().map(|v| Row { var: v.clone(), revealed: false }).collect(),
            original,
            paste: None,
            filter: String::new(),
            focus_new: false,
            exposed,
        });
        self.confirm_delete = None;
    }

    /// Bring the project's current file into the draft. Commented-out lines are ignored.
    pub fn import_env(&mut self) {
        let Some(id) = self.env_draft.as_ref().map(|d| d.project_id.clone()) else { return };
        let Some(p) = self.cfg.projects.iter().find(|p| p.id == id) else { return };
        self.import_env_file(&env::target(p));
    }

    pub fn import_env_file(&mut self, file: &std::path::Path) {
        match std::fs::read(file) {
            Ok(b) => {
                self.merge_env_text(&String::from_utf8_lossy(&b));
            }
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't read {}: {e}", file.display())),
        }
    }

    /// False when there was nothing in it to add.
    pub fn merge_env_text(&mut self, text: &str) -> bool {
        let (vars, skipped) = crate::envtext::read(text);
        let n = vars.len();
        if n == 0 {
            self.toast(ToastKind::Info, "No variables found. Tern reads KEY=value lines, YAML and JSON.");
            return false;
        }
        if let Some(d) = &mut self.env_draft {
            d.merge(vars);
        }
        // The save bar shows that it worked; only problems need a message.
        if !skipped.is_empty() {
            self.toast(ToastKind::Info, format!("Added {n} variable{}.{}", if n == 1 { "" } else { "s" }, skipped_note(&skipped)));
        }
        true
    }

    /// Write the variables on screen, saved or not, to a plain env file of the person's choosing.
    pub fn export_env(&mut self) {
        let Some(d) = &self.env_draft else { return };
        let Some(p) = self.cfg.projects.iter().find(|p| p.id == d.project_id) else { return };
        let vars = match env::clean(&d.vars()) {
            Ok(v) => v,
            Err(e) => return self.toast(ToastKind::Err, format!("Not exported. {e}")),
        };
        let (env, own) = (d.env.clone(), env::target(p));
        // Windows won't open the dialog with a name it can't save.
        let name: String = p.key.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '-' } else { c }).collect();
        let picked = rfd::FileDialog::new().set_title(format!("Export {env} for {}", p.title)).add_filter("Env file", &["env"]).add_filter("All files", &["*"]).set_file_name(format!("{name}.{env}.env")).save_file();
        let Some(file) = picked else { return };
        // Written from here, it would lose the mark that tells Tern which env it holds.
        if std::fs::canonicalize(&file).is_ok_and(|f| std::fs::canonicalize(&own).is_ok_and(|o| f == o)) {
            return self.toast(ToastKind::Info, format!("That's the project's own env file. Choose Use {env} to switch it instead."));
        }
        match std::fs::write(&file, env::body(&vars)) {
            Ok(()) => self.toast(ToastKind::Ok, format!("Exported {env} to {}. It's plain text, so be careful who you send it to.", file.display())),
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't write {}: {e}", file.display())),
        }
    }

    pub fn save_env(&mut self) {
        self.confirm_delete = None;
        let Some(d) = &self.env_draft else { return };
        let (id, env) = (d.project_id.clone(), d.env.clone());
        let vars = match env::clean(&d.vars()) {
            Ok(v) => v,
            Err(e) => return self.toast(ToastKind::Err, format!("Not saved. {e}")),
        };
        if !self.edit_vault(|v| v.set(&id, &env, vars)) {
            return;
        }
        self.reload_draft();
        self.follow_next();
        self.save_now(); // the project's id has to be on disk for the vault entry to be found again
        let Some(p) = self.cfg.projects.iter().find(|p| p.id == id).cloned() else { return };
        // If this env is the live one, bring the file up to date.
        if matches!(env::live_state(&env::target(&p)), Some(State::Managed { env: e, .. }) if e == env) {
            self.switch_project(&p.key, &env, false);
        } else {
            self.toast(ToastKind::Ok, format!("Saved {env} for {}.", p.title));
        }
    }

    pub fn delete_env_set(&mut self) {
        let Some(d) = &self.env_draft else { return };
        let (id, env) = (d.project_id.clone(), d.env.clone());
        let done = self.edit_vault(|v| {
            if let Some(s) = v.projects.get_mut(&id) {
                s.remove(&env);
            }
        });
        if done {
            self.reload_draft();
            self.confirm_delete = None;
        }
    }

    pub fn restore_env_file(&mut self, key: &str) {
        let Some(p) = self.cfg.project(key).cloned() else { return };
        match env::restore(&self.paths.env_backups, &p) {
            Ok(()) => {
                let mut r = Report::default();
                r.reload(&self.cfg, &p, &self.listeners());
                self.env_held.retain(|(k, _)| k != key);
                self.live.refresh();
                self.toast(ToastKind::Ok, format!("Put back the previous env file in {}. {}", p.title, r.summary()));
            }
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't restore it: {e:#}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_overwrites_and_appends() {
        let v = |k: &str, x: &str| Var { key: k.into(), value: x.into() };
        let original = vec![v("A", "1")];
        let mut d = EnvDraft {
            project_id: "p".into(),
            env: "e".into(),
            rows: vec![Row { var: v("A", "1"), revealed: true }],
            original,
            paste: None,
            filter: String::new(),
            focus_new: false,
            exposed: Arc::default(),
        };
        assert!(!d.dirty());
        d.merge(vec![v("A", "2"), v("B", "3")]);
        assert!(d.dirty() && d.vars() == [v("A", "2"), v("B", "3")]);
        d.reload(d.vars());
        assert!(!d.dirty() && d.rows[0].revealed && !d.rows[1].revealed);
    }
}
