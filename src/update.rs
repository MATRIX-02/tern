//! New versions: asking GitHub about the latest release, and putting it in place of this one.
use crate::launch::run_hidden;
use anyhow::{Context, Result, bail, ensure};
use eframe::egui;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const REPO: &str = "https://github.com/MATRIX-02/tern";
pub const RELEASES: &str = "https://github.com/MATRIX-02/tern/releases";
const LATEST: &str = "https://api.github.com/repos/MATRIX-02/tern/releases/latest";
const FILE: &str = "tern.exe";

#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub size: u64,
    url: String,
    sha256: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    /// Percent downloaded.
    Installing(u8),
    /// The new version is on disk, and opens the next time Tern starts.
    Ready,
}

#[derive(Clone, Default)]
pub struct State {
    pub phase: Phase,
    /// The latest release, when it's newer than this one.
    pub release: Option<Release>,
    pub error: Option<String>,
    pub checked: bool,
}

#[derive(Clone, Default)]
pub struct Updater(Arc<Mutex<State>>);

impl Updater {
    pub fn state(&self) -> State {
        self.0.lock().unwrap().clone()
    }

    fn set(&self, ctx: &egui::Context, f: impl FnOnce(&mut State)) {
        f(&mut self.0.lock().unwrap());
        ctx.request_repaint();
    }

    /// Move out of Idle, unless something is already going on.
    fn begin(&self, phase: Phase) -> bool {
        let mut s = self.0.lock().unwrap();
        let free = s.phase == Phase::Idle;
        if free {
            (s.phase, s.error) = (phase, None);
        }
        free
    }

    /// `quiet` checks run by themselves, so being offline isn't reported.
    pub fn check(&self, ctx: &egui::Context, quiet: bool) {
        if !self.begin(Phase::Checking) {
            return;
        }
        let (me, ctx) = (self.clone(), ctx.clone());
        std::thread::spawn(move || {
            let found = latest();
            me.set(&ctx, |s| {
                s.phase = Phase::Idle;
                match found {
                    Ok(r) => (s.release, s.checked) = (r, true),
                    Err(e) if !quiet => s.error = Some(format!("{e:#}")),
                    Err(_) => {}
                }
            });
        });
    }

    pub fn install(&self, ctx: &egui::Context) {
        let Some(release) = self.state().release else { return };
        if !self.begin(Phase::Installing(0)) {
            return;
        }
        let (me, ctx) = (self.clone(), ctx.clone());
        std::thread::spawn(move || {
            let done = exe().and_then(|exe| install(&release, &exe, |p| me.set(&ctx, |s| s.phase = Phase::Installing(p))));
            me.set(&ctx, |s| match done {
                Ok(()) => s.phase = Phase::Ready,
                Err(e) => (s.phase, s.error) = (Phase::Idle, Some(format!("{e:#}"))),
            });
        });
    }
}

// ── Asking GitHub ─────────────────────────────────────────────────────────────

/// Windows has come with curl since 2018. Named in full, so nothing else on PATH can stand in for it.
fn curl(args: &[&str]) -> std::process::Command {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mut c = run_hidden(&format!(r"{root}\System32\curl.exe"), &["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15", "--user-agent", "Tern"]);
    c.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    c
}

fn curl_error(code: Option<i32>, stderr: &[u8]) -> String {
    match code {
        Some(5..=7 | 28) => "Couldn't reach GitHub. Check your connection and try again".into(),
        _ => format!("Couldn't reach GitHub: {}", String::from_utf8_lossy(stderr).trim()),
    }
}

fn latest() -> Result<Option<Release>> {
    let out = curl(&["--max-time", "30", "--header", "Accept: application/vnd.github+json", LATEST]).output().context("couldn't run curl")?;
    if !out.status.success() {
        bail!(curl_error(out.status.code(), &out.stderr));
    }
    newer(&out.stdout, CURRENT)
}

fn parts(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim_start_matches('v').split('.').map(|x| x.parse().ok());
    let p = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(p)
}

/// The release GitHub described, if it's newer than `current` and has a file to install.
fn newer(json: &[u8], current: &str) -> Result<Option<Release>> {
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        size: u64,
        digest: Option<String>,
        browser_download_url: String,
    }
    #[derive(Deserialize)]
    struct Latest {
        tag_name: String,
        body: Option<String>,
        assets: Vec<Asset>,
    }
    let l: Latest = serde_json::from_slice(json).context("couldn't read GitHub's answer")?;
    let (Some(new), Some(old)) = (parts(&l.tag_name), parts(current)) else { return Ok(None) };
    let Some(a) = l.assets.into_iter().find(|a| a.name == FILE).filter(|_| new > old) else { return Ok(None) };
    ensure!(a.browser_download_url.starts_with(&format!("{RELEASES}/download/")), "the new version isn't where it should be");
    let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).context("the new version has no checksum")?.to_lowercase();
    Ok(Some(Release { version: new.map(|n| n.to_string()).join("."), notes: l.body.unwrap_or_default(), size: a.size, url: a.browser_download_url, sha256 }))
}

// ── Putting it in place ───────────────────────────────────────────────────────

fn exe() -> Result<PathBuf> {
    std::env::current_exe().context("couldn't find where Tern is installed")
}

/// Next to Tern, so that moving it into place can't fail halfway across drives.
pub fn beside(exe: &Path, what: &str) -> PathBuf {
    exe.with_extension(format!("{what}.exe"))
}

fn install(r: &Release, exe: &Path, progress: impl Fn(u8)) -> Result<()> {
    let new = beside(exe, "new");
    let done = download(r, &new, progress).and_then(|()| swap(exe, &new));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

fn download(r: &Release, to: &Path, progress: impl Fn(u8)) -> Result<()> {
    std::fs::write(to, b"").with_context(|| format!("Tern can't write to its own folder, {}. Download the new version from GitHub instead", to.parent().unwrap_or(to).display()))?;
    // Give up on a stalled connection, not on a slow one.
    let mut job = curl(&["--speed-limit", "1", "--speed-time", "30", "--output"]).arg(to).arg(&r.url).spawn().context("couldn't run curl")?;
    while job.try_wait()?.is_none() {
        let have = std::fs::metadata(to).map(|m| m.len()).unwrap_or(0);
        progress((have * 100 / r.size.max(1)).min(99) as u8);
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let out = job.wait_with_output()?;
    if !out.status.success() {
        bail!(curl_error(out.status.code(), &out.stderr));
    }
    ensure!(sha256(&std::fs::read(to)?) == r.sha256, "The download doesn't match the release, so it wasn't installed. Try again");
    Ok(())
}

fn sha256(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Windows won't overwrite a running program, but it will rename one.
pub fn swap(exe: &Path, new: &Path) -> Result<()> {
    let old = beside(exe, "old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).context("couldn't move the current version aside. Close any other Tern windows and try again")?;
    if let Err(e) = std::fs::rename(new, exe) {
        std::fs::rename(&old, exe).with_context(|| format!("couldn't put the new version in place. Your copy is at {}", old.display()))?;
        return Err(e).context("couldn't put the new version in place");
    }
    Ok(())
}

/// Remove the version an update replaced. It may still be closing, so keep trying for a little.
pub fn clean_up() {
    let Ok(old) = exe().map(|e| beside(&e, "old")) else { return };
    if old.exists() {
        std::thread::spawn(move || {
            for _ in 0..20 {
                if std::fs::remove_file(&old).is_ok() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        });
    }
}

pub fn start_new() -> Result<()> {
    std::process::Command::new(exe()?).spawn().context("couldn't start the new version")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, asset: &str, url: &str, digest: &str) -> Vec<u8> {
        format!(r#"{{"tag_name":"{tag}","body":null,"assets":[{{"name":"{asset}","size":3,"digest":{digest},"browser_download_url":"{url}"}}]}}"#).into_bytes()
    }

    #[test]
    fn offers_only_newer_releases_that_can_be_checked() {
        let url = format!("{RELEASES}/download/v0.10.0/tern.exe");
        let a = |tag: &str| answer(tag, "tern.exe", &url, r#""sha256:AB""#);
        let r = newer(&a("v0.10.0"), "0.9.3").unwrap().unwrap();
        assert_eq!((r.version.as_str(), r.sha256.as_str()), ("0.10.0", "ab"));
        for (tag, current) in [("v0.3.0", "0.3.0"), ("v0.3.0", "0.4.0"), ("nightly", "0.3.0"), ("v1.0.0-beta", "0.3.0")] {
            assert_eq!(newer(&a(tag), current).unwrap(), None, "{tag}");
        }
        assert_eq!(newer(&answer("v9.0.0", "source.zip", &url, "null"), "0.3.0").unwrap(), None);
        assert!(newer(&answer("v9.0.0", "tern.exe", &url, "null"), "0.3.0").is_err(), "no checksum");
        assert!(newer(&answer("v9.0.0", "tern.exe", "https://example.com/tern.exe", r#""sha256:ab""#), "0.3.0").is_err(), "wrong place");
        assert!(newer(b"<html>", "0.3.0").is_err());
    }

    #[test]
    fn swaps_files_and_puts_the_old_one_back_on_failure() {
        let dir = std::env::temp_dir().join(format!("tern-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("tern.exe");
        let new = beside(&exe, "new");
        std::fs::write(&exe, "1").unwrap();
        std::fs::write(&new, "2").unwrap();
        swap(&exe, &new).unwrap();
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        assert!(read(&exe) == "2" && read(&beside(&exe, "old")) == "1" && !new.exists());
        assert!(swap(&exe, &new).is_err(), "nothing to put in place");
        assert_eq!(read(&exe), "2");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn checksums_match_the_standard() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
