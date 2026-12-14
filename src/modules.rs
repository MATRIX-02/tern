//! Human-facing descriptions of Starship modules and their common options,
//! so the prompt editor can speak in plain words instead of TOML keys.
use egui_phosphor::regular as ic;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cat {
    Essentials,
    Git,
    Languages,
    System,
    Cloud,
}
impl Cat {
    pub const ALL: [Cat; 5] = [Cat::Essentials, Cat::Git, Cat::Languages, Cat::System, Cat::Cloud];
    pub fn label(self) -> &'static str {
        match self {
            Cat::Essentials => "Essentials",
            Cat::Git => "Git",
            Cat::Languages => "Languages & tools",
            Cat::System => "System",
            Cat::Cloud => "Cloud & containers",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Symbol,
    Style,
    Format,
    Bool,
    Number,
}

pub struct Opt {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub help: &'static str,
}

pub struct Info {
    pub name: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub cat: Cat,
    pub about: &'static str,
    pub opts: &'static [Opt],
}

const fn o(key: &'static str, label: &'static str, kind: Kind, help: &'static str) -> Opt {
    Opt { key, label, kind, help }
}

/// Options most modules share.
pub const COMMON: &[Opt] = &[
    o("style", "Colour", Kind::Style, ""),
    o("symbol", "Symbol", Kind::Symbol, "Shown before the value"),
    o("format", "Layout", Kind::Format, "What this part prints. $variables are filled in by Starship"),
];

const LANG: &[Opt] = &[o("version_format", "Version format", Kind::Text, "e.g. v${raw}, or ${major}.${minor}")];

pub const MODULES: &[Info] = &[
    Info { name: "os", label: "Operating system", icon: ic::DESKTOP, cat: Cat::Essentials, about: "An icon for the OS you're on.", opts: &[] },
    Info { name: "username", label: "Username", icon: ic::USER, cat: Cat::Essentials, about: "Who you're logged in as.", opts: &[o("style_user", "Colour", Kind::Style, ""), o("show_always", "Always show", Kind::Bool, "Show even when it's your usual user")] },
    Info { name: "hostname", label: "Computer name", icon: ic::DESKTOP_TOWER, cat: Cat::Essentials, about: "The machine's name.", opts: &[o("ssh_only", "Only over SSH", Kind::Bool, "Hide it on your own machine")] },
    Info {
        name: "directory",
        label: "Folder",
        icon: ic::FOLDER_OPEN,
        cat: Cat::Essentials,
        about: "The folder you're in.",
        opts: &[
            o("truncation_length", "Folders to show", Kind::Number, "How many parent folders to keep"),
            o("truncate_to_repo", "Start at repo root", Kind::Bool, "Inside git, show the path from the repo"),
            o("truncation_symbol", "Cut-off marker", Kind::Symbol, "Shown where the path was shortened"),
            o("read_only", "Read-only marker", Kind::Symbol, "Shown in folders you can't write to"),
        ],
    },
    Info { name: "character", label: "Prompt arrow", icon: ic::CARET_RIGHT, cat: Cat::Essentials, about: "The arrow you type after; turns red when a command fails.", opts: &[o("success_symbol", "After success", Kind::Format, "e.g. [❯](bold green)"), o("error_symbol", "After failure", Kind::Format, "e.g. [❯](bold red)")] },
    Info { name: "line_break", label: "New line", icon: ic::ARROW_ELBOW_DOWN_LEFT, cat: Cat::Essentials, about: "Continues the prompt on the next line.", opts: &[] },
    Info { name: "cmd_duration", label: "Command time", icon: ic::TIMER, cat: Cat::Essentials, about: "How long the last command took.", opts: &[o("min_time", "Show after (ms)", Kind::Number, "Only show for commands slower than this"), o("show_milliseconds", "Show milliseconds", Kind::Bool, "")] },
    Info { name: "time", label: "Clock", icon: ic::CLOCK, cat: Cat::Essentials, about: "The current time.", opts: &[o("time_format", "Time format", Kind::Text, "strftime, e.g. %H:%M or %I:%M %p"), o("use_12hr", "12-hour clock", Kind::Bool, "")] },
    Info { name: "status", label: "Exit code", icon: ic::WARNING_CIRCLE, cat: Cat::Essentials, about: "The last command's exit code when it failed.", opts: &[] },
    Info { name: "jobs", label: "Background jobs", icon: ic::STACK, cat: Cat::Essentials, about: "How many jobs are running in the background.", opts: &[] },
    Info { name: "fill", label: "Spacer", icon: ic::ARROWS_HORIZONTAL, cat: Cat::Essentials, about: "Fills the line so what follows sits on the right.", opts: &[] },
    Info { name: "shell", label: "Shell name", icon: ic::TERMINAL, cat: Cat::Essentials, about: "Which shell you're in.", opts: &[] },
    Info { name: "git_branch", label: "Git branch", icon: ic::GIT_BRANCH, cat: Cat::Git, about: "The branch you're on.", opts: &[o("truncation_length", "Max length", Kind::Number, "Shorten long branch names"), o("only_attached", "Hide when detached", Kind::Bool, "")] },
    Info { name: "git_status", label: "Git changes", icon: ic::GIT_DIFF, cat: Cat::Git, about: "Markers for modified, staged, ahead and behind.", opts: &[o("modified", "Modified", Kind::Symbol, ""), o("staged", "Staged", Kind::Symbol, ""), o("untracked", "Untracked", Kind::Symbol, ""), o("ahead", "Ahead", Kind::Symbol, ""), o("behind", "Behind", Kind::Symbol, "")] },
    Info { name: "git_commit", label: "Git commit", icon: ic::GIT_COMMIT, cat: Cat::Git, about: "The current commit hash.", opts: &[] },
    Info { name: "git_state", label: "Git operation", icon: ic::GIT_MERGE, cat: Cat::Git, about: "Shows REBASING, MERGING and similar.", opts: &[] },
    Info { name: "git_metrics", label: "Lines changed", icon: ic::PLUS_MINUS, cat: Cat::Git, about: "Lines added and removed.", opts: &[] },
    Info { name: "nodejs", label: "Node.js", icon: ic::FILE_JS, cat: Cat::Languages, about: "Node version, in JavaScript projects.", opts: LANG },
    Info { name: "bun", label: "Bun", icon: ic::FILE_JS, cat: Cat::Languages, about: "Bun version.", opts: LANG },
    Info { name: "deno", label: "Deno", icon: ic::FILE_TS, cat: Cat::Languages, about: "Deno version.", opts: LANG },
    Info { name: "python", label: "Python", icon: ic::FILE_PY, cat: Cat::Languages, about: "Python version and active virtualenv.", opts: &[o("pyenv_version_name", "Use pyenv name", Kind::Bool, "")] },
    Info { name: "rust", label: "Rust", icon: ic::GEAR_SIX, cat: Cat::Languages, about: "Rust toolchain version.", opts: LANG },
    Info { name: "golang", label: "Go", icon: ic::CODE, cat: Cat::Languages, about: "Go version.", opts: LANG },
    Info { name: "java", label: "Java", icon: ic::COFFEE, cat: Cat::Languages, about: "Java version.", opts: LANG },
    Info { name: "kotlin", label: "Kotlin", icon: ic::CODE, cat: Cat::Languages, about: "Kotlin version.", opts: LANG },
    Info { name: "dotnet", label: ".NET", icon: ic::CODE, cat: Cat::Languages, about: ".NET SDK version.", opts: LANG },
    Info { name: "php", label: "PHP", icon: ic::CODE, cat: Cat::Languages, about: "PHP version.", opts: LANG },
    Info { name: "ruby", label: "Ruby", icon: ic::DIAMOND, cat: Cat::Languages, about: "Ruby version.", opts: LANG },
    Info { name: "lua", label: "Lua", icon: ic::MOON, cat: Cat::Languages, about: "Lua version.", opts: LANG },
    Info { name: "dart", label: "Dart", icon: ic::CODE, cat: Cat::Languages, about: "Dart version.", opts: LANG },
    Info { name: "swift", label: "Swift", icon: ic::BIRD, cat: Cat::Languages, about: "Swift version.", opts: LANG },
    Info { name: "zig", label: "Zig", icon: ic::LIGHTNING, cat: Cat::Languages, about: "Zig version.", opts: LANG },
    Info { name: "c", label: "C", icon: ic::CODE, cat: Cat::Languages, about: "C compiler version.", opts: LANG },
    Info { name: "elixir", label: "Elixir", icon: ic::DROP, cat: Cat::Languages, about: "Elixir version.", opts: LANG },
    Info { name: "conda", label: "Conda env", icon: ic::FLASK, cat: Cat::Languages, about: "The active conda environment.", opts: &[] },
    Info { name: "package", label: "Package version", icon: ic::PACKAGE, cat: Cat::Languages, about: "The version in package.json, Cargo.toml and friends.", opts: &[] },
    Info { name: "battery", label: "Battery", icon: ic::BATTERY_MEDIUM, cat: Cat::System, about: "Battery level when it's low.", opts: &[] },
    Info { name: "memory_usage", label: "Memory", icon: ic::CPU, cat: Cat::System, about: "RAM in use.", opts: &[o("threshold", "Show above (%)", Kind::Number, "Only show when usage is higher")] },
    Info { name: "localip", label: "Local IP", icon: ic::WIFI_HIGH, cat: Cat::System, about: "This machine's IP address.", opts: &[o("ssh_only", "Only over SSH", Kind::Bool, "")] },
    Info { name: "sudo", label: "Admin rights", icon: ic::SHIELD_CHECK, cat: Cat::System, about: "Shown while elevated.", opts: &[] },
    Info { name: "shlvl", label: "Shell depth", icon: ic::STACK, cat: Cat::System, about: "How many shells deep you are.", opts: &[] },
    Info { name: "env_var", label: "Environment variable", icon: ic::BRACKETS_CURLY, cat: Cat::System, about: "The value of a variable you choose.", opts: &[o("variable", "Variable", Kind::Text, "e.g. NODE_ENV")] },
    Info { name: "docker_context", label: "Docker context", icon: ic::CUBE, cat: Cat::Cloud, about: "The active Docker context.", opts: &[] },
    Info { name: "container", label: "Container", icon: ic::CUBE, cat: Cat::Cloud, about: "Shown inside a container.", opts: &[] },
    Info { name: "kubernetes", label: "Kubernetes", icon: ic::STEERING_WHEEL, cat: Cat::Cloud, about: "Current cluster and namespace.", opts: &[] },
    Info { name: "aws", label: "AWS", icon: ic::CLOUD, cat: Cat::Cloud, about: "Active AWS profile and region.", opts: &[] },
    Info { name: "gcloud", label: "Google Cloud", icon: ic::CLOUD, cat: Cat::Cloud, about: "Active gcloud account and project.", opts: &[] },
    Info { name: "terraform", label: "Terraform", icon: ic::STACK_SIMPLE, cat: Cat::Cloud, about: "Terraform workspace.", opts: &[] },
];

pub fn info(name: &str) -> Option<&'static Info> {
    let base = name.split('.').next().unwrap_or(name);
    MODULES.iter().find(|m| m.name == base)
}

/// "truncation_length" → "Truncation length".
pub fn humanize(key: &str) -> String {
    let s = key.replace('_', " ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

pub fn label(name: &str) -> String {
    match info(name) {
        Some(i) if !name.contains('.') => i.label.to_string(),
        Some(i) => format!("{} › {}", i.label, humanize(name.rsplit('.').next().unwrap_or(name))),
        None => humanize(name),
    }
}

pub fn icon(name: &str) -> &'static str {
    info(name).map(|i| i.icon).unwrap_or(ic::PUZZLE_PIECE)
}

/// Every option worth offering for a module: its own first, then the shared ones.
pub fn suggested(name: &str) -> Vec<&'static Opt> {
    let own = info(name).map(|i| i.opts).unwrap_or(&[]);
    if name == "line_break" || name == "fill" {
        return own.iter().collect();
    }
    let has_style = !matches!(name, "username" | "character" | "battery" | "git_metrics") && !name.contains('.');
    let has_symbol = !matches!(
        name,
        "os" | "username" | "hostname" | "directory" | "character" | "cmd_duration" | "time" | "git_status" | "git_commit" | "git_state" | "git_metrics"
            | "battery" | "localip" | "shell"
    ) && !name.contains('.');
    let mut v: Vec<&Opt> = own.iter().chain(COMMON.iter()).collect();
    v.retain(|o| match o.key {
        "style" => has_style,
        "symbol" => has_symbol,
        "format" => !name.contains('.'),
        _ => true,
    });
    v
}

/// Modules Starship ships switched off. Showing one needs `disabled = false`, not just no setting.
pub fn off_by_default(name: &str) -> bool {
    matches!(
        name,
        "azure" | "cpp" | "direnv" | "fennel" | "fossil_branch" | "fossil_metrics" | "git_metrics" | "hg_branch" | "hg_state" | "kubernetes" | "localip"
            | "memory_usage" | "mise" | "nats" | "os" | "pijul_channel" | "shell" | "shlvl" | "status" | "sudo" | "time"
    )
}

/// What Starship does when a yes/no option isn't set.
pub fn bool_default(name: &str, key: &str) -> bool {
    matches!((name, key), ("hostname" | "localip", "ssh_only") | ("directory", "truncate_to_repo"))
}

/// The style written straight into a layout, like `bold white` in `[$symbol](bold white)`.
/// None when the layout uses the module's own style option (`$style`) or has no styled part.
pub fn layout_style(layout: &str) -> Option<std::ops::Range<usize>> {
    if layout.contains("$style") {
        return None;
    }
    let start = layout.find("](")? + 2;
    let end = start + layout[start..].find(')')?;
    (!layout[start..end].contains('$')).then_some(start..end)
}


/// The style Starship uses when none is set, so the editor shows what is really on screen.
/// From `starship print-config --default`.
pub fn default_style(name: &str) -> &'static str {
    match name {
        "aws" | "git_state" | "shlvl" | "time" | "zig" => "bold yellow",
        "bun" | "ruby" | "rust" | "status" => "bold red",
        "c" => "149 bold",
        "cmd_duration" | "localip" | "python" | "username" => "yellow bold",
        "conda" | "deno" | "git_commit" => "green bold",
        "container" => "red bold dimmed",
        "dart" | "gcloud" | "jobs" | "kotlin" | "lua" | "sudo" => "bold blue",
        "directory" | "kubernetes" => "cyan bold",
        "docker_context" | "dotnet" => "blue bold",
        "elixir" | "git_branch" => "bold purple",
        "fill" => "bold black",
        "git_status" => "red bold",
        "golang" => "bold cyan",
        "hostname" => "green dimmed bold",
        "java" => "red dimmed",
        "memory_usage" => "white bold dimmed",
        "nodejs" => "bold green",
        "os" => "bold white",
        "package" => "208 bold",
        "php" => "147 bold",
        "shell" => "white bold",
        "swift" => "bold 202",
        "terraform" => "bold 105",
        _ => "",
    }
}
// ── Words inside a layout: the "via" in `via [$symbol$branch]($style) ` ─────

/// Split a layout into its fixed text and everything else: `$names`, brackets and styles.
/// There is always one more text than there are other pieces, so a text's place never changes when it's edited.
fn pieces(layout: &str) -> (Vec<String>, Vec<String>) {
    let cs: Vec<char> = layout.chars().collect();
    let (mut texts, mut other) = (vec![String::new()], vec![]);
    let mut i = 0;
    while i < cs.len() {
        let start = i;
        i += match cs[i] {
            '\\' if i + 1 < cs.len() => {
                texts.last_mut().unwrap().extend(&cs[i..i + 2]);
                i += 2;
                continue;
            }
            '$' if cs.get(i + 1) == Some(&'{') => cs[i..].iter().position(|c| *c == '}').map_or(1, |p| p + 1),
            '$' => 1 + cs[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '_').count(),
            // The style belongs to the bracket it follows.
            ']' if cs.get(i + 1) == Some(&'(') => cs[i..].iter().position(|c| *c == ')').map_or(1, |p| p + 1),
            '[' | ']' | '(' | ')' => 1,
            c => {
                texts.last_mut().unwrap().push(c);
                i += 1;
                continue;
            }
        };
        other.push(cs[start..i].iter().collect());
        texts.push(String::new());
    }
    (texts, other)
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut cs = s.chars();
    while let Some(c) = cs.next() {
        out.push(if c == '\\' { cs.next().unwrap_or(c) } else { c });
    }
    out
}

#[derive(Clone, PartialEq, Debug)]
pub struct Word {
    /// Which fixed text of the layout this is.
    pub slot: usize,
    pub label: String,
    pub text: String,
}

pub const BEFORE: &str = "Text before";
pub const AFTER: &str = "Text after";

/// The fixed text worth editing: always what comes before and after the value, then any words or symbols between.
pub fn words(layout: &str) -> Vec<Word> {
    let (texts, other) = pieces(layout);
    let vars: Vec<usize> = (0..other.len()).filter(|i| other[*i].starts_with('$')).collect();
    let (Some(&first), Some(&last)) = (vars.first(), vars.last()) else { return vec![] };
    let wordy = |i: &usize| texts[*i].chars().any(char::is_alphabetic);
    let end = texts.len() - 1;
    let before = (0..=first).find(wordy).unwrap_or(0);
    let after = (last + 1..=end).rev().find(wordy).unwrap_or(end);
    (0..=end)
        .filter_map(|i| {
            let label = if i == before {
                BEFORE.to_string()
            } else if i == after {
                AFTER.to_string()
            } else if texts[i].contains('\n') {
                return None;
            } else if wordy(&i) {
                match other[i..].iter().find(|o| o.starts_with('$')) {
                    Some(v) => format!("{BEFORE} {}", humanize(v.trim_matches(['$', '{', '}'])).to_lowercase()),
                    None => "More text after".into(),
                }
            } else if !texts[i].is_ascii() {
                "Symbol".into()
            } else {
                return None;
            };
            Some(Word { slot: i, label, text: unescape(&texts[i]) })
        })
        .collect()
}

pub fn word_at(layout: &str, slot: usize) -> String {
    pieces(layout).0.get(slot).map(|t| unescape(t)).unwrap_or_default()
}

pub fn set_word(layout: &str, slot: usize, text: &str) -> String {
    let (mut texts, other) = pieces(layout);
    if let Some(t) = texts.get_mut(slot) {
        *t = text.chars().flat_map(|c| "\\$[]()".contains(c).then_some('\\').into_iter().chain([c])).collect();
    }
    texts.iter().enumerate().map(|(i, t)| format!("{t}{}", other.get(i).map_or("", String::as_str))).collect()
}

/// The layout Starship uses when none is set. From `starship print-config --default`.
pub fn default_layout(name: &str) -> Option<&'static str> {
    Some(match name {
        "aws" => r"on [$symbol($profile )(\($region\) )(\[$duration\] )]($style)",
        "battery" => "[$symbol$percentage]($style) ",
        "c" => "via [$symbol($version(-$name) )]($style)",
        "cmd_duration" => "took [$duration]($style) ",
        "conda" => "via [$symbol$environment]($style) ",
        "container" => r"[$symbol \[$name\]]($style) ",
        "directory" => "[$path]($style)[$read_only]($read_only_style) ",
        "docker_context" => "via [$symbol$context]($style) ",
        "dotnet" => "via [$symbol($version )(🎯 $tfm )]($style)",
        "elixir" => r"via [$symbol($version \(OTP $otp_version\) )]($style)",
        "gcloud" => r"on [$symbol$account(@$domain)(\($region\))]($style) ",
        "git_branch" => "on [$symbol$branch(:$remote_branch)]($style) ",
        "git_commit" => r"[\($hash$tag\)]($style) ",
        "git_metrics" => "([+$added]($added_style) )([-$deleted]($deleted_style) )",
        "git_state" => r"\([$state( $progress_current/$progress_total)]($style)\) ",
        "git_status" => r"([\[$all_status$ahead_behind\]]($style) )",
        "hostname" => "[$ssh_symbol$hostname]($style) in ",
        "jobs" => "[$symbol$number]($style) ",
        "kubernetes" => r"[$symbol$context( \($namespace\))]($style) in ",
        "localip" => "[$localipv4]($style) ",
        "memory_usage" => "via $symbol[$ram( | $swap)]($style) ",
        "os" => "[$symbol]($style)",
        "package" => "is [$symbol$version]($style) ",
        "python" => r"via [${symbol}${pyenv_prefix}(${version} )(\($virtualenv\) )]($style)",
        "shell" => "[$indicator]($style) ",
        "shlvl" => "[$symbol$shlvl]($style) ",
        "status" => "[$symbol$status]($style) ",
        "sudo" => "[as $symbol]($style)",
        "terraform" => "via [$symbol$workspace]($style) ",
        "time" => "at [$time]($style) ",
        "username" => "[$user]($style) in ",
        "bun" | "dart" | "deno" | "golang" | "java" | "kotlin" | "lua" | "nodejs" | "php" | "ruby" | "rust" | "swift" | "zig" => "via [$symbol($version )]($style)",
        _ => return None,
    })
}

// ── Styles: "bold fg:#ff0000 bg:blue italic" ───────────────────────────────

#[derive(Clone, Default, PartialEq)]
pub struct Style {
    pub fg: Option<String>,
    pub bg: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub dimmed: bool,
    pub underline: bool,
}

pub fn parse_style(s: &str) -> Style {
    let mut st = Style::default();
    for w in s.split_whitespace() {
        let lw = w.to_lowercase();
        match lw.as_str() {
            "bold" => st.bold = true,
            "italic" => st.italic = true,
            "dimmed" => st.dimmed = true,
            "underline" => st.underline = true,
            "none" => {}
            _ => {
                if let Some(c) = lw.strip_prefix("bg:") {
                    st.bg = Some(c.to_string());
                } else if let Some(c) = lw.strip_prefix("fg:") {
                    st.fg = Some(c.to_string());
                } else {
                    st.fg = Some(lw);
                }
            }
        }
    }
    st
}

pub fn join_style(st: &Style) -> String {
    let mut v: Vec<String> = vec![];
    if st.bold {
        v.push("bold".into());
    }
    if st.italic {
        v.push("italic".into());
    }
    if st.dimmed {
        v.push("dimmed".into());
    }
    if st.underline {
        v.push("underline".into());
    }
    if let Some(f) = &st.fg {
        v.push(f.clone());
    }
    if let Some(b) = &st.bg {
        v.push(format!("bg:{b}"));
    }
    v.join(" ")
}

/// A literal format piece like `[╭─](bold green)` split into its text and style.
pub fn split_styled(t: &str) -> Option<(String, String)> {
    let t = t.trim_end();
    let rest = t.strip_prefix('[')?;
    let close = rest.find("](")?;
    let text = &rest[..close];
    let style = rest[close + 2..].strip_suffix(')')?;
    Some((text.to_string(), style.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn style_roundtrip() {
        let s = parse_style("bold fg:#a6e3a1 bg:surface0");
        assert!(s.bold);
        assert_eq!(s.fg.as_deref(), Some("#a6e3a1"));
        assert_eq!(join_style(&s), "bold #a6e3a1 bg:surface0");
    }
    #[test]
    fn colour_set_inside_a_layout_is_found() {
        let l = "via [x $version](green bold) ";
        assert_eq!(&l[layout_style(l).unwrap()], "green bold");
        assert_eq!(layout_style("[$user]($style) "), None);
        assert_eq!(layout_style("plain"), None);
    }
    #[test]
    fn words_in_layouts() {
        let w = |l: &str| words(l).into_iter().map(|w| (w.label, w.text)).collect::<Vec<_>>();
        let is = |l: &str, want: &[(&str, &str)]| assert_eq!(w(l), want.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>(), "{l}");
        is("via [$symbol$branch]($style)", &[(BEFORE, "via "), (AFTER, "")]);
        is("[$user]($style) in ", &[(BEFORE, ""), (AFTER, " in ")]);
        is("via [★ $version](green bold) ", &[(BEFORE, "via "), ("Symbol", "★ "), (AFTER, " ")]);
        is(r"[ran at $time\)]($style)", &[(BEFORE, "ran at "), (AFTER, "")]);
        is(r"via [$symbol($version \(OTP $otp_version\) )]($style)", &[(BEFORE, "via "), ("Text before otp version", " (OTP "), (AFTER, "")]);
        assert!(words("plain").is_empty());

        let l = "via [$symbol$branch]($style)";
        assert_eq!(set_word(l, 0, "on "), "on [$symbol$branch]($style)");
        assert_eq!(set_word(l, 0, ""), "[$symbol$branch]($style)");
        // Characters that mean something to Starship stay text, and read back as typed.
        let odd = set_word(l, 0, r"a$b[(\ ");
        assert!(odd.ends_with("[$symbol$branch]($style)") && words(&odd)[0].text == r"a$b[(\ ");
    }
    #[test]
    fn splitting_a_layout_loses_nothing() {
        for m in MODULES {
            if let Some(l) = default_layout(m.name) {
                let same = words(l).iter().fold(l.to_string(), |l, w| set_word(&l, w.slot, &w.text));
                assert_eq!(same, l, "{}", m.name);
            }
        }
    }
    #[test]
    fn styled_text() {
        assert_eq!(split_styled("[╭─](bold green)"), Some(("╭─".into(), "bold green".into())));
        assert_eq!(split_styled("plain"), None);
    }
}
