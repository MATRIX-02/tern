//! Env files: parse, render, detect what's live, and switch projects between saved envs.
use crate::config::{Config, Paths, Project, Session};
use crate::live::{Listener, port_in_command};
use crate::vault::{self, EnvSets, Var, Vault};
use anyhow::{Context, Result, bail};
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const HEADER: &str = "# Managed by Tern | env: ";
const KEEP_BACKUPS: usize = 20;

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    /// Written by someone other than Tern.
    Unmanaged,
    /// Written by Tern; `edited` when it changed since.
    Managed { env: String, edited: bool },
}

// ── Format ───────────────────────────────────────────────────────────────────

/// Active variables, and the 1-based numbers of lines that aren't `KEY=value`, blank or a comment.
/// Strict, because it decides whether a live file is safe to replace. `envtext::read` takes other formats.
pub fn parse(text: &str) -> (Vec<Var>, Vec<usize>) {
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    let (mut vars, mut skipped) = (Vec::<Var>::new(), vec![]);
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim().is_empty() || lines[i].trim_start().starts_with('#') {
            i += 1;
        } else if let Some(v) = entry(&lines, &mut i) {
            upsert(&mut vars, v);
        } else {
            i += 1;
            skipped.push(i);
        }
    }
    (vars, skipped)
}

/// The `KEY=value` starting at line `i`, which moves past it. The value is kept as written, quotes included.
pub fn entry(lines: &[&str], i: &mut usize) -> Option<Var> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^\s*(?:export\s+)?([A-Za-z_][A-Za-z0-9_.-]*)\s*=(.*)$").unwrap());
    let c = re.captures(lines[*i])?;
    *i += 1;
    let mut value = c[2].trim().to_string();
    // A quoted value may span lines. Without a closing quote anywhere, keep just this line.
    if let Some(q) = value.chars().next().filter(|q| "\"'`".contains(*q)) {
        if !closes(&value[1..], q) {
            if let Some(n) = lines[*i..].iter().position(|l| closes(l, q)) {
                for l in &lines[*i..=*i + n] {
                    value.push('\n');
                    value.push_str(l);
                }
                value.truncate(value.trim_end().len());
                *i += n + 1;
            }
        }
    }
    Some(Var { key: c[1].into(), value })
}

fn closes(s: &str, quote: char) -> bool {
    let mut escaped = false;
    for c in s.chars() {
        if c == quote && !escaped {
            return true;
        }
        escaped = c == '\\' && !escaped && quote == '"';
    }
    false
}

/// Set a variable, keeping its position if it's already there.
pub fn upsert(vars: &mut Vec<Var>, v: Var) {
    match vars.iter_mut().find(|x| x.key == v.key) {
        Some(x) => x.value = v.value,
        None => vars.push(v),
    }
}

/// Trim, drop blank rows, and make sure the file will read back exactly as entered.
pub fn clean(vars: &[Var]) -> Result<Vec<Var>> {
    let mut out: Vec<Var> = vec![];
    for v in vars {
        let v = Var { key: v.key.trim().into(), value: v.value.trim().replace("\r\n", "\n") };
        if v.key.is_empty() && v.value.is_empty() {
            continue;
        }
        if v.key.is_empty() {
            bail!("One value has no name.");
        }
        if out.iter().any(|o| o.key == v.key) {
            bail!("{} is listed twice.", v.key);
        }
        let (back, bad) = parse(&body(std::slice::from_ref(&v)));
        if !bad.is_empty() || back.as_slice() != std::slice::from_ref(&v) {
            bail!("{} can't be written to an env file. Check its name, and quote values that span lines.", v.key);
        }
        out.push(v);
    }
    // An unclosed quote in one value could swallow the lines after it.
    if parse(&body(&out)).0 != out {
        bail!("A value has an unclosed quote.");
    }
    Ok(out)
}

/// The variables alone, without the line that marks a file as Tern's.
pub fn body(vars: &[Var]) -> String {
    vars.iter().map(|v| format!("{}={}\n", v.key, v.value)).collect()
}

/// FNV-1a over the body, ignoring line endings and trailing space. Detects edits; not a security measure.
pub fn fingerprint(body: &str) -> String {
    let norm = body.replace("\r\n", "\n");
    let h = norm.trim_end().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    format!("{h:016x}")
}

pub fn render(env: &str, vars: &[Var]) -> String {
    let body = body(vars);
    format!("{HEADER}{env} | {}\n{body}", fingerprint(&body))
}

pub fn state_of(text: &str) -> State {
    let (first, rest) = text.trim_start_matches('\u{feff}').split_once('\n').unwrap_or((text, ""));
    match first.trim_end().strip_prefix(HEADER).and_then(|h| h.split_once(" | ")) {
        Some((env, hash)) => State::Managed { env: env.into(), edited: fingerprint(rest) != hash },
        None => State::Unmanaged,
    }
}

/// Env names end up in file headers and shell arguments, so keep them plain.
pub fn valid_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphanumeric()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

// ── Files ────────────────────────────────────────────────────────────────────

pub fn file_name(dir: &Path, configured: &str) -> String {
    if !configured.trim().is_empty() {
        return configured.trim().into();
    }
    for f in [".env.local", ".env"] {
        if dir.join(f).exists() {
            return f.into();
        }
    }
    if dir.join("package.json").exists() { ".env.local" } else { ".env" }.into()
}

pub fn target(p: &Project) -> PathBuf {
    let dir = Path::new(&p.path);
    dir.join(file_name(dir, &p.env_file))
}

/// `None` when there's no file.
pub fn live_state(file: &Path) -> Option<State> {
    std::fs::read(file).ok().map(|b| state_of(&String::from_utf8_lossy(&b)))
}

fn backup(dir: &Path, project_id: &str, bytes: &[u8]) -> Result<()> {
    let dir = dir.join(project_id);
    std::fs::create_dir_all(&dir)?;
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    std::fs::write(dir.join(format!("{t:024}.bin")), vault::protect(bytes)?)?;
    let all = backups(&dir);
    for old in &all[..all.len().saturating_sub(KEEP_BACKUPS)] {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

fn backups(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.retain(|p| p.extension().is_some_and(|e| e == "bin"));
    v.sort();
    v
}

pub fn has_backup(dir: &Path, project_id: &str) -> bool {
    !backups(&dir.join(project_id)).is_empty()
}

/// Put back the most recent file Tern replaced. The current one is backed up, so doing it twice undoes it.
pub fn restore(env_backups: &Path, p: &Project) -> Result<()> {
    let last = backups(&env_backups.join(&p.id)).pop().context("there's no earlier file")?;
    let bytes = vault::unprotect(&std::fs::read(last)?)?;
    let file = target(p);
    if let Ok(now) = std::fs::read(&file) {
        backup(env_backups, &p.id, &now)?;
    }
    std::fs::write(&file, bytes).with_context(|| format!("writing {}", file.display()))
}

// ── Switching ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Switched,
    Unchanged,
    /// The file holds changes Tern has no copy of; nothing was written.
    Held,
}

/// Write one project's env file. Anything the vault doesn't already hold is backed up first.
pub fn apply(env_backups: &Path, p: &Project, sets: &EnvSets, env: &str, force: bool) -> Result<Outcome> {
    let vars = sets.get(env).with_context(|| format!("no “{env}” env saved for {}", p.key))?;
    if !Path::new(&p.path).is_dir() {
        bail!("{} doesn't exist", p.path);
    }
    let file = target(p);
    let text = render(env, vars);
    match std::fs::read(&file) {
        Ok(bytes) => {
            let now = String::from_utf8_lossy(&bytes);
            if now.replace("\r\n", "\n") == text {
                return Ok(Outcome::Unchanged);
            }
            let (current, skipped) = parse(&now);
            let saved = skipped.is_empty() && (current.is_empty() || sets.values().any(|v| *v == current));
            let clean = matches!(state_of(&now), State::Managed { edited: false, .. });
            if !saved && !clean && !force {
                return Ok(Outcome::Held);
            }
            if !(saved && clean) {
                backup(env_backups, &p.id, &bytes).context("backing up the current env file")?;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("reading {}", file.display())),
    }
    // In place rather than write-and-rename: file watchers such as Vite's need a plain change event.
    std::fs::write(&file, text).with_context(|| format!("writing {}", file.display()))?;
    Ok(Outcome::Switched)
}

#[derive(Default, Debug)]
pub struct Report {
    pub switched: Vec<String>,
    pub unchanged: Vec<String>,
    /// (project, env) pairs with nothing saved.
    pub missing: Vec<(String, String)>,
    /// (project, env) pairs left alone because the file has changes Tern has no copy of.
    pub held: Vec<(String, String)>,
    pub errors: Vec<String>,
    pub reloaded: Vec<String>,
    /// Running, but started without `--reload`.
    pub restart: Vec<String>,
}

impl Report {
    pub fn add(&mut self, cfg: &Config, vault: &Vault, paths: &Paths, listeners: &[Listener], p: &Project, env: &str, force: bool) {
        let Some(sets) = vault.sets(&p.id).filter(|s| s.contains_key(env)) else {
            self.missing.push((p.key.clone(), env.into()));
            return;
        };
        match apply(&paths.env_backups, p, sets, env, force) {
            Ok(Outcome::Switched) => {
                self.switched.push(p.key.clone());
                self.reload(cfg, p, listeners);
            }
            Ok(Outcome::Unchanged) => self.unchanged.push(p.key.clone()),
            Ok(Outcome::Held) => self.held.push((p.key.clone(), env.into())),
            Err(e) => self.errors.push(format!("{}: {e:#}", p.key)),
        }
    }

    /// uvicorn's reloader only watches .py files, so bump the app module's modified time.
    pub fn reload(&mut self, cfg: &Config, p: &Project, listeners: &[Listener]) {
        static RE: OnceLock<Regex> = OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r"\buvicorn\s+(?:.*\s)?([\w.]+):\w+").unwrap());
        let mut done = HashSet::new();
        for t in cfg.sessions.iter().flat_map(|s| &s.tabs).filter(|t| t.project == p.key) {
            let Some(c) = re.captures(&t.command) else { continue };
            let port = port_in_command(&t.command).unwrap_or(8000);
            let module = Path::new(&p.path).join(format!("{}.py", c[1].replace('.', "/")));
            // Another project may be on this port. When the owner can't be told, assume it's this one.
            let running = listeners.iter().any(|l| l.port == port && crate::live::project_of(cfg, l).is_none_or(|o| o.path == p.path));
            if !running || !done.insert(module.clone()) {
                continue;
            }
            let touched = t.command.contains("--reload")
                && std::fs::File::options().write(true).open(&module).and_then(|f| f.set_modified(std::time::SystemTime::now())).is_ok();
            if touched { &mut self.reloaded } else { &mut self.restart }.push(p.key.clone());
        }
    }

    pub fn ok(&self) -> bool {
        self.held.is_empty() && self.errors.is_empty()
    }

    pub fn summary(&self) -> String {
        let pairs = |v: &[(String, String)]| v.iter().map(|(p, e)| format!("{p} ({e})")).collect::<Vec<_>>().join(", ");
        let mut s = vec![];
        if !self.switched.is_empty() {
            s.push(format!("Switched {}.", self.switched.join(", ")));
        }
        if !self.unchanged.is_empty() {
            s.push(format!("Already set: {}.", self.unchanged.join(", ")));
        }
        if !self.reloaded.is_empty() {
            s.push(format!("Reloading {}.", self.reloaded.join(", ")));
        }
        if !self.restart.is_empty() {
            s.push(format!("Restart yourself: {}.", self.restart.join(", ")));
        }
        if !self.missing.is_empty() {
            s.push(format!("Nothing saved for {}.", pairs(&self.missing)));
        }
        if !self.held.is_empty() {
            s.push(format!("Left alone, the file has changes Tern hasn't saved: {}.", pairs(&self.held)));
        }
        if !self.errors.is_empty() {
            s.push(format!("Failed: {}.", self.errors.join("; ")));
        }
        s.join(" ")
    }
}

/// Switch every project in a session. `env` replaces the session's own choice; tabs with a fixed env keep it.
pub fn apply_session(cfg: &Config, vault: &Vault, paths: &Paths, listeners: &[Listener], s: &Session, env: Option<&str>, force: bool) -> Report {
    let mut r = Report::default();
    let mut seen = HashSet::new();
    for (key, env) in plan(s, env) {
        if let Some(p) = cfg.project(&key).filter(|_| seen.insert(key.clone())) {
            r.add(cfg, vault, paths, listeners, p, &env, force);
        }
    }
    r
}

/// (project key, env) for each tab that has an env.
fn plan(s: &Session, env: Option<&str>) -> Vec<(String, String)> {
    let base = env.unwrap_or(&s.env);
    s.tabs
        .iter()
        .map(|t| (t.project.clone(), if t.env.is_empty() { base.to_string() } else { t.env.clone() }))
        .filter(|(_, e)| !e.is_empty())
        .collect()
}

pub fn session_uses_env(s: &Session) -> bool {
    !plan(s, None).is_empty()
}

// ── Command line ─────────────────────────────────────────────────────────────

const USAGE: &str = "Usage:\n  tern env session <name> [env] [--force]\n  tern env project <key> <env> [--force]";

/// `tern env …`, used by the generated `ss` and `swenv`. Never prints values.
pub fn cli(args: &[String]) -> i32 {
    match run(args) {
        Ok(r) => {
            let text = r.summary();
            println!("{}", if text.is_empty() { "No env selected." } else { &text });
            if !r.held.is_empty() {
                println!("Save those changes in Tern, or use swenv with -Force to replace them (a backup is kept).");
            }
            if r.ok() { 0 } else { 1 }
        }
        Err(e) => {
            println!("{e:#}");
            1
        }
    }
}

fn run(args: &[String]) -> Result<Report> {
    let force = args.iter().any(|a| a == "--force");
    let args: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--force").collect();
    let paths = Paths::resolve();
    let cfg = Config::load(&paths.config)?;
    let vault = Vault::load(&paths.vault)?;
    let check = |e: &str| -> Result<()> {
        if !cfg.envs.iter().any(|x| x == e) {
            bail!("Unknown env '{e}'. Available: {}", cfg.envs.join(", "));
        }
        Ok(())
    };
    let listeners = || crate::live::scan_once().unwrap_or_default();
    match args[..] {
        ["session", name, ref rest @ ..] if rest.len() < 2 => {
            let s = cfg.sessions.iter().find(|s| s.name == name).with_context(|| format!("Unknown session '{name}'"))?;
            if let Some(e) = rest.first() {
                check(e)?;
            }
            Ok(apply_session(&cfg, &vault, &paths, &listeners(), s, rest.first().copied(), force))
        }
        ["project", key, env] => {
            check(env)?;
            let p = cfg.project(key).with_context(|| format!("Unknown project '{key}'"))?;
            let mut r = Report::default();
            r.add(&cfg, &vault, &paths, &listeners(), p, env, force);
            Ok(r)
        }
        _ => bail!(USAGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Tab;

    fn v(k: &str, val: &str) -> Var {
        Var { key: k.into(), value: val.into() }
    }

    #[test]
    fn parses_real_world_files() {
        let text = "\u{feff}# A=off\r\nA=1\r\nexport B = \"x # y\"\r\nJSON=[\"a\", \"b\"]\r\nURL=http://h/?a=b#c\r\nstray\r\nPEM=\"-----BEGIN\r\nabc\r\n-----END\"\r\nEMPTY=\r\nOPEN=\"it\r\nA=2";
        let (vars, skipped) = parse(text);
        let want = [
            v("A", "2"),
            v("B", "\"x # y\""),
            v("JSON", "[\"a\", \"b\"]"),
            v("URL", "http://h/?a=b#c"),
            v("PEM", "\"-----BEGIN\nabc\n-----END\""),
            v("EMPTY", ""),
            v("OPEN", "\"it"),
        ];
        assert!(vars == want);
        assert_eq!(skipped, [6]);
    }

    #[test]
    fn render_round_trips_and_detects_edits() {
        let vars = vec![v("A", "1"), v("P", "'x\ny'")];
        let text = render("staging", &vars);
        assert!(parse(&text).0 == vars);
        let managed = |edited| State::Managed { env: "staging".into(), edited };
        assert_eq!(state_of(&text), managed(false));
        assert_eq!(state_of(&text.replace('\n', "\r\n")), managed(false));
        assert_eq!(state_of(&text.replace("A=1", "A=2")), managed(true));
        assert_eq!(state_of("A=1\n"), State::Unmanaged);
    }

    #[test]
    fn exported_files_read_back_and_stay_unmanaged() {
        let vars = [v("A", "\"x # y\""), v("URL", "http://h/?a=b#c"), v("PEM", "'x\ny'"), v("EMPTY", "")];
        let text = body(&vars);
        assert!(parse(&text).0 == vars);
        assert_eq!(state_of(&text), State::Unmanaged);
    }

    #[test]
    fn clean_rejects_what_would_not_read_back() {
        assert!(clean(&[v(" A ", " 1 "), v("", "")]).unwrap() == [v("A", "1")]);
        for bad in [vec![v("", "x")], vec![v("a b", "x")], vec![v("A", "1"), v("A", "2")], vec![v("A", "x\ny")], vec![v("A", "\"x"), v("B", "\"y\"")]] {
            assert!(clean(&bad).is_err());
        }
    }

    #[test]
    fn names() {
        assert!(valid_name("staging-2"));
        for bad in ["", "-x", "a b", "a|b", "--force"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn switching_never_loses_edits() {
        let root = std::env::temp_dir().join(format!("tern-env-{}", std::process::id()));
        let (dir, bak) = (root.join("my app"), root.join("bak"));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(file_name(&dir, ""), ".env");
        std::fs::write(dir.join("package.json"), "{}").unwrap();
        assert_eq!(file_name(&dir, ""), ".env.local");
        std::fs::write(dir.join(".env"), "").unwrap();
        assert_eq!(file_name(&dir, ""), ".env");
        assert_eq!(file_name(&dir, ".env.dev"), ".env.dev");

        let p = Project { key: "p".into(), path: dir.display().to_string(), id: "id".into(), ..Default::default() };
        let file = dir.join(".env");
        let mut sets = EnvSets::new();
        sets.insert("local".into(), vec![v("A", "1")]);
        sets.insert("staging".into(), vec![v("A", "2")]);
        let go = |env: &str, force| apply(&bak, &p, &sets, env, force).unwrap();
        let saved = || backups(&bak.join("id"));

        // Unknown content is held until forced, then backed up.
        std::fs::write(&file, "A=9\n").unwrap();
        assert_eq!(go("local", false), Outcome::Held);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "A=9\n");
        assert_eq!(go("local", true), Outcome::Switched);
        assert_eq!(saved().len(), 1);
        assert_eq!(vault::unprotect(&std::fs::read(&saved()[0]).unwrap()).unwrap(), b"A=9\n");

        // Restoring swaps back and forth.
        restore(&bak, &p).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "A=9\n");
        restore(&bak, &p).unwrap();
        assert_eq!(saved().len(), 3);

        // Clean switches need no backup.
        assert_eq!(go("local", false), Outcome::Unchanged);
        assert_eq!(go("staging", false), Outcome::Switched);
        assert_eq!(saved().len(), 3);

        // Outside edits to a managed file are held too.
        std::fs::write(&file, render("staging", &sets["staging"]) + "NEW=1\n").unwrap();
        assert_eq!(go("local", false), Outcome::Held);

        // An imported file whose values are saved switches freely; its comments go to the backup.
        std::fs::write(&file, "# note\nA=1\n").unwrap();
        assert_eq!(go("staging", false), Outcome::Switched);
        assert_eq!(saved().len(), 4);
        assert!(apply(&bak, &p, &sets, "nope", true).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tab_env_overrides_session_env() {
        let tab = |p: &str, e: &str| Tab { project: p.into(), env: e.into(), ..Default::default() };
        let mut s = Session { env: "local".into(), tabs: vec![tab("a", ""), tab("b", "prod")], ..Default::default() };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(plan(&s, None), [pair("a", "local"), pair("b", "prod")]);
        assert_eq!(plan(&s, Some("staging")), [pair("a", "staging"), pair("b", "prod")]);
        s.env.clear();
        assert_eq!(plan(&s, None), [pair("b", "prod")]);
    }

    #[test]
    fn reload_touches_only_running_reloaders() {
        let dir = std::env::temp_dir().join(format!("tern-reload-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("app")).unwrap();
        let file = dir.join("app/main.py");
        std::fs::write(&file, "x = 1").unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
        let set = || std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
        let fresh = || std::fs::metadata(&file).unwrap().modified().unwrap() > old + std::time::Duration::from_secs(60);
        let p = Project { key: "p".into(), path: dir.display().to_string(), ..Default::default() };
        let mut cfg = Config::default();
        cfg.projects = vec![p.clone(), Project { key: "q".into(), path: r"D:\q".into(), ..Default::default() }];
        let cmd = r"& .\venv\Scripts\Activate.ps1 && python -m uvicorn app.main:app --port 8006 --reload";
        cfg.sessions.push(Session { tabs: vec![Tab { project: "p".into(), command: cmd.into(), ..Default::default() }], ..Default::default() });
        let l = |port| Listener { port, ..Default::default() };
        set();
        let mut r = Report::default();
        r.reload(&cfg, &p, &[l(1), Listener { cwd: r"D:\q".into(), ..l(8006) }]);
        assert!(r.reloaded.is_empty() && r.restart.is_empty() && !fresh());
        r.reload(&cfg, &p, &[l(8006)]);
        assert!(r.reloaded == ["p"] && fresh());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "x = 1");
        set();
        cfg.sessions[0].tabs[0].command = cmd.replace(" --reload", "");
        r.reload(&cfg, &p, &[l(8006)]);
        assert!(r.restart == ["p"] && !fresh());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
