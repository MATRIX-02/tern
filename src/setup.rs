//! What Tern needs on a PC: finding it, and installing it with winget.
use crate::launch::run_hidden;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tool {
    Terminal,
    PowerShell,
    Starship,
    Font,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Terminal, Tool::PowerShell, Tool::Starship, Tool::Font];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Terminal => "Windows Terminal",
            Tool::PowerShell => "PowerShell 7",
            Tool::Starship => "Starship",
            Tool::Font => "A Nerd Font",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Tool::Terminal => "Sessions and projects open in its tabs",
            Tool::PowerShell => "Runs in those tabs, with g, ss and Tern's other commands",
            Tool::Starship => "Draws the prompt you edit in Tern",
            Tool::Font => "Adds the icons prompts use. Installs JetBrainsMono",
        }
    }

    fn package(self) -> &'static str {
        match self {
            Tool::Terminal => "Microsoft.WindowsTerminal",
            Tool::PowerShell => "Microsoft.PowerShell",
            Tool::Starship => "Starship.Starship",
            Tool::Font => "DEVCOM.JetBrainsMonoNerdFont",
        }
    }

    /// Where to get it by hand, when winget isn't there or fails.
    pub fn site(self) -> &'static str {
        match self {
            Tool::Terminal => "https://aka.ms/terminal",
            Tool::PowerShell => "https://aka.ms/powershell",
            Tool::Starship => "https://starship.rs/installing/",
            Tool::Font => "https://www.nerdfonts.com/font-downloads",
        }
    }
}

// ── What's here ───────────────────────────────────────────────────────────────

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Status {
    /// Windows' build number, such as 26100.
    pub windows: u32,
    pub missing: Vec<Tool>,
    pub winget: bool,
    /// File stem of the Nerd Font to use.
    pub font: Option<String>,
    /// Windows Terminal is set to show a Nerd Font.
    pub terminal_font: bool,
    pub connected: bool,
}

impl Status {
    pub fn has(&self, t: Tool) -> bool {
        !self.missing.contains(&t)
    }

    /// Windows 10 version 2004, the oldest that Windows Terminal runs on.
    pub fn windows_ok(&self) -> bool {
        self.windows >= 19041
    }

    /// Windows, the tools, the profile and the terminal's font.
    pub const TOTAL: usize = Tool::ALL.len() + 3;

    /// How many requirements aren't met.
    pub fn todo(&self) -> usize {
        usize::from(!self.windows_ok()) + self.missing.len() + usize::from(!self.terminal_font) + usize::from(!self.connected)
    }
}

pub fn check(fonts: &BTreeMap<String, PathBuf>, connected: bool) -> Status {
    let font = nerd_font(fonts);
    let missing = Tool::ALL.into_iter().filter(|t| match t {
        Tool::Terminal => find("wt").is_none(),
        Tool::PowerShell => find("pwsh").is_none(),
        Tool::Starship => find("starship").is_none(),
        Tool::Font => font.is_none(),
    });
    let windows = sysinfo::System::kernel_version().ok().and_then(|v| v.rsplit('.').find_map(|n| n.parse().ok().filter(|n| *n > 1000))).unwrap_or(0);
    Status { windows, missing: missing.collect(), winget: find("winget").is_some(), terminal_font: terminal_has_nerd_font(), font, connected }
}

/// Where a command would run from, as Windows resolves it.
pub fn find(exe: &str) -> Option<PathBuf> {
    // App aliases such as wt.exe are links that only symlink_metadata can see.
    let there = |p: &PathBuf| p.symlink_metadata().is_ok_and(|m| !m.is_dir());
    let file = if Path::new(exe).extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) { exe.to_string() } else { format!("{exe}.exe") };
    if Path::new(exe).components().count() > 1 {
        return Some(PathBuf::from(file)).filter(there);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|d| !d.as_os_str().is_empty()).map(|d| d.join(&file)).find(there)
}

fn nerd_font(fonts: &BTreeMap<String, PathBuf>) -> Option<String> {
    let regular = |s: &&String| s.ends_with("-Regular") && (s.contains("NerdFont") || s.contains("NF-"));
    // The plain family first: its icons are full size.
    fonts.keys().find(|s| s.ends_with("NerdFont-Regular")).or_else(|| fonts.keys().find(regular)).cloned()
}

/// Installers add to PATH in the registry, which a running program doesn't see. Pick up what's new.
pub fn refresh_path() {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let now = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&now).collect();
    let before = dirs.len();
    for (root, key) in [(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"), (HKEY_CURRENT_USER, "Environment")] {
        for d in std::env::split_paths(&reg_string(root, key, "Path").unwrap_or_default()) {
            if !d.as_os_str().is_empty() && !dirs.contains(&d) {
                dirs.push(d);
            }
        }
    }
    if dirs.len() > before {
        if let Ok(p) = std::env::join_paths(dirs) {
            // SAFETY: on Windows the environment is changed through a thread-safe system call.
            unsafe { std::env::set_var("PATH", p) };
        }
    }
}

pub fn reg_string(root: windows_sys::Win32::System::Registry::HKEY, key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide(name));
    let mut buf = vec![0u16; 32 * 1024];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: both names end in a zero, and `bytes` is the size of `buf`, which the call doesn't exceed.
    // REG_EXPAND_SZ values come back with their %names% filled in.
    let code = unsafe {
        RegGetValueW(root, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut bytes)
    };
    let len = buf.iter().position(|c| *c == 0)?;
    (code == 0).then(|| String::from_utf16_lossy(&buf[..len]))
}

// ── Windows Terminal's font ───────────────────────────────────────────────────

/// The profiles Windows Terminal makes for PowerShell 7 and Windows PowerShell have fixed ids.
const PWSH_PROFILE: &str = "{574e775e-4f2a-5b96-ac1e-a2962a402336}";
const POWERSHELL_PROFILE: &str = "{61c54bbd-c2c6-5271-96e7-009a87ff44bf}";

/// The Windows Terminal profile to open a shell with, when Tern set the font on it.
/// Without this, a tab opened with a command gets the default look, not the profile's.
pub fn terminal_profile(shell: &str) -> Option<&'static str> {
    terminal_files().filter(|(_, fragment)| fragment.exists())?;
    profile_id(shell)
}

fn profile_id(shell: &str) -> Option<&'static str> {
    match Path::new(shell.trim()).file_stem()?.to_str()?.to_lowercase().as_str() {
        "pwsh" => Some(PWSH_PROFILE),
        "powershell" => Some(POWERSHELL_PROFILE),
        _ => None,
    }
}

fn terminal_files() -> Option<(Vec<PathBuf>, PathBuf)> {
    let local = dirs::data_local_dir()?;
    let packaged = |n: &str| local.join("Packages").join(n).join("LocalState").join("settings.json");
    let settings = vec![
        packaged("Microsoft.WindowsTerminal_8wekyb3d8bbwe"),
        packaged("Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe"),
        local.join(r"Microsoft\Windows Terminal\settings.json"),
    ];
    // Windows Terminal reads extra settings from here, so the user's own file is never edited, and it still wins.
    Some((settings, local.join(r"Microsoft\Windows Terminal\Fragments\Tern\font.json")))
}

fn terminal_has_nerd_font() -> bool {
    let Some((settings, fragment)) = terminal_files() else { return false };
    fragment.exists() || settings.iter().filter_map(|f| std::fs::read_to_string(f).ok()).any(|t| names_nerd_font(&t))
}

fn names_nerd_font(settings: &str) -> bool {
    let re = regex::Regex::new(r#""(?:face|fontFace)"\s*:\s*"[^"]*(?:Nerd Font| NFM?P?)\b[^"]*""#).unwrap();
    re.is_match(settings)
}

pub fn set_terminal_font(font_file: &Path) -> anyhow::Result<String> {
    use anyhow::Context;
    let family = family_name(&std::fs::read(font_file)?).context("couldn't read the font's name")?;
    let (_, fragment) = terminal_files().context("no local app data folder")?;
    crate::config::write_atomic(&fragment, &font_fragment(&family))?;
    Ok(family)
}

fn font_fragment(family: &str) -> String {
    let ids = [PWSH_PROFILE, POWERSHELL_PROFILE];
    let face = family.replace('\\', "\\\\").replace('"', "\\\"");
    let profiles = ids.map(|id| format!("    {{ \"updates\": \"{id}\", \"font\": {{ \"face\": \"{face}\" }} }}")).join(",\n");
    format!("{{\n  \"profiles\": [\n{profiles}\n  ]\n}}\n")
}

/// The family name other programs know a font file by, from its `name` table.
fn family_name(b: &[u8]) -> Option<String> {
    let u16_at = |i: usize| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize);
    let u32_at = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    let table = (0..u16_at(4)?).map(|i| 12 + i * 16).find(|r| b.get(*r..*r + 4) == Some(b"name"))?;
    let name = u32_at(table + 8)?;
    let strings = name + u16_at(name + 4)?;
    let mut found: [Option<String>; 2] = [None, None];
    for r in (0..u16_at(name + 2)?).map(|i| name + 6 + i * 12) {
        // Windows, US English. 16 is the typographic family, which 1 stands in for when it's absent.
        let slot = match (u16_at(r)?, u16_at(r + 4)?, u16_at(r + 6)?) {
            (3, 0x409, 16) => 0,
            (3, 0x409, 1) => 1,
            _ => continue,
        };
        let at = strings + u16_at(r + 10)?;
        let units: Vec<u16> = b.get(at..at + u16_at(r + 8)?)?.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        found[slot] = Some(String::from_utf16_lossy(&units));
    }
    found.into_iter().flatten().next()
}

// ── Installing ────────────────────────────────────────────────────────────────

#[derive(Clone, PartialEq, Debug)]
pub enum Job {
    Waiting,
    Running,
    Failed(String),
}

#[derive(Default)]
struct Queue {
    jobs: BTreeMap<Tool, Job>,
    next: VecDeque<Tool>,
    working: bool,
    finished: bool,
}

/// Installs one thing at a time, since Windows only runs one installer at once.
#[derive(Clone, Default)]
pub struct Installer(Arc<Mutex<Queue>>);

impl Installer {
    pub fn job(&self, t: Tool) -> Option<Job> {
        self.0.lock().unwrap().jobs.get(&t).cloned()
    }

    pub fn busy(&self) -> bool {
        self.0.lock().unwrap().working
    }

    /// True once after something finished, so the caller looks again.
    pub fn take_finished(&self) -> bool {
        std::mem::take(&mut self.0.lock().unwrap().finished)
    }

    pub fn install(&self, ctx: &eframe::egui::Context, tools: &[Tool]) {
        let mut q = self.0.lock().unwrap();
        for t in tools {
            if !matches!(q.jobs.get(t), Some(Job::Waiting | Job::Running)) {
                q.jobs.insert(*t, Job::Waiting);
                q.next.push_back(*t);
            }
        }
        if q.working || q.next.is_empty() {
            return;
        }
        q.working = true;
        drop(q);
        let (me, ctx) = (self.clone(), ctx.clone());
        std::thread::spawn(move || {
            loop {
                let tool = {
                    let mut q = me.0.lock().unwrap();
                    let Some(t) = q.next.pop_front() else {
                        q.working = false;
                        break;
                    };
                    q.jobs.insert(t, Job::Running);
                    t
                };
                ctx.request_repaint();
                let result = winget_install(tool.package());
                refresh_path();
                let mut q = me.0.lock().unwrap();
                match result {
                    Ok(()) => q.jobs.remove(&tool),
                    Err(e) => q.jobs.insert(tool, Job::Failed(e)),
                };
                q.finished = true;
                drop(q);
                ctx.request_repaint();
            }
        });
    }
}

fn winget_install(package: &str) -> Result<(), String> {
    let args = ["install", "--id", package, "-e", "--source", "winget", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"];
    let out = run_hidden("winget", &args).stdin(std::process::Stdio::null()).output().map_err(|e| format!("Couldn't run winget: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(last_line(&String::from_utf8_lossy(&out.stdout)).unwrap_or_else(|| format!("winget stopped with code {:#x}", out.status.code().unwrap_or(-1))))
}

/// winget explains a failure on its last line, after redrawing its progress bar with bare carriage returns.
fn last_line(out: &str) -> Option<String> {
    out.split(['\n', '\r']).map(str::trim).filter(|l| l.chars().any(char::is_alphabetic)).next_back().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_programs_the_way_windows_does() {
        assert!(find("cmd").is_some() && find("cmd.exe").is_some() && find(r"C:\Windows\System32\cmd.exe").is_some());
        assert!(find("tern-no-such-program").is_none() && find(r"C:\nope\cmd.exe").is_none());
    }

    #[test]
    fn counts_what_is_missing() {
        let all = Status { windows: 26100, terminal_font: true, connected: true, ..Default::default() };
        assert_eq!(all.todo(), 0);
        assert_eq!(Status { windows: 18363, ..all.clone() }.todo(), 1);
        let none = Status { missing: Tool::ALL.to_vec(), ..Default::default() };
        assert_eq!(none.todo(), Status::TOTAL);
        assert!(check(&BTreeMap::new(), false).windows >= 10240, "reads this PC's build");
    }

    #[test]
    fn reads_the_registry_path() {
        use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        let p = reg_string(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "Path").unwrap();
        assert!(p.to_lowercase().contains("system32") && !p.contains("%SystemRoot%"), "{p}");
        assert!(reg_string(HKEY_LOCAL_MACHINE, "SOFTWARE", "tern-no-such-value").is_none());
    }

    #[test]
    fn spots_a_nerd_font_in_terminal_settings() {
        for s in [r#""face": "Hack Nerd Font""#, r#""fontFace" : "JetBrainsMono NF""#, r#""face":"CaskaydiaCove NFM""#, r#""face": "Hack Nerd Font Mono""#] {
            assert!(names_nerd_font(s), "{s}");
        }
        assert!(!names_nerd_font(r#""face": "Cascadia Mono", "name": "Hack Nerd Font""#));
    }

    #[test]
    fn knows_the_profile_for_a_shell() {
        assert_eq!(profile_id("pwsh"), Some(PWSH_PROFILE));
        assert_eq!(profile_id(r"C:\Program Files\PowerShell\7\pwsh.exe"), Some(PWSH_PROFILE));
        assert_eq!(profile_id("powershell"), Some(POWERSHELL_PROFILE));
        assert_eq!(profile_id("cmd"), None);
    }

    #[test]
    fn picks_a_regular_nerd_font() {
        let pick = |v: &[&str]| nerd_font(&v.iter().map(|s| (s.to_string(), PathBuf::new())).collect());
        assert_eq!(pick(&["Arial", "HackNerdFont-Bold", "HackNerdFontMono-Regular", "HackNerdFont-Regular"]).as_deref(), Some("HackNerdFont-Regular"));
        assert_eq!(pick(&["HackNerdFontMono-Regular"]).as_deref(), Some("HackNerdFontMono-Regular"));
        assert_eq!(pick(&["Arial-Regular"]), None);
    }

    #[test]
    fn reads_font_names_and_survives_bad_files() {
        let arial = std::fs::read(r"C:\Windows\Fonts\arial.ttf").unwrap();
        assert_eq!(family_name(&arial).as_deref(), Some("Arial"));
        assert_eq!(family_name(&arial[..200]), None);
        assert_eq!(family_name(b"nope"), None);
    }

    #[test]
    fn takes_wingets_reason_from_its_last_line() {
        assert_eq!(last_line("\r   - \r  ██  10%\r\nFound x\r\nNo package found matching input criteria.\r\n  \r\n").as_deref(), Some("No package found matching input criteria."));
        assert_eq!(last_line("\r\n"), None);
        assert!(font_fragment("A \"b\"").contains(r#""face": "A \"b\"""#));
    }
}
