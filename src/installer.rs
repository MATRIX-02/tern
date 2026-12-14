//! Installing Tern for this Windows account, and removing it again.
//! The installer is Tern itself: the same program, named `Tern-Setup.exe`.
use crate::launch::run_hidden;
use crate::update::{CURRENT, RELEASES, beside, swap};
use anyhow::{Context, Result, ensure};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteTreeW, RegSetKeyValueW};

/// Everything an install puts on a PC. None of it needs an administrator.
struct Place {
    exe: PathBuf,
    shortcut: PathBuf,
    /// Under HKEY_CURRENT_USER. This is what lists Tern in Windows' installed apps.
    key: String,
}

impl Place {
    fn resolve() -> Result<Self> {
        Ok(Self {
            exe: dirs::data_local_dir().context("couldn't find your AppData folder")?.join(r"Programs\Tern\tern.exe"),
            shortcut: dirs::data_dir().context("couldn't find your Start menu")?.join(r"Microsoft\Windows\Start Menu\Programs\Tern.lnk"),
            key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Tern".into(),
        })
    }

    /// The version Windows lists, when Tern was installed this way.
    fn version(&self) -> Option<String> {
        crate::setup::reg_string(HKEY_CURRENT_USER, &self.key, "DisplayVersion")
    }
}

/// Whether this copy was downloaded as the installer. Browsers rename repeats to `Tern-Setup (1).exe`.
pub fn is_setup() -> bool {
    std::env::current_exe().is_ok_and(|e| named_setup(&e))
}

fn named_setup(exe: &Path) -> bool {
    exe.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().starts_with("tern-setup"))
}

// ── The two commands ──────────────────────────────────────────────────────────

/// `quiet` asks nothing, and doesn't open Tern afterwards.
pub fn setup(quiet: bool) -> i32 {
    finish(quiet, "Tern couldn't be installed", || {
        let place = Place::resolve()?;
        let question = match place.version() {
            Some(v) if v == CURRENT => format!("Tern {CURRENT} is already installed. Install it again?"),
            Some(v) => format!("Replace Tern {v} with {CURRENT}?\n\nYour settings stay as they are."),
            None => format!("Install Tern {CURRENT}?\n\nIt goes in {} and your Start menu. You can remove it later from Windows Settings.", folder(&place.exe).display()),
        };
        if !(quiet || ask("Tern Setup", &question)) || !wait_for_close(quiet)? {
            return Ok(());
        }
        install(&place, &std::env::current_exe()?)?;
        if !quiet {
            std::process::Command::new(&place.exe).spawn().context("Tern is installed, but couldn't be opened")?;
        }
        Ok(())
    })
}

pub fn uninstall(quiet: bool) -> i32 {
    finish(quiet, "Tern couldn't be removed", || {
        let place = Place::resolve()?;
        let question = "Remove Tern from this PC?\n\nYour settings and envs stay in .config\\tern in your user folder, and your PowerShell profile isn't changed.";
        if !(quiet || ask("Remove Tern", question)) || !wait_for_close(quiet)? {
            return Ok(());
        }
        remove(&place)
    })
}

/// After an in-app update, show the new version in Windows' installed apps too.
pub fn refresh() {
    let Ok(place) = Place::resolve() else { return };
    let here = std::env::current_exe().is_ok_and(|e| e == place.exe);
    if here && place.version().is_some_and(|v| v != CURRENT) {
        let _ = register(&place);
    }
}

fn finish(quiet: bool, title: &str, work: impl FnOnce() -> Result<()>) -> i32 {
    let Err(e) = work() else { return 0 };
    if !quiet {
        MessageDialog::new().set_level(MessageLevel::Error).set_title(title).set_description(format!("{e:#}.")).show();
    }
    1
}

fn ask(title: &str, text: &str) -> bool {
    MessageDialog::new().set_level(MessageLevel::Info).set_title(title).set_description(text).set_buttons(MessageButtons::OkCancel).show() == MessageDialogResult::Ok
}

/// False when the person gives up instead of closing Tern.
fn wait_for_close(quiet: bool) -> Result<bool> {
    while running() {
        ensure!(!quiet, "Tern is open");
        if !ask("Tern is open", "Close Tern, then choose OK to continue.") {
            return Ok(false);
        }
    }
    Ok(true)
}

fn running() -> bool {
    let Ok(mut sys) = sysinfo::System::new() else { return false };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    sys.processes().iter().any(|(pid, p)| pid.as_u32() != std::process::id() && p.name().eq_ignore_ascii_case("tern.exe"))
}

// ── Installing ────────────────────────────────────────────────────────────────

fn folder(exe: &Path) -> &Path {
    exe.parent().unwrap_or(exe)
}

fn install(place: &Place, from: &Path) -> Result<()> {
    let dir = folder(&place.exe);
    std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))?;
    let new = beside(&place.exe, "new");
    let copied = std::fs::read(from).and_then(|b| std::fs::write(&new, b)).with_context(|| format!("couldn't write to {}", dir.display())).and_then(|()| {
        if place.exe.exists() { swap(&place.exe, &new) } else { std::fs::rename(&new, &place.exe).context("couldn't put Tern in place") }
    });
    if copied.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    copied?;
    let _ = std::fs::remove_file(beside(&place.exe, "old"));
    // Registered before the shortcut, so that a failure there still leaves something Windows can remove.
    register(place)?;
    shortcut(place)
}

fn register(place: &Place) -> Result<()> {
    let exe = place.exe.display();
    let text = [
        ("DisplayName", "Tern".to_string()),
        ("DisplayVersion", CURRENT.into()),
        ("Publisher", "Tern".into()),
        ("DisplayIcon", exe.to_string()),
        ("InstallLocation", folder(&place.exe).display().to_string()),
        ("URLInfoAbout", RELEASES.into()),
        ("UninstallString", format!("\"{exe}\" uninstall")),
        ("QuietUninstallString", format!("\"{exe}\" uninstall --quiet")),
    ];
    for (name, value) in text {
        let bytes: Vec<u8> = wide(&value).iter().flat_map(|c| c.to_le_bytes()).collect();
        set(&place.key, name, REG_SZ, &bytes)?;
    }
    let kb = std::fs::metadata(&place.exe).map(|m| m.len() / 1024).unwrap_or(0) as u32;
    for (name, value) in [("EstimatedSize", kb), ("NoModify", 1), ("NoRepair", 1)] {
        set(&place.key, name, REG_DWORD, &value.to_le_bytes())?;
    }
    Ok(())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn set(key: &str, name: &str, kind: u32, data: &[u8]) -> Result<()> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: both names end in a zero, and the length given is that of `data`. The key is created if it's missing.
    let code = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), kind, data.as_ptr().cast(), data.len() as u32) };
    ensure!(code == 0, "couldn't add Tern to Windows' installed apps (error {code})");
    Ok(())
}

fn system32(program: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\{program}")
}

/// The paths travel as environment variables, so no character in them needs escaping.
fn shortcut(place: &Place) -> Result<()> {
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'; $s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:TERN_LNK); $s.TargetPath = $env:TERN_EXE; $s.WorkingDirectory = $env:USERPROFILE; $s.Description = 'A control center for your shell'; $s.Save()";
    let out = run_hidden(&system32(r"WindowsPowerShell\v1.0\powershell.exe"), &["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("TERN_LNK", &place.shortcut)
        .env("TERN_EXE", &place.exe)
        .output()
        .context("Tern is installed, but couldn't be added to the Start menu")?;
    ensure!(out.status.success() && place.shortcut.exists(), "Tern is installed in {}, but couldn't be added to the Start menu", folder(&place.exe).display());
    Ok(())
}

// ── Removing ──────────────────────────────────────────────────────────────────

fn remove(place: &Place) -> Result<()> {
    for what in ["old", "new"] {
        let _ = std::fs::remove_file(beside(&place.exe, what));
    }
    // Windows won't delete a running program, and that's usually this one. Let cmd do it once Tern has closed.
    if place.exe.exists() && std::fs::remove_file(&place.exe).is_err() {
        run_hidden(&system32("cmd.exe"), &[])
            .raw_arg(r#"/d /c "ping -n 3 127.0.0.1 >nul & del /f /q "%TERN_EXE%" & rmdir "%TERN_DIR%"""#)
            .env("TERN_EXE", &place.exe)
            .env("TERN_DIR", folder(&place.exe))
            .current_dir(system32(""))
            .spawn()
            .context("couldn't remove tern.exe")?;
    } else {
        // Only goes when it's empty, so anything else kept there is safe.
        let _ = std::fs::remove_dir(folder(&place.exe));
    }
    let _ = std::fs::remove_file(&place.shortcut);
    let key = wide(&place.key);
    // SAFETY: the name ends in a zero.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A place of its own, so tests never touch a real install.
    fn place(name: &str) -> (PathBuf, Place) {
        let id = format!("tern-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(&id);
        std::fs::create_dir_all(&dir).unwrap();
        let place = Place { exe: dir.join("it's 100% & here").join("tern.exe"), shortcut: dir.join("Tern.lnk"), key: format!(r"Software\{id}") };
        (dir, place)
    }

    #[test]
    fn knows_the_installer_by_its_name() {
        for (name, is) in [("Tern-Setup.exe", true), ("tern-setup (1).exe", true), ("tern.exe", false), ("tern.old.exe", false)] {
            assert_eq!(named_setup(Path::new(name)), is, "{name}");
        }
    }

    #[test]
    fn installs_replaces_and_removes() {
        let (dir, p) = place("install");
        let from = dir.join("Tern-Setup.exe");
        for body in ["one", "two"] {
            std::fs::write(&from, body).unwrap();
            install(&p, &from).unwrap();
            assert_eq!(std::fs::read_to_string(&p.exe).unwrap(), body);
        }
        assert!(p.shortcut.exists());
        assert_eq!(p.version().as_deref(), Some(CURRENT));
        assert_eq!(crate::setup::reg_string(HKEY_CURRENT_USER, &p.key, "UninstallString").unwrap(), format!("\"{}\" uninstall", p.exe.display()));
        assert_eq!(std::fs::read_dir(folder(&p.exe)).unwrap().count(), 1, "nothing left over");
        remove(&p).unwrap();
        assert!(!folder(&p.exe).exists() && !p.shortcut.exists() && p.version().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removes_itself_while_running() {
        let (dir, p) = place("remove");
        install(&p, Path::new(&system32("ping.exe"))).unwrap();
        let mut busy = run_hidden(&p.exe.display().to_string(), &["-n", "2", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        remove(&p).unwrap();
        assert!(p.exe.exists(), "still running, so it can't be gone yet");
        busy.wait().unwrap();
        for _ in 0..50 {
            if !folder(&p.exe).exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(!folder(&p.exe).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
