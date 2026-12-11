//! tern.toml: the single source of truth, plus first-run import from an existing profile.
use crate::theme::Flavour;
use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    pub appearance: Appearance,
    pub terminal: Terminal,
    pub shell: Shell,
    pub projects: Vec<Project>,
    pub sessions: Vec<Session>,
    pub commands: Vec<Command>,
    pub aliases: Vec<Alias>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            terminal: Terminal::default(),
            shell: Shell::default(),
            projects: vec![],
            sessions: vec![],
            commands: vec![Command {
                name: "mkcd".into(),
                description: "Create a folder and step into it".into(),
                body: "param([string]$path)\nNew-Item -ItemType Directory -Force -Path $path | Out-Null\nSet-Location $path".into(),
            }],
            aliases: vec![],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Appearance {
    pub flavour: Flavour,
    pub accent: String,
    /// Any palette key (or "accent") -> "#rrggbb".
    pub overrides: BTreeMap<String, String>,
    pub scale: f32,
    pub radius: u8,
    pub density: Density,
    pub ui_font: String,
    pub mono_font: String,
    pub prompt_font: String,
    pub motion: bool,
    pub start_page: String,
    /// Windows 11 Mica backdrop behind the window.
    pub translucent: bool,
    pub sidebar_open: bool,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            flavour: Flavour::Graphite,
            accent: "mauve".into(),
            overrides: BTreeMap::new(),
            scale: 1.0,
            radius: 6,
            density: Density::Comfortable,
            ui_font: "segoeui".into(),
            mono_font: "CascadiaCode".into(),
            prompt_font: "HackNerdFont-Regular".into(),
            motion: true,
            start_page: "sessions".into(),
            translucent: false,
            sidebar_open: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Terminal {
    /// Windows Terminal window target: "0" = most recent, "new", or any name.
    pub window: String,
    pub shell: String,
    pub editor: String,
}
impl Default for Terminal {
    fn default() -> Self {
        Self { window: "0".into(), shell: "pwsh".into(), editor: "code".into() }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Shell {
    pub prediction_view: String,
    pub prediction_source: String,
    pub history_no_duplicates: bool,
    pub max_history: u32,
    pub tab_menu_complete: bool,
    pub arrow_history_search: bool,
    pub f2_toggles_prediction: bool,
    pub builtin_goto: bool,
    pub builtin_sessions: bool,
    pub builtin_reload: bool,
    pub builtin_kill_port: bool,
    pub builtin_act: bool,
    pub builtin_predict: bool,
    pub starship: bool,
    pub starship_distro: String,
    pub extra: String,
}
impl Default for Shell {
    fn default() -> Self {
        Self {
            prediction_view: "inline".into(),
            prediction_source: "History".into(),
            history_no_duplicates: true,
            max_history: 10000,
            tab_menu_complete: true,
            arrow_history_search: true,
            f2_toggles_prediction: true,
            builtin_goto: true,
            builtin_sessions: true,
            builtin_reload: true,
            builtin_kill_port: true,
            builtin_act: true,
            builtin_predict: true,
            starship: true,
            starship_distro: String::new(),
            extra: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Project {
    pub key: String,
    pub title: String,
    pub path: String,
    /// Palette key used as this project's tint.
    pub color: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Session {
    pub name: String,
    pub description: String,
    pub tabs: Vec<Tab>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Tab {
    pub project: String,
    pub command: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Command {
    pub name: String,
    pub description: String,
    pub body: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Alias {
    pub name: String,
    pub target: String,
}

pub struct Paths {
    pub dir: PathBuf,
    pub config: PathBuf,
    pub starship: PathBuf,
    pub profile_out: PathBuf,
    pub backups: PathBuf,
    pub user_profile: PathBuf,
}

impl Paths {
    pub fn resolve() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = home.join(".config").join("tern");
        let docs = dirs::document_dir().unwrap_or_else(|| home.join("Documents"));
        Self {
            config: dir.join("tern.toml"),
            starship: dir.join("starship.toml"),
            profile_out: dir.join("profile.ps1"),
            backups: dir.join("backups"),
            user_profile: docs.join("PowerShell").join("Microsoft.PowerShell_profile.ps1"),
            dir,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let body = toml::to_string_pretty(self)?;
        let text = format!("# Tern configuration. Edit in the Tern app, or by hand: Tern reloads it on start.\n\n{body}");
        write_atomic(path, &text)
    }

    pub fn project(&self, key: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.key == key)
    }
}

pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp~");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Best-effort import of a hand-written profile in the `$Projects` / `$Sessions` style.
pub fn import_profile(text: &str) -> Config {
    let mut cfg = Config::default();
    let proj = Regex::new(r#"(?m)^\s*"?([\w.-]+)"?\s*=\s*@\{\s*Path\s*=\s*"([^"]+)"\s*;\s*Title\s*=\s*"([^"]+)"\s*\}"#).unwrap();
    let tints = ["mauve", "blue", "teal", "peach", "pink", "green", "sapphire", "yellow", "lavender", "flamingo", "sky", "maroon"];
    for (i, c) in proj.captures_iter(text).enumerate() {
        cfg.projects.push(Project {
            key: c[1].into(),
            path: c[2].into(),
            title: c[3].into(),
            color: tints[i % tints.len()].into(),
        });
    }

    if let Some(m) = Regex::new(r"(?i)\$Sessions\s*=\s*@\{").unwrap().find(text) {
        let block = &text[m.end()..];
        let sess = Regex::new(r"(?ms)^\s*([\w-]+)\s*=\s*@\((.*?)^\s*\)").unwrap();
        let line = Regex::new(r#""([^"]+)""#).unwrap();
        // Stop at the first function definition so we don't wander into code.
        let block = &block[..block.find("\nfunction ").unwrap_or(block.len())];
        for c in sess.captures_iter(block) {
            let mut s = Session { name: c[1].into(), ..Default::default() };
            for l in line.captures_iter(&c[2]) {
                if let Some((k, cmd)) = l[1].split_once(':') {
                    s.tabs.push(Tab { project: k.trim().into(), command: cmd.trim().into() });
                }
            }
            if !s.tabs.is_empty() {
                cfg.sessions.push(s);
            }
        }
    }

    if let Some(c) = Regex::new(r#"(?i)\$ENV:STARSHIP_DISTRO\s*=\s*"([^"]*)""#).unwrap().captures(text) {
        cfg.shell.starship_distro = c[1].into();
    }
    if let Some(c) = Regex::new(r"(?i)-PredictionViewStyle\s+(\w+)").unwrap().captures(text) {
        cfg.shell.prediction_view = if c[1].eq_ignore_ascii_case("ListView") { "list".into() } else { "inline".into() };
    }
    cfg.shell.starship = text.contains("starship init");
    cfg
}

#[cfg(test)]
mod tests {
    #[test]
    fn imports_projects_and_sessions() {
        let text = r#"
# edit the $Sessions section below
$Projects = @{
    "user"    = @{ Path = "D:\a\user"; Title = "User End" }
    "intake" = @{ Path = "D:\b\intake";   Title = "Intake" }
}
function goto {}
$Sessions = @{
    daily = @(
        "user    : npm run dev -- --port 3000"
        "intake : & .\venv\Scripts\Activate.ps1 && python -m uvicorn main:app --port 8002"
    )
}
function Start-Session {}
$ENV:STARSHIP_DISTRO = "者 xcad"
Invoke-Expression (&starship init powershell)
"#;
        let c = super::import_profile(text);
        assert_eq!(c.projects.len(), 2);
        assert_eq!(c.sessions.len(), 1);
        assert_eq!(c.sessions[0].tabs[1].project, "intake");
        assert!(c.sessions[0].tabs[1].command.starts_with("& .\\venv"));
        assert_eq!(c.shell.starship_distro, "者 xcad");
    }
}
