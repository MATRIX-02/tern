//! Spawning Windows Terminal tabs, editors and Explorer.
use crate::config::{Config, Project, Session};
use crate::live::SESSION_VAR;
use anyhow::{Context, Result, bail};
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn tab_script(p: &Project, session: Option<&str>, title: &str, command: &str) -> Result<std::path::PathBuf> {
    let mut body = format!(
        "Set-Location -LiteralPath {}\n$Host.UI.RawUI.WindowTitle = {}\n",
        ps_quote(&p.path),
        ps_quote(title)
    );
    if let Some(s) = session {
        body.push_str(&format!("$env:{SESSION_VAR} = {}\n", ps_quote(s)));
    }
    body.push_str(command);
    body.push('\n');
    let name = format!("tern-{}-{}.ps1", std::process::id(), nonce());
    let path = std::env::temp_dir().join(name);
    // UTF-8 with BOM so Windows PowerShell 5 also reads non-ASCII correctly.
    std::fs::write(&path, [&[0xEF, 0xBB, 0xBF][..], body.as_bytes()].concat())?;
    Ok(path)
}

fn nonce() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

/// Open tabs for (project, command) pairs in one `wt` invocation so they stay in order.
/// With a session name, every tab is titled `<session> · <project>` and the title is pinned
/// (`--suppressApplicationTitle`) so the shell or prompt can't overwrite it; the first tab is focused.
pub fn open_tabs(cfg: &Config, session: Option<&str>, tabs: &[(&Project, &str)]) -> Result<usize> {
    if crate::setup::find("wt").is_none() {
        bail!("Windows Terminal isn't installed");
    }
    let shell = cfg.terminal.shell.trim();
    if crate::setup::find(shell).is_none() {
        match shell.trim_end_matches(".exe") {
            "pwsh" => bail!("PowerShell 7 isn't installed"),
            _ => bail!("there's no program called {shell}. Change it under Shell, Terminal"),
        }
    }
    let mut args: Vec<String> = vec!["-w".into(), cfg.terminal.window.clone()];
    let mut n = 0;
    for (p, cmd) in tabs {
        if n > 0 {
            args.push(";".into());
        }
        let title = match session {
            Some(s) => format!("{s} · {}", p.title),
            None => format!("{} | {}", p.key, p.title),
        };
        args.extend(["new-tab".into(), "--title".into(), title.clone()]);
        if session.is_some() {
            args.push("--suppressApplicationTitle".into());
        }
        if let Some(id) = crate::setup::terminal_profile(shell) {
            args.extend(["-p".into(), id.into()]);
        }
        args.extend(["-d".into(), p.path.clone()]);
        if cmd.trim().is_empty() && session.is_none() {
            args.push(cfg.terminal.shell.clone());
        } else {
            let script = tab_script(p, session, &title, cmd)?;
            args.extend([cfg.terminal.shell.clone(), "-NoExit".into(), "-File".into(), script.display().to_string()]);
        }
        n += 1;
    }
    if n == 0 {
        bail!("nothing to open");
    }
    if session.is_some() && n > 1 {
        args.extend([";".into(), "focus-tab".into(), "-t".into(), "0".into()]);
    }
    Command::new("wt").args(&args).env_remove(SESSION_VAR).creation_flags(CREATE_NO_WINDOW).spawn().context("starting Windows Terminal (wt.exe)")?;
    Ok(n)
}

pub fn launch_session(cfg: &Config, s: &Session) -> Result<(usize, Vec<String>)> {
    let mut missing = vec![];
    let mut tabs = vec![];
    for t in &s.tabs {
        match cfg.project(&t.project) {
            Some(p) => tabs.push((p, t.command.as_str())),
            None => missing.push(t.project.clone()),
        }
    }
    let n = open_tabs(cfg, Some(&s.name), &tabs)?;
    Ok((n, missing))
}

pub fn open_editor(cfg: &Config, path: &str) -> Result<()> {
    // `code` is a .cmd shim, so go through cmd to resolve it from PATH.
    Command::new("cmd")
        .args(["/C", &cfg.terminal.editor, path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .with_context(|| format!("starting {}", cfg.terminal.editor))?;
    Ok(())
}

pub fn open_explorer(path: &str) -> Result<()> {
    Command::new("explorer").arg(path).spawn()?;
    Ok(())
}

pub fn run_hidden(program: &str, args: &[&str]) -> Command {
    let mut c = Command::new(program);
    c.args(args).creation_flags(CREATE_NO_WINDOW);
    c
}
