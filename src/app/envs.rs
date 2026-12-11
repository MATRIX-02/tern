//! Env actions: everything the UI does with the vault and the projects' env files.
use super::{App, Page, ToastKind};
use crate::env::{self, Report, State};
use crate::vault::{Var, Vault};

/// An env being edited. Nothing is stored until it's saved.
pub struct EnvDraft {
    pub project_id: String,
    pub env: String,
    pub rows: Vec<Row>,
    original: Vec<Var>,
    /// The paste box, when open.
    pub paste: Option<String>,
    /// Git would commit the env file.
    pub exposed: bool,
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
    fn edit_vault(&mut self, f: impl FnOnce(&mut Vault)) -> bool {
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
                true
            }
            Err(e) => {
                self.toast(ToastKind::Err, format!("Couldn't save the env vault: {e:#}"));
                false
            }
        }
    }

    fn finish(&mut self, r: Report, quiet: bool) {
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

    fn listeners(&self) -> Vec<crate::live::Listener> {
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
        if self.env_draft.as_ref().is_some_and(|d| d.project_id == p.id && d.env == from) {
            self.toast(ToastKind::Info, format!("{key} ({from}) is open in the editor. Save or cancel it first."));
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
        if self.env_draft.is_some() {
            self.toast(ToastKind::Info, "Close the open env first.");
            return false;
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
        if self.env_draft.as_ref().is_some_and(|d| d.env == name) {
            self.env_draft = None;
        }
        self.env_held.retain(|(_, e)| e != name);
        self.save_now();
        self.toast(ToastKind::Info, format!("Deleted “{name}”. Env files in your projects weren't touched."));
    }

    /// Drop a removed project's saved envs.
    pub fn forget_project(&mut self, id: &str) {
        if self.env_draft.as_ref().is_some_and(|d| d.project_id == id) {
            self.env_draft = None;
        }
        if self.vault.projects.contains_key(id) {
            self.edit_vault(|v| {
                v.projects.remove(id);
            });
        }
    }

    // ── Editing ───────────────────────────────────────────────────────────────

    pub fn open_env(&mut self, project_id: &str, env: &str) {
        if self.env_draft.as_ref().is_some_and(|d| d.dirty()) {
            self.toast(ToastKind::Info, "Save or cancel your changes first.");
            return;
        }
        let Some(p) = self.cfg.projects.iter().find(|p| p.id == project_id) else { return };
        let original = self.vault.vars(project_id, env).cloned().unwrap_or_default();
        let file = env::target(p);
        // 1 = not ignored. Outside a repo git answers 128, and there's nothing to warn about.
        let exposed = crate::launch::run_hidden("git", &["-C", &p.path, "check-ignore", "-q"])
            .arg(&file)
            .status()
            .is_ok_and(|s| s.code() == Some(1));
        self.env_draft = Some(EnvDraft {
            project_id: project_id.into(),
            env: env.into(),
            rows: original.iter().map(|v| Row { var: v.clone(), revealed: false }).collect(),
            original,
            paste: None,
            exposed,
        });
        self.confirm_delete = None;
        self.page = Page::Envs;
    }

    /// Bring the project's current file into the draft. Commented-out lines are ignored.
    pub fn import_env(&mut self) {
        let Some(id) = self.env_draft.as_ref().map(|d| d.project_id.clone()) else { return };
        let Some(p) = self.cfg.projects.iter().find(|p| p.id == id) else { return };
        let file = env::target(p);
        match std::fs::read(&file) {
            Ok(b) => self.merge_env_text(&String::from_utf8_lossy(&b)),
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't read {}: {e}", file.display())),
        }
    }

    pub fn merge_env_text(&mut self, text: &str) {
        let (vars, skipped) = env::parse(text);
        let n = vars.len();
        if let Some(d) = &mut self.env_draft {
            d.merge(vars);
        }
        let kind = if n == 0 || !skipped.is_empty() { ToastKind::Info } else { ToastKind::Ok };
        self.toast(kind, format!("Added {n} variable{}. Save to keep them.{}", if n == 1 { "" } else { "s" }, skipped_note(&skipped)));
    }

    pub fn save_env(&mut self) {
        let Some(d) = &self.env_draft else { return };
        let (id, env) = (d.project_id.clone(), d.env.clone());
        let vars = match env::clean(&d.vars()) {
            Ok(v) => v,
            Err(e) => return self.toast(ToastKind::Err, format!("Not saved. {e}")),
        };
        if !self.edit_vault(|v| v.set(&id, &env, vars)) {
            return;
        }
        self.env_draft = None;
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
            self.env_draft = None;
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
            exposed: false,
        };
        assert!(!d.dirty());
        d.merge(vec![v("A", "2"), v("B", "3")]);
        assert!(d.dirty() && d.vars() == [v("A", "2"), v("B", "3")]);
    }
}
