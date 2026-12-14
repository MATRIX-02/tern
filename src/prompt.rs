//! Starship config editing (format tokens, module tables, palette) and the real-prompt preview.
use crate::launch::run_hidden;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use toml_edit::{DocumentMut, Item, Table, Value, value};

pub const KNOWN_MODULES: &[&str] = &[
    "aws", "battery", "bun", "c", "character", "cmd_duration", "conda", "container", "dart", "deno", "directory",
    "docker_context", "dotnet", "elixir", "env_var", "fill", "gcloud", "git_branch", "git_commit", "git_metrics",
    "git_state", "git_status", "golang", "hostname", "java", "jobs", "kotlin", "kubernetes", "line_break", "localip",
    "lua", "memory_usage", "nodejs", "os", "package", "php", "python", "ruby", "rust", "shell", "shlvl", "status",
    "sudo", "swift", "terraform", "time", "username", "zig",
];

pub const DEFAULT_FORMAT: &str = "$all";

/// The prompt a new PC starts with. It uses no icons, so it looks right in any font.
pub const STARTER: &str = include_str!("../assets/starter-prompt.toml");

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Module(String),
    Text(String),
}

pub fn parse_format(s: &str) -> Vec<Token> {
    let mut out = vec![];
    let mut text = String::new();
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '\\' && i + 1 < cs.len() {
            text.push(c);
            text.push(cs[i + 1]);
            i += 2;
            continue;
        }
        if c == '$' {
            let (name, end) = if i + 1 < cs.len() && cs[i + 1] == '{' {
                let close = cs[i..].iter().position(|&x| x == '}').map(|p| p + i);
                match close {
                    Some(cl) => (cs[i + 2..cl].iter().collect::<String>(), cl + 1),
                    None => (String::new(), i + 1),
                }
            } else {
                let mut j = i + 1;
                while j < cs.len() && (cs[j].is_ascii_alphanumeric() || cs[j] == '_' || cs[j] == '.') {
                    j += 1;
                }
                (cs[i + 1..j].iter().collect::<String>(), j)
            };
            if !name.is_empty() {
                if !text.is_empty() {
                    out.push(Token::Text(std::mem::take(&mut text)));
                }
                out.push(Token::Module(name));
                i = end;
                continue;
            }
        }
        text.push(c);
        i += 1;
    }
    if !text.is_empty() {
        out.push(Token::Text(text));
    }
    out
}

pub fn join_format(tokens: &[Token]) -> String {
    tokens
        .iter()
        .map(|t| match t {
            Token::Module(m) if m.contains('.') => format!("${{{m}}}"),
            Token::Module(m) => format!("${m}"),
            Token::Text(t) => t.clone(),
        })
        .collect()
}

pub struct Prompt {
    pub doc: DocumentMut,
    pub parse_error: Option<String>,
}

impl Prompt {
    pub fn from_str(s: &str) -> Self {
        match s.parse::<DocumentMut>() {
            Ok(doc) => Self { doc, parse_error: None },
            Err(e) => Self { doc: DocumentMut::new(), parse_error: Some(e.to_string()) },
        }
    }
    pub fn text(&self) -> String {
        self.doc.to_string()
    }
    pub fn format(&self) -> String {
        self.doc.get("format").and_then(|i| i.as_str()).unwrap_or(DEFAULT_FORMAT).to_string()
    }
    pub fn tokens(&self) -> Vec<Token> {
        parse_format(&self.format())
    }
    /// Everything in one `$all`, which leaves nothing to arrange.
    pub fn is_one_block(&self) -> bool {
        self.tokens().iter().all(|t| matches!(t, Token::Module(m) if m == "all"))
    }
    /// Replace `$all` with separate parts. Settings for each part are kept.
    pub fn split_block(&mut self) {
        self.set_tokens(&Prompt::from_str(STARTER).tokens());
    }
    pub fn set_tokens(&mut self, t: &[Token]) {
        let s = join_format(t);
        self.doc["format"] = value(s);
    }
    pub fn enabled(&self, module: &str) -> bool {
        !self.table(module).and_then(|t| t.get("disabled")).and_then(|v| v.as_bool()).unwrap_or(crate::modules::off_by_default(module))
    }
    pub fn set_enabled(&mut self, module: &str, on: bool) {
        let t = self.table_mut(module);
        if on != crate::modules::off_by_default(module) {
            t.remove("disabled");
        } else {
            t["disabled"] = value(!on);
        }
    }
    pub fn table(&self, path: &str) -> Option<&Table> {
        let mut cur = self.doc.as_table();
        for part in path.split('.') {
            cur = cur.get(part)?.as_table()?;
        }
        Some(cur)
    }
    pub fn table_mut(&mut self, path: &str) -> &mut Table {
        let mut cur = self.doc.as_table_mut();
        for part in path.split('.') {
            if !cur.get(part).map(|i| i.is_table()).unwrap_or(false) {
                let mut t = Table::new();
                t.set_implicit(false);
                cur.insert(part, Item::Table(t));
            }
            cur = cur.get_mut(part).unwrap().as_table_mut().unwrap();
        }
        cur
    }
    /// Scalar options of a module, as editable strings. Nested tables are returned as their dotted path.
    pub fn options(&self, module: &str) -> (Vec<(String, Scalar)>, Vec<String>) {
        let mut scalars = vec![];
        let mut nested = vec![];
        if let Some(t) = self.table(module) {
            for (k, v) in t.iter() {
                match v {
                    Item::Value(Value::String(s)) => scalars.push((k.to_string(), Scalar::Str(s.value().clone()))),
                    Item::Value(Value::Boolean(b)) => scalars.push((k.to_string(), Scalar::Bool(*b.value()))),
                    Item::Value(Value::Integer(i)) => scalars.push((k.to_string(), Scalar::Int(*i.value()))),
                    Item::Value(Value::Float(f)) => scalars.push((k.to_string(), Scalar::Float(*f.value()))),
                    Item::Table(_) => nested.push(format!("{module}.{k}")),
                    _ => {}
                }
            }
        }
        (scalars, nested)
    }
    pub fn set_option(&mut self, module: &str, key: &str, v: &Scalar) {
        let t = self.table_mut(module);
        // Preserve the key's existing decor (comments, alignment) where possible.
        let new = match v {
            Scalar::Str(s) => Value::from(s.as_str()),
            Scalar::Bool(b) => Value::from(*b),
            Scalar::Int(i) => Value::from(*i),
            Scalar::Float(f) => Value::from(*f),
        };
        match t.get_mut(key) {
            Some(Item::Value(old)) => {
                let decor = old.decor().clone();
                *old = new;
                *old.decor_mut() = decor;
            }
            _ => {
                t.insert(key, Item::Value(new));
            }
        }
    }
    pub fn remove_option(&mut self, module: &str, key: &str) {
        self.table_mut(module).remove(key);
    }
    pub fn palette_name(&self) -> Option<String> {
        self.doc.get("palette").and_then(|v| v.as_str()).map(String::from)
    }
    pub fn palette(&self) -> Vec<(String, String)> {
        let Some(name) = self.palette_name() else { return vec![] };
        self.table(&format!("palettes.{name}"))
            .map(|t| t.iter().filter_map(|(k, v)| Some((k.to_string(), v.as_str()?.to_string()))).collect())
            .unwrap_or_default()
    }
    pub fn set_palette_color(&mut self, key: &str, hex: &str) {
        let name = self.palette_name().unwrap_or_else(|| {
            self.doc["palette"] = value("tern");
            "tern".into()
        });
        let t = self.table_mut(&format!("palettes.{name}"));
        match t.get_mut(key) {
            Some(Item::Value(old)) => {
                let decor = old.decor().clone();
                *old = Value::from(hex);
                *old.decor_mut() = decor;
            }
            _ => {
                t.insert(key, value(hex));
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    Str(String),
    Bool(bool),
    Int(i64),
    Float(f64),
}

// ── Preview ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum AnsiColor {
    #[default]
    Default,
    Index(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sgr {
    pub fg: AnsiColor,
    pub bg: AnsiColor,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
}

pub fn parse_ansi(s: &str) -> Vec<(String, Sgr)> {
    let mut out: Vec<(String, Sgr)> = vec![];
    let mut cur = Sgr::default();
    let mut buf = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\x1b' {
            buf.push(c);
            continue;
        }
        match it.peek() {
            Some('[') => {
                it.next();
                let mut params = String::new();
                let mut fin = ' ';
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        fin = d;
                        break;
                    }
                    params.push(d);
                }
                if fin != 'm' {
                    continue;
                }
                if !buf.is_empty() {
                    out.push((std::mem::take(&mut buf), cur));
                }
                let nums: Vec<u32> = if params.is_empty() { vec![0] } else { params.split(';').map(|p| p.parse().unwrap_or(0)).collect() };
                let mut i = 0;
                while i < nums.len() {
                    let n = nums[i];
                    match n {
                        0 => cur = Sgr::default(),
                        1 => cur.bold = true,
                        2 => cur.dim = true,
                        3 => cur.italic = true,
                        4 => cur.underline = true,
                        22 => {
                            cur.bold = false;
                            cur.dim = false
                        }
                        23 => cur.italic = false,
                        24 => cur.underline = false,
                        30..=37 => cur.fg = AnsiColor::Index((n - 30) as u8),
                        90..=97 => cur.fg = AnsiColor::Index((n - 90 + 8) as u8),
                        40..=47 => cur.bg = AnsiColor::Index((n - 40) as u8),
                        100..=107 => cur.bg = AnsiColor::Index((n - 100 + 8) as u8),
                        39 => cur.fg = AnsiColor::Default,
                        49 => cur.bg = AnsiColor::Default,
                        38 | 48 => {
                            let col = match nums.get(i + 1) {
                                Some(5) => {
                                    let c = AnsiColor::Index(*nums.get(i + 2).unwrap_or(&7) as u8);
                                    i += 2;
                                    c
                                }
                                Some(2) => {
                                    let g = |k: usize| *nums.get(i + k).unwrap_or(&0) as u8;
                                    let c = AnsiColor::Rgb(g(2), g(3), g(4));
                                    i += 4;
                                    c
                                }
                                _ => AnsiColor::Default,
                            };
                            if n == 38 { cur.fg = col } else { cur.bg = col }
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            Some(']') => {
                // OSC: skip to BEL or ST
                it.next();
                while let Some(d) = it.next() {
                    if d == '\x07' || (d == '\x1b' && it.peek() == Some(&'\\')) {
                        if d == '\x1b' {
                            it.next();
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    if !buf.is_empty() {
        out.push((buf, cur));
    }
    out
}

#[derive(Default)]
pub struct PreviewState {
    pub generation: u64,
    pub running: bool,
    pub result: Option<Result<Vec<(String, Sgr)>, String>>,
    pub cwd: String,
}

#[derive(Clone, Default)]
pub struct Preview {
    pub state: Arc<Mutex<PreviewState>>,
}

impl Preview {
    /// Render `toml` with the real starship binary, in `cwd`. Older requests are discarded.
    pub fn request(&self, ctx: &eframe::egui::Context, toml: String, cwd: String, ok_status: bool) {
        let generation_id = {
            let mut s = self.state.lock().unwrap();
            s.generation += 1;
            s.running = true;
            s.cwd = cwd.clone();
            s.generation
        };
        let state = self.state.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = render(&toml, &cwd, ok_status);
            let mut s = state.lock().unwrap();
            if s.generation == generation_id {
                s.result = Some(res);
                s.running = false;
                ctx.request_repaint();
            }
        });
    }
}

fn render(toml: &str, cwd: &str, ok_status: bool) -> Result<Vec<(String, Sgr)>, String> {
    let tmp: PathBuf = std::env::temp_dir().join(format!("tern-preview-{}.toml", std::process::id()));
    std::fs::write(&tmp, toml).map_err(|e| e.to_string())?;
    let dir = if std::path::Path::new(cwd).is_dir() { cwd.to_string() } else { dirs::home_dir().unwrap_or_default().display().to_string() };
    let status = if ok_status { "0" } else { "1" };
    let out = run_hidden(
        "starship",
        &["prompt", "--status", status, "--cmd-duration", "4200", "--terminal-width", "160", "--path", &dir, "--logical-path", &dir],
    )
        .current_dir(&dir)
        .env_remove("PWD")
        .env("STARSHIP_CONFIG", &tmp)
        .env("STARSHIP_SHELL", "")
        .output()
        .map_err(|e| format!("Couldn't run starship ({e}). Is it installed and on PATH?"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let mut spans = parse_ansi(&String::from_utf8_lossy(&out.stdout));
    // starship prints a leading blank line when add_newline is on; trim outer newlines for the preview.
    while spans.first().map(|s| s.0.trim_matches(['\n', '\r']).is_empty()).unwrap_or(false) {
        spans.remove(0);
    }
    if let Some(first) = spans.first_mut() {
        first.0 = first.0.trim_start_matches(['\n', '\r']).to_string();
    }
    let warn = String::from_utf8_lossy(&out.stderr);
    if spans.is_empty() && !warn.trim().is_empty() {
        return Err(warn.trim().to_string());
    }
    Ok(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_off_by_default_can_be_shown() {
        let mut p = Prompt::from_str("[time]\nstyle = \"blue\"\n");
        assert!(!p.enabled("time") && p.enabled("directory"));
        p.set_enabled("time", true);
        assert!(p.enabled("time") && p.text().contains("disabled = false"));
        p.set_enabled("time", false);
        assert!(!p.enabled("time") && !p.text().contains("disabled"));
        p.set_enabled("directory", false);
        assert!(!p.enabled("directory"));
    }

    #[test]
    fn the_starter_prompt_is_in_parts() {
        let p = Prompt::from_str(STARTER);
        assert!(p.parse_error.is_none() && !p.is_one_block() && p.tokens().len() > 5);
        assert!(STARTER.chars().all(|c| !('\u{e000}'..='\u{f8ff}').contains(&c)), "no icons");
        let mut mine = Prompt::from_str("[directory]\nstyle = 'red'\n");
        assert!(mine.is_one_block());
        mine.split_block();
        assert!(mine.tokens() == p.tokens() && mine.text().contains("style = 'red'"));
    }

    #[test]
    fn format_roundtrip() {
        let f = "╭╴(bold green)$os$username${custom.foo}$line_break╰─ $character";
        let t = parse_format(f);
        assert_eq!(t[0], Token::Text("╭╴(bold green)".into()));
        assert!(t.contains(&Token::Module("custom.foo".into())));
        assert_eq!(join_format(&t), f);
    }

    #[test]
    fn ansi_truecolor_and_reset() {
        let s = parse_ansi("\x1b[1;38;2;249;226;175mKAIZEN\x1b[0m at");
        assert_eq!(s[0].0, "KAIZEN");
        assert_eq!(s[0].1.fg, AnsiColor::Rgb(249, 226, 175));
        assert!(s[0].1.bold);
        assert_eq!(s[1].1, Sgr::default());
    }

    #[test]
    fn toggling_a_module_preserves_the_rest() {
        let mut p = Prompt::from_str("# keep me\n[time]\nstyle = 'bold blue' # inline\n");
        p.set_enabled("time", false);
        assert!(!p.enabled("time"));
        p.set_enabled("time", true);
        let s = p.text();
        assert!(s.contains("# keep me") && s.contains("# inline"));
    }
}
