//! Tern's settings and envs as one file, to back up or move to another PC.
//! With env values the whole file is encrypted with a password, because the vault's own
//! encryption only opens on this PC. Without them it is plain TOML.
use crate::config::{Alias, Appearance, Command, Config, Project, Session, Shell, Terminal};
use crate::env;
use crate::prompt::Prompt;
use crate::vault::{Var, Vault};
use anyhow::{Context, Result, bail};
use chacha20poly1305::aead::{Aead, Generate, Key, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const VERSION: u32 = 1;
pub const MIN_PASSWORD: usize = 8;

/// The parts of Tern a file can carry.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Parts {
    pub envs: bool,
    pub projects: bool,
    pub shell: bool,
    pub appearance: bool,
    pub prompt: bool,
}

impl Parts {
    pub const ALL: Parts = Parts { envs: true, projects: true, shell: true, appearance: true, prompt: true };

    pub fn any(&self) -> bool {
        self.envs || self.projects || self.shell || self.appearance || self.prompt
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default)]
pub struct Bundle {
    pub env_names: Vec<String>,
    pub prompt: Option<String>,
    pub appearance: Option<Appearance>,
    pub shell: Option<ShellPart>,
    pub work: Option<Work>,
    pub envs: Option<Vec<ProjectEnvs>>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default)]
pub struct Work {
    pub projects: Vec<Project>,
    pub sessions: Vec<Session>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default)]
pub struct ShellPart {
    pub options: Shell,
    pub terminal: Terminal,
    pub commands: Vec<Command>,
    pub aliases: Vec<Alias>,
    /// Missing from files made before 0.4.1.
    pub check_updates: Option<bool>,
}

/// One project's envs. The project is named by key and folder, since ids mean nothing elsewhere.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default)]
pub struct ProjectEnvs {
    pub project: String,
    pub path: String,
    pub sets: BTreeMap<String, Vec<Var>>,
}

/// What is on disk: either `plain`, or `salt`, `nonce` and `sealed` (hex).
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct File {
    tern_export: u32,
    salt: String,
    nonce: String,
    sealed: String,
    plain: Option<Bundle>,
}

// ── Reading and writing ───────────────────────────────────────────────────────

pub enum Opened {
    Plain(Bundle),
    Locked,
}

pub fn write(bundle: &Bundle, password: &str) -> Result<String> {
    let mut f = File { tern_export: VERSION, ..Default::default() };
    if bundle.envs.is_none() {
        f.plain = Some(bundle.clone());
        return Ok(format!("# Tern settings. Import this file in Tern. It holds no env values.\n\n{}", toml::to_string(&f)?));
    }
    if password.chars().count() < MIN_PASSWORD {
        bail!("use a password of at least {MIN_PASSWORD} characters");
    }
    let salt = <[u8; 16]>::generate();
    let nonce = XNonce::generate();
    let text = toml::to_string(bundle)?;
    let sealed = cipher(password, &salt)?
        .encrypt(&nonce, Payload { msg: text.as_bytes(), aad: &VERSION.to_le_bytes() })
        .ok()
        .context("couldn't encrypt the file")?;
    (f.salt, f.nonce, f.sealed) = (hex(&salt), hex(&nonce), hex(&sealed));
    Ok(format!("# Tern settings and envs, encrypted. Import this file in Tern with its password.\n\n{}", toml::to_string(&f)?))
}

fn file(text: &str) -> Result<File> {
    // Parser errors can quote the file, so they aren't passed on.
    let f: File = toml::from_str(text.trim_start_matches('\u{feff}')).ok().filter(|f: &File| f.tern_export > 0).context("This isn't a Tern export, or it's damaged.")?;
    if f.tern_export > VERSION {
        bail!("This file comes from a newer Tern. Update Tern, then import it.");
    }
    Ok(f)
}

pub fn open(text: &str) -> Result<Opened> {
    let f = file(text)?;
    match f.plain {
        Some(b) => Ok(Opened::Plain(b)),
        None if f.sealed.is_empty() => bail!("This file is empty."),
        None => Ok(Opened::Locked),
    }
}

pub fn unlock(text: &str, password: &str) -> Result<Bundle> {
    let f = file(text)?;
    let damaged = "This file is damaged.";
    let (salt, nonce, sealed) = (unhex(&f.salt).context(damaged)?, unhex(&f.nonce).context(damaged)?, unhex(&f.sealed).context(damaged)?);
    let nonce = XNonce::try_from(nonce.as_slice()).ok().context(damaged)?;
    let plain = cipher(password, &salt)?
        .decrypt(&nonce, Payload { msg: &sealed, aad: &f.tern_export.to_le_bytes() })
        .ok()
        .context("That password doesn't open this file.")?;
    String::from_utf8(plain).ok().and_then(|t| toml::from_str(&t).ok()).context(damaged)
}

/// Version 1 of the file always uses these Argon2id settings: 64 MiB, 3 passes.
fn cipher(password: &str, salt: &[u8]) -> Result<XChaCha20Poly1305> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let params = Params::new(64 * 1024, 3, 1, Some(32)).ok().context("password settings")?;
    let mut key = Key::<XChaCha20Poly1305>::default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(password.as_bytes(), salt, &mut key).ok().context("This file is damaged.")?;
    Ok(XChaCha20Poly1305::new(&key))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if b.len() % 2 != 0 {
        return None;
    }
    let d = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    b.chunks(2).map(|c| Some(d(c[0])? << 4 | d(c[1])?)).collect()
}

// ── Collecting ────────────────────────────────────────────────────────────────

pub fn collect(cfg: &Config, vault: &Vault, prompt: &str, parts: Parts) -> Bundle {
    // Named one by one, so a new setting can't be left out without deciding to.
    // Whether Setup is done is about this PC, not a preference.
    let Config { appearance, terminal, shell, projects, sessions, commands, aliases, envs: names, setup_done: _, check_updates } = cfg;
    let envs = || {
        projects
            .iter()
            .filter_map(|p| Some((p, vault.sets(&p.id)?)))
            .filter(|(_, sets)| !sets.is_empty())
            .map(|(p, sets)| ProjectEnvs { project: p.key.clone(), path: p.path.clone(), sets: sets.clone() })
            .collect()
    };
    Bundle {
        // Sessions name envs too, so the names go along with either.
        env_names: if parts.envs || parts.projects { names.clone() } else { vec![] },
        prompt: parts.prompt.then(|| prompt.to_string()),
        appearance: parts.appearance.then(|| appearance.clone()),
        shell: parts.shell.then(|| ShellPart {
            options: shell.clone(),
            terminal: terminal.clone(),
            commands: commands.clone(),
            aliases: aliases.clone(),
            check_updates: Some(*check_updates),
        }),
        work: parts.projects.then(|| Work { projects: projects.clone(), sessions: sessions.clone() }),
        envs: parts.envs.then(envs),
    }
}

impl Bundle {
    pub fn parts(&self) -> Parts {
        Parts {
            envs: self.envs.is_some(),
            projects: self.work.is_some(),
            shell: self.shell.is_some(),
            appearance: self.appearance.is_some(),
            prompt: self.prompt.is_some(),
        }
    }

    /// Projects with env values in the file that aren't set up here.
    pub fn unknown_projects(&self, cfg: &Config) -> Vec<String> {
        self.envs.iter().flatten().filter(|e| find(cfg, &e.project, &e.path).is_none()).map(|e| e.project.clone()).collect()
    }
}

// ── Applying ──────────────────────────────────────────────────────────────────

#[derive(Default, Debug)]
pub struct Outcome {
    pub values: usize,
    pub new_projects: usize,
    /// Projects whose folder doesn't exist on this PC.
    pub no_folder: Vec<String>,
    /// Env values left out, and why.
    pub skipped: Vec<String>,
}

/// The same project here: by key, or by folder if it was given another key.
fn find(cfg: &Config, key: &str, path: &str) -> Option<usize> {
    let by_path = |p: &Project| !path.is_empty() && p.path.eq_ignore_ascii_case(path);
    cfg.projects.iter().position(|p| p.key == key).or_else(|| cfg.projects.iter().position(by_path))
}

/// Merge a bundle in. The file wins where both have something; nothing that exists only here is removed.
pub fn apply(b: &Bundle, parts: Parts, cfg: &mut Config, vault: &mut Vault, prompt: &mut Prompt) -> Result<Outcome> {
    let mut out = Outcome::default();
    // Everything that can fail comes first, so a bad file changes nothing.
    let new_prompt = match b.prompt.as_ref().filter(|_| parts.prompt) {
        Some(t) => {
            let p = Prompt::from_str(t);
            if p.parse_error.is_some() {
                bail!("The prompt in this file isn't valid. Untick Prompt to import the rest.");
            }
            Some(p)
        }
        None => None,
    };
    // Names end up in file headers and shell arguments. One that differs only by case is the same env.
    let local_name = |cfg: &Config, n: &str| cfg.envs.iter().find(|e| e.eq_ignore_ascii_case(n)).cloned();
    if parts.envs || parts.projects {
        for n in &b.env_names {
            if env::valid_name(n) && local_name(cfg, n).is_none() {
                cfg.envs.push(n.clone());
            }
        }
    }

    if let Some(w) = b.work.as_ref().filter(|_| parts.projects) {
        let mut keys: BTreeMap<&str, String> = BTreeMap::new();
        for p in &w.projects {
            match find(cfg, &p.key, &p.path) {
                Some(i) => {
                    let mine = &mut cfg.projects[i];
                    keys.insert(&p.key, mine.key.clone());
                    (mine.title, mine.color, mine.env_file) = (p.title.clone(), p.color.clone(), p.env_file.clone());
                    // This PC's folder is right for this PC, unless it's gone.
                    if !Path::new(&mine.path).is_dir() && Path::new(&p.path).is_dir() {
                        mine.path = p.path.clone();
                    }
                }
                None => {
                    let mut p = p.clone();
                    // Ids name folders on disk. ensure_ids replaces a blank one.
                    if !env::valid_name(&p.id) || cfg.projects.iter().any(|x| x.id == p.id) {
                        p.id.clear();
                    }
                    cfg.projects.push(p);
                    out.new_projects += 1;
                }
            }
        }
        cfg.ensure_ids();
        for s in &w.sessions {
            let mut s = s.clone();
            let fix = |e: &mut String| *e = local_name(cfg, e).unwrap_or_default();
            fix(&mut s.env);
            for t in &mut s.tabs {
                fix(&mut t.env);
                if let Some(k) = keys.get(t.project.as_str()) {
                    t.project = k.clone();
                }
            }
            put(&mut cfg.sessions, s, |s| &s.name);
        }
        out.no_folder = cfg.projects.iter().filter(|p| !Path::new(&p.path).is_dir()).map(|p| p.key.clone()).collect();
    }

    if let Some(s) = b.shell.as_ref().filter(|_| parts.shell) {
        (cfg.shell, cfg.terminal) = (s.options.clone(), s.terminal.clone());
        cfg.check_updates = s.check_updates.unwrap_or(cfg.check_updates);
        s.commands.iter().for_each(|c| put(&mut cfg.commands, c.clone(), |c| &c.name));
        s.aliases.iter().for_each(|a| put(&mut cfg.aliases, a.clone(), |a| &a.name));
    }
    if let Some(a) = b.appearance.as_ref().filter(|_| parts.appearance) {
        cfg.appearance = a.clone();
    }
    if let Some(p) = new_prompt {
        *prompt = p;
    }

    for e in b.envs.iter().flatten().filter(|_| parts.envs) {
        let Some(id) = find(cfg, &e.project, &e.path).map(|i| cfg.projects[i].id.clone()) else {
            out.skipped.push(format!("{} isn't one of your projects", e.project));
            continue;
        };
        for (name, vars) in &e.sets {
            let Some(name) = local_name(cfg, name) else {
                out.skipped.push(format!("{} has an env with an invalid name", e.project));
                continue;
            };
            let mut merged = vault.vars(&id, &name).cloned().unwrap_or_default();
            vars.iter().for_each(|v| env::upsert(&mut merged, v.clone()));
            match env::clean(&merged) {
                Ok(m) => {
                    vault.set(&id, &name, m);
                    out.values += vars.len();
                }
                Err(err) => out.skipped.push(format!("{} ({name}): {err}", e.project)),
            }
        }
    }
    Ok(out)
}

/// Replace the entry with the same name, or add it.
fn put<T>(list: &mut Vec<T>, item: T, name: impl Fn(&T) -> &String) {
    match list.iter().position(|x| name(x) == name(&item)) {
        Some(i) => list[i] = item,
        None => list.push(item),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Tab;

    fn var(k: &str, v: &str) -> Var {
        Var { key: k.into(), value: v.into() }
    }

    fn here() -> (Config, Vault, Prompt) {
        let mut cfg = Config { envs: vec!["local".into()], ..Default::default() };
        cfg.projects.push(Project { key: "api".into(), title: "API".into(), path: r"D:\nope\api".into(), id: "one".into(), ..Default::default() });
        cfg.sessions.push(Session { name: "daily".into(), env: "local".into(), tabs: vec![Tab { project: "api".into(), command: "run".into(), env: String::new() }], ..Default::default() });
        let mut vault = Vault::default();
        vault.set("one", "local", vec![var("TOKEN", "\"hunter2\nline\""), var("A", "1")]);
        (cfg, vault, Prompt::from_str("add_newline = false\n"))
    }

    #[test]
    fn round_trips_onto_an_empty_tern() {
        let (cfg, vault, prompt) = here();
        let b = collect(&cfg, &vault, &prompt.text(), Parts::ALL);
        let text = write(&b, "correct horse").unwrap();
        assert!(!text.contains("hunter2") && !text.contains("TOKEN") && !text.contains("nope"));
        assert!(matches!(open(&text).unwrap(), Opened::Locked));
        assert!(unlock(&text, "wrong horse").is_err());
        let back = unlock(&text, "correct horse").unwrap();
        assert!(back == b && back.parts() == Parts::ALL);

        let (mut c, mut v, mut p) = (Config::default(), Vault::default(), Prompt::from_str(""));
        assert_eq!(back.unknown_projects(&c), ["api"]);
        let out = apply(&back, Parts::ALL, &mut c, &mut v, &mut p).unwrap();
        assert!(c == cfg && v == vault && p.text() == prompt.text());
        assert!(out.values == 2 && out.new_projects == 1 && out.skipped.is_empty() && out.no_folder == ["api"]);
    }

    #[test]
    fn every_setting_travels() {
        let (mut cfg, vault, prompt) = here();
        cfg.appearance.accent = "teal".into();
        cfg.appearance.overrides.insert("base".into(), "#101010".into());
        (cfg.appearance.scale, cfg.appearance.start_page, cfg.appearance.sidebar_open) = (1.2, "ports".into(), false);
        (cfg.terminal.editor, cfg.terminal.window) = ("zed".into(), "new".into());
        (cfg.shell.extra, cfg.shell.max_history, cfg.shell.builtin_act) = ("Set-Alias x y".into(), 5, false);
        cfg.commands.push(Command { name: "hi".into(), body: "echo hi".into(), ..Default::default() });
        cfg.aliases.push(Alias { name: "gs".into(), ..Default::default() });
        cfg.check_updates = false;
        let text = write(&collect(&cfg, &vault, &prompt.text(), Parts::ALL), "correct horse").unwrap();
        let b = unlock(&text, "correct horse").unwrap();
        let (mut c, mut v, mut p) = (Config::default(), Vault::default(), Prompt::from_str(""));
        apply(&b, Parts::ALL, &mut c, &mut v, &mut p).unwrap();
        assert!(c == cfg && v == vault && p.text() == prompt.text());

        // A file from 0.4.0 doesn't say, so this Tern's choice stays.
        let mut old = b.clone();
        old.shell.as_mut().unwrap().check_updates = None;
        apply(&old, Parts::ALL, &mut c, &mut v, &mut p).unwrap();
        assert!(!c.check_updates);
    }

    #[test]
    fn env_values_need_a_password_and_settings_do_not() {
        let (cfg, vault, _) = here();
        assert!(write(&collect(&cfg, &vault, "", Parts::ALL), "short").is_err());
        let b = collect(&cfg, &vault, "", Parts { envs: false, ..Parts::ALL });
        let text = write(&b, "").unwrap();
        assert!(!text.contains("hunter2") && !text.contains("TOKEN"));
        assert!(matches!(open(&text).unwrap(), Opened::Plain(x) if x == b));
    }

    #[test]
    fn rejects_other_and_damaged_files() {
        assert!(open("[projects]\n").is_err() && open("nonsense").is_err() && open("tern_export = 1").is_err());
        assert!(open("tern_export = 99").is_err_and(|e| e.to_string().contains("newer")));
        let (cfg, vault, _) = here();
        let text = write(&collect(&cfg, &vault, "", Parts::ALL), "correct horse").unwrap();
        let at = text.find("sealed = \"").unwrap() + 20;
        let flip = if &text[at..=at] == "0" { "1" } else { "0" };
        assert!(unlock(&format!("{}{flip}{}", &text[..at], &text[at + 1..]), "correct horse").is_err());
        assert!(unhex("0").is_none() && unhex("zz").is_none() && unhex("0aff").unwrap() == [10, 255]);
    }

    #[test]
    fn merging_keeps_what_is_only_here() {
        let (cfg, vault, prompt) = here();
        let mut b = collect(&cfg, &vault, &prompt.text(), Parts::ALL);
        b.env_names.push("bad name".into());
        b.work.as_mut().unwrap().projects.push(Project { key: "web".into(), id: r"..\..\x".into(), ..Default::default() });
        b.envs.as_mut().unwrap().push(ProjectEnvs { project: "gone".into(), ..Default::default() });

        // Here the same folder has another key, and the env another case.
        let (mut c, mut v, mut p) = here();
        c.projects[0].key = "backend".into();
        c.envs = vec!["Local".into()];
        v = { let mut n = Vault::default(); n.set("one", "Local", vec![var("A", "9"), var("MINE", "x")]); drop(v); n };
        c.sessions[0].name = "mine".into();
        c.sessions[0].tabs[0].project = "backend".into();
        let out = apply(&b, Parts::ALL, &mut c, &mut v, &mut p).unwrap();
        assert_eq!(c.envs, ["Local"]);
        assert_eq!(c.projects.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["backend", "web"]);
        assert!(env::valid_name(&c.projects[1].id));
        assert_eq!(c.sessions.iter().map(|s| (s.name.as_str(), s.env.as_str(), s.tabs[0].project.as_str())).collect::<Vec<_>>(), [("mine", "local", "backend"), ("daily", "Local", "backend")]);
        assert!(*v.vars("one", "Local").unwrap() == [var("A", "1"), var("MINE", "x"), var("TOKEN", "\"hunter2\nline\"")]);
        assert_eq!(out.skipped, ["gone isn't one of your projects"]);
    }

    #[test]
    fn unticked_parts_and_bad_prompts_change_nothing() {
        let (cfg, vault, prompt) = here();
        let mut b = collect(&cfg, &vault, "= broken", Parts::ALL);
        b.appearance.as_mut().unwrap().radius = 1;
        let none = Parts { envs: false, projects: false, shell: false, appearance: false, prompt: false };
        let (mut c, mut v, mut p) = (Config::default(), Vault::default(), Prompt::from_str("a = 1\n"));
        assert!(apply(&b, Parts::ALL, &mut c, &mut v, &mut p).is_err());
        apply(&b, none, &mut c, &mut v, &mut p).unwrap();
        assert!(!none.any() && c == Config::default() && v == Vault::default() && p.text() == "a = 1\n" && prompt.parse_error.is_none());
    }
}
