//! Spawning Windows Terminal tabs, editors and Explorer.
use crate::config::{Config, Project, Session};
use anyhow::{Context, Result, bail};
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn tab_script(p: &Project, command: &str) -> Result<std::path::PathBuf> {
    let mut body = format!(
        "Set-Location -LiteralPath {}\n$Host.UI.RawUI.WindowTitle = {}\n",
        ps_quote(&p.path),
        ps_quote(&format!("{} | {}", p.key, p.title))
    );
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
pub fn open_tabs(cfg: &Config, tabs: &[(&Project, &str)]) -> Result<usize> {
    let mut args: Vec<String> = vec!["-w".into(), cfg.terminal.window.clone()];
    let mut n = 0;
    for (p, cmd) in tabs {
        if n > 0 {
            args.push(";".into());
        }
        args.extend(["new-tab".into(), "--title".into(), format!("{} | {}", p.key, p.title)]);
        args.extend(["-d".into(), p.path.clone()]);
        if cmd.trim().is_empty() {
            args.push(cfg.terminal.shell.clone());
        } else {
            let script = tab_script(p, cmd)?;
            args.extend([cfg.terminal.shell.clone(), "-NoExit".into(), "-File".into(), script.display().to_string()]);
        }
        n += 1;
    }
    if n == 0 {
        bail!("nothing to open");
    }
    Command::new("wt").args(&args).creation_flags(CREATE_NO_WINDOW).spawn().context("starting Windows Terminal (wt.exe)")?;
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
    let n = open_tabs(cfg, &tabs)?;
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
