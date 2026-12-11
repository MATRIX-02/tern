//! Background polling of listening ports and per-project git state.
use netstat2::{AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState, get_sockets_info};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use crate::config::{Config, Project, Tab};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// Set in every tab a session opens and inherited by its servers, so a port can be traced back.
pub const SESSION_VAR: &str = "TERN_SESSION";

#[derive(Clone, Debug, Default)]
pub struct Listener {
    pub port: u16,
    pub addr: String,
    pub pid: u32,
    pub process: String,
    pub cmd: String,
    pub memory_mb: f64,
    /// The folder it runs in, when Windows lets Tern read it.
    pub cwd: String,
    /// The Tern session that started it, if one did.
    pub session: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectInfo {
    pub exists: bool,
    pub branch: Option<String>,
    pub stack: Vec<&'static str>,
    pub env_file: String,
    /// What's in the env file; `None` when there isn't one.
    pub env: Option<crate::env::State>,
}

#[derive(Default)]
pub struct Snapshot {
    pub listeners: Vec<Listener>,
    pub projects: HashMap<String, ProjectInfo>,
    pub updated: Option<Instant>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct Live {
    pub snap: Arc<Mutex<Snapshot>>,
    paths: Arc<Mutex<Vec<(String, String)>>>,
    wake: Arc<(Mutex<bool>, std::sync::Condvar)>,
}

impl Live {
    pub fn start(ctx: eframe::egui::Context) -> Self {
        let live = Live {
            snap: Arc::default(),
            paths: Arc::default(),
            wake: Arc::new((Mutex::new(false), std::sync::Condvar::new())),
        };
        let l = live.clone();
        std::thread::Builder::new()
            .name("tern-live".into())
            .spawn(move || {
                let mut sys = System::new().expect("process table");
                loop {
                    let listeners = scan_ports(&mut sys);
                    let paths = l.paths.lock().unwrap().clone();
                    let projects = paths.iter().map(|(p, env)| (p.clone(), project_info(Path::new(p), env))).collect();
                    {
                        let mut s = l.snap.lock().unwrap();
                        match listeners {
                            Ok(v) => {
                                s.listeners = v;
                                s.error = None;
                            }
                            Err(e) => s.error = Some(e),
                        }
                        s.projects = projects;
                        s.updated = Some(Instant::now());
                    }
                    ctx.request_repaint();
                    let (m, cv) = &*l.wake;
                    let mut woke = m.lock().unwrap();
                    if !*woke {
                        woke = cv.wait_timeout(woke, Duration::from_millis(2500)).unwrap().0;
                    }
                    *woke = false;
                }
            })
            .expect("spawn poller");
        live
    }

    /// (project path, configured env file) pairs to watch.
    pub fn set_project_paths(&self, paths: Vec<(String, String)>) {
        let mut p = self.paths.lock().unwrap();
        if *p != paths {
            *p = paths;
            drop(p);
            self.refresh();
        }
    }

    pub fn refresh(&self) {
        let (m, cv) = &*self.wake;
        *m.lock().unwrap() = true;
        cv.notify_one();
    }

    pub fn kill(&self, pid: u32) -> Result<(), String> {
        let Ok(mut sys) = System::new() else { return Err("Couldn't read the process table.".into()) };
        sys.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
        let ok = sys.process(Pid::from_u32(pid)).map(|p| p.kill()).unwrap_or(false);
        self.refresh();
        if ok { Ok(()) } else { Err(format!("Couldn't stop PID {pid}. It may need admin rights or has already exited.")) }
    }
}

/// One port scan, for the command line.
pub fn scan_once() -> Result<Vec<Listener>, String> {
    scan_ports(&mut System::new().map_err(|_| "Couldn't read the process table.".to_string())?)
}

fn scan_ports(sys: &mut System) -> Result<Vec<Listener>, String> {
    let socks = get_sockets_info(AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6, ProtocolFlags::TCP)
        .map_err(|e| format!("Couldn't read the TCP table: {e}"))?;
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let pids: Vec<Pid> = socks.iter().flat_map(|s| &s.associated_pids).map(|&p| Pid::from_u32(p)).collect();
    let once = UpdateKind::OnlyIfNotSet;
    let detail = ProcessRefreshKind::nothing().with_memory().with_cmd(once).with_cwd(once).with_environ(once);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), false, detail);
    // One row per (port, pid); prefer the IPv4 address when both exist.
    let mut seen: BTreeMap<(u16, u32), Listener> = BTreeMap::new();
    for s in socks {
        let ProtocolSocketInfo::Tcp(t) = &s.protocol_socket_info else { continue };
        if t.state != TcpState::Listen {
            continue;
        }
        for &pid in &s.associated_pids {
            if pid == 0 || pid == 4 {
                continue; // idle / System
            }
            let key = (t.local_port, pid);
            if seen.contains_key(&key) && t.local_addr.is_ipv6() {
                continue;
            }
            let mut l = Listener { port: t.local_port, addr: t.local_addr.to_string(), pid, process: "?".into(), ..Default::default() };
            if let Some(p) = sys.process(Pid::from_u32(pid)) {
                l.process = p.name().to_string_lossy().trim_end_matches(".exe").to_string();
                l.cmd = p.cmd().iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join(" ");
                l.memory_mb = p.memory() as f64 / 1_048_576.0;
                l.cwd = p.cwd().map(|c| c.display().to_string()).unwrap_or_default();
                // Only this one variable is kept; the rest can hold secrets.
                l.session = p.environ().iter().find_map(|v| v.to_str()?.strip_prefix(SESSION_VAR)?.strip_prefix('=').map(str::to_string));
            }
            seen.insert(key, l);
        }
    }
    Ok(seen.into_values().collect())
}

pub fn project_info(path: &Path, env_file: &str) -> ProjectInfo {
    let mut info = ProjectInfo { exists: path.is_dir(), ..Default::default() };
    if !info.exists {
        return info;
    }
    info.env_file = crate::env::file_name(path, env_file);
    info.env = crate::env::live_state(&path.join(&info.env_file));
    if let Ok(head) = std::fs::read_to_string(path.join(".git").join("HEAD")) {
        let head = head.trim();
        info.branch = Some(match head.strip_prefix("ref: refs/heads/") {
            Some(b) => b.to_string(),
            None => head.chars().take(7).collect(),
        });
    }
    let has = |f: &str| path.join(f).exists();
    if has("package.json") {
        info.stack.push(if has("next.config.js") || has("next.config.mjs") || has("next.config.ts") { "Next.js" } else { "Node" });
    }
    if has("venv") || has(".venv") || has("requirements.txt") || has("pyproject.toml") {
        info.stack.push("Python");
    }
    if has("Cargo.toml") {
        info.stack.push("Rust");
    }
    if has("go.mod") {
        info.stack.push("Go");
    }
    info
}

fn folder(s: &str) -> String {
    let mut s = s.trim().replace('/', "\\").to_lowercase();
    s.truncate(s.trim_end_matches('\\').len());
    s.push('\\');
    s
}

/// The project a server runs in. The innermost wins when one project's folder is inside another's.
pub fn project_of<'a>(cfg: &'a Config, l: &Listener) -> Option<&'a Project> {
    let (cwd, cmd) = (folder(&l.cwd), l.cmd.replace('/', "\\").to_lowercase());
    let inside = |by_cwd: bool| {
        cfg.projects
            .iter()
            .filter(|p| !p.path.trim().is_empty())
            .filter(|p| if by_cwd { cwd.starts_with(&folder(&p.path)) } else { cmd.contains(&folder(&p.path)) })
            .max_by_key(|p| p.path.len())
    };
    inside(true).or_else(|| inside(false))
}

/// The session that started it, unless that session has since been renamed or deleted.
fn session_of<'a>(cfg: &Config, l: &'a Listener) -> Option<&'a str> {
    l.session.as_deref().filter(|s| cfg.sessions.iter().any(|x| x.name == *s))
}

/// Who a server belongs to, e.g. `daily › user`. `None` when it isn't one of Tern's projects.
pub fn owner(cfg: &Config, l: &Listener) -> Option<String> {
    match (session_of(cfg, l), project_of(cfg, l)) {
        (Some(s), Some(p)) => Some(format!("{s} › {}", p.key)),
        (Some(s), None) => Some(s.into()),
        (None, Some(p)) => Some(p.key.clone()),
        (None, None) => None,
    }
}

#[derive(Debug)]
pub enum TabState<'a> {
    /// The command doesn't name a port.
    NoPort,
    Down(u16),
    Running(&'a Listener),
    /// Something else has this tab's port.
    Taken(&'a Listener),
}

pub fn tab_state<'a>(cfg: &Config, session: &str, t: &Tab, listeners: &'a [Listener]) -> TabState<'a> {
    let Some(port) = port_in_command(&t.command) else { return TabState::NoPort };
    let ours = |l: &Listener| {
        let same_project = project_of(cfg, l).map(|p| cfg.project(&t.project).is_some_and(|q| folder(&q.path) == folder(&p.path)));
        match (same_project, session_of(cfg, l)) {
            (Some(false), _) => false,
            (Some(true), started_by) => started_by.is_none_or(|s| s == session),
            (None, started_by) => started_by == Some(session),
        }
    };
    let mut on_port = listeners.iter().filter(|l| l.port == port).peekable();
    let Some(&first) = on_port.peek() else { return TabState::Down(port) };
    on_port.find(|l| ours(l)).map_or(TabState::Taken(first), TabState::Running)
}

/// Pull a port number out of a dev-server command line.
pub fn port_in_command(cmd: &str) -> Option<u16> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?:--port[ =]|-p[ =]?|PORT=|localhost:|127\.0\.0\.1:)(\d{2,5})\b").unwrap());
    re.captures(cmd).and_then(|c| c[1].parse().ok())
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_ports() {
        use super::port_in_command as p;
        assert_eq!(p("npm run dev -- --port 3000"), Some(3000));
        assert_eq!(p("python -m uvicorn main:app --port 8006 --reload"), Some(8006));
        assert_eq!(p("vite -p 5173"), Some(5173));
        assert_eq!(p("npm start"), None);
    }

    #[test]
    fn a_port_counts_only_for_the_tab_that_owns_it() {
        use super::*;
        use crate::config::Session;
        let project = |key: &str, path: &str| Project { key: key.into(), path: path.into(), ..Default::default() };
        let tab = |p: &str| Tab { project: p.into(), command: "npm run dev -- --port 3000".into(), ..Default::default() };
        let session = |name: &str, p: &str| Session { name: name.into(), tabs: vec![tab(p)], ..Default::default() };
        let cfg = Config {
            projects: vec![project("user", r"D:\My Code\user"), project("docs", "D:/My Code/user-docs/")],
            sessions: vec![session("daily", "user"), session("weekly", "user"), session("help", "docs")],
            ..Default::default()
        };
        let running = |l: &Listener| -> Vec<String> {
            let on = |s: &&Session| matches!(tab_state(&cfg, &s.name, &s.tabs[0], std::slice::from_ref(l)), TabState::Running(_));
            cfg.sessions.iter().filter(on).map(|s| s.name.clone()).collect()
        };
        let l = |cwd: &str, session: Option<&str>| Listener { port: 3000, cwd: cwd.into(), session: session.map(Into::into), ..Default::default() };

        // Started by a session: only that one, even though another shares the project.
        assert_eq!(running(&l(r"d:\my code\USER\", Some("daily"))), ["daily"]);
        // Same port, different project with a similar name.
        assert_eq!(running(&l(r"D:\My Code\user-docs", None)), ["help"]);
        // Started by hand, or by a session since renamed: every session with that project.
        assert_eq!(running(&l(r"D:\My Code\user\sub", None)), ["daily", "weekly"]);
        assert_eq!(running(&l(r"D:\My Code\user", Some("gone"))), ["daily", "weekly"]);
        // Not one of ours at all.
        assert!(running(&l(r"C:\other", None)).is_empty());
        // The folder couldn't be read, but the command line gives it away.
        let by_cmd = Listener { port: 3000, cmd: r"node D:\My Code\user\node_modules\vite\bin\vite.js".into(), ..Default::default() };
        assert_eq!(running(&by_cmd), ["daily", "weekly"]);
        assert_eq!(owner(&cfg, &l(r"D:\My Code\user", Some("daily"))).unwrap(), "daily › user");
        assert!(matches!(tab_state(&cfg, "daily", &tab("user"), &[]), TabState::Down(3000)));
    }
}
