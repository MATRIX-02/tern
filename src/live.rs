//! Background polling of listening ports and per-project git state.
use netstat2::{AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState, get_sockets_info};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Clone, Debug)]
pub struct Listener {
    pub port: u16,
    pub addr: String,
    pub pid: u32,
    pub process: String,
    pub cmd: String,
    pub memory_mb: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectInfo {
    pub exists: bool,
    pub branch: Option<String>,
    pub stack: Vec<&'static str>,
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
    paths: Arc<Mutex<Vec<String>>>,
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
                    let projects = paths.iter().map(|p| (p.clone(), project_info(Path::new(p)))).collect();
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

    pub fn set_project_paths(&self, paths: Vec<String>) {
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

fn scan_ports(sys: &mut System) -> Result<Vec<Listener>, String> {
    let socks = get_sockets_info(AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6, ProtocolFlags::TCP)
        .map_err(|e| format!("Couldn't read the TCP table: {e}"))?;
    sys.refresh_processes(ProcessesToUpdate::All, true);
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
            let (process, cmd, mem) = match sys.process(Pid::from_u32(pid)) {
                Some(p) => (
                    p.name().to_string_lossy().trim_end_matches(".exe").to_string(),
                    p.cmd().iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join(" "),
                    p.memory() as f64 / 1_048_576.0,
                ),
                None => ("?".into(), String::new(), 0.0),
            };
            seen.insert(key, Listener { port: t.local_port, addr: t.local_addr.to_string(), pid, process, cmd, memory_mb: mem });
        }
    }
    Ok(seen.into_values().collect())
}

pub fn project_info(path: &Path) -> ProjectInfo {
    let mut info = ProjectInfo { exists: path.is_dir(), ..Default::default() };
    if !info.exists {
        return info;
    }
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
}
