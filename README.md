# Tern

A control center for your shell. Tern holds your projects, multi-tab sessions, PowerShell behaviour and Starship prompt in one config, and generates the profile, so you never hand-edit `Microsoft.PowerShell_profile.ps1` again.

![Tern mark](assets/tern-128.png)

## Run it

Download `Tern-Setup.exe` from the [latest release](https://github.com/MATRIX-02/tern/releases/latest) and run it. It installs Tern for your Windows account, without needing an administrator, and adds it to the Start menu. To remove it, use Windows Settings → Apps. Your settings and PowerShell profile stay.

Tern isn't code-signed, so Windows may say it protected your PC. Choose **More info → Run anyway**.

To run Tern without installing it, download `tern.exe` instead, or build it yourself:

```powershell
D:\Tools\tern\target\release\tern.exe            # opens on your start page
D:\Tools\tern\target\release\tern.exe --page ports
D:\Tools\tern\target\release\tern.exe --palette   # straight into Ctrl K (bind to a shortcut hotkey)
D:\Tools\tern\target\release\tern.exe env session daily staging   # switch env files without opening the window
```

Rebuild with `cargo build --release`. Run the tests with `cargo test`.

Tern looks for a new release on GitHub when it starts and every hour after. When there is one, **Update Tern** appears at the foot of the sidebar with its notes; it installs only when you click, after checking the download against the checksum GitHub lists. Turn the check off under **About**. Versions up to 0.3.0 can't update themselves, so replace those by hand once.

To publish a release, commit your work and run `.\release.ps1 0.3.0`. It tests, builds, pushes and uploads `Tern-Setup.exe` and `tern.exe` from this PC; there is no CI. They are the same program: under the first name, it installs itself (`src/installer.rs`). In-app updates download `tern.exe`, so keep both names.

## First run

On a new PC, Tern opens on **Requirements**. It checks for Windows Terminal, PowerShell 7, Starship and a Nerd Font, installs what's missing with winget when you ask, then connects PowerShell and sets the font. You can skip any of it, and come back to it from the foot of the sidebar, which shows what's met and what's missing. With no Starship config yet, you start with a simple prompt that's already split into parts.

Tern imports your existing profile (projects, sessions, `STARSHIP_DISTRO`, suggestion style) and copies your `starship.toml`. Your current `$PROFILE` is not touched.

When you're ready, go to **Shell → Connect profile**. Tern backs up your profile to `~/.config/tern/backups/` and replaces it with a three-line hook:

```powershell
# >>> tern >>>
. 'C:\Users\you\.config\tern\profile.ps1'
# <<< tern <<<
```

To undo, copy the backup back over `$PROFILE`.

## What lives where

| File | Role |
| --- | --- |
| `~/.config/tern/tern.toml` | Source of truth: projects, sessions, shell options, appearance. Hand-editable. |
| `~/.config/tern/starship.toml` | Your prompt. Edited on the Prompt page; comments and layout are preserved. |
| `~/.config/tern/vault.bin` | Every project's env values, encrypted. `vault.bin.bak` is the save before it. |
| `~/.config/tern/backups/env/` | Env files Tern replaced, encrypted. The last 20 per project. |
| `~/.config/tern/profile.ps1` | Generated on every save. Don't edit it. |

## Pages

- **Sessions:** launch a set of Windows Terminal tabs in one click. Each tab has a dot that is green only when its own server is running; if something else has the port, it says what. `ss <name>` does the same in a terminal.
- **Projects:** `g <key>` targets, with git branch and stack. Open each one in a terminal tab, your editor or Explorer. Click one to change it.
- **Envs:** named setups such as `local` and `staging`, with each project's variables for each one. Projects are on the left, the selected one's variables on the right. See below.
- **Ports:** listening dev servers with the session they belong to. Stop one, or free a port by number.
- **Prompt:** drag the parts of your prompt into order, hide the ones you don't want, and click one to set its colour, symbol, options and the words around it, such as the `via` before a branch. The preview above runs the real `starship` binary. Colours and the raw TOML have their own views.
- **Shell:** four short sections. Commands (`g`, `ss`, `swenv`, `kill-port`, `act`, `predict`, `reload`, plus your own functions and aliases), Suggestions, Terminal, and Advanced for extra PowerShell and the generated profile.
- **Appearance:** theme (neutral Graphite and Porcelain, or a Catppuccin flavour), accent (or any colour), spacing, size, corner roundness, fonts, animations, optional Windows 11 Mica, and any single theme colour.

## Envs

Keep one set of variables per project per env, instead of commenting lines in and out.

1. On **Envs**, add `local` and `staging`. Pick a project, choose its env file as the starting point for `local`, and save. Only active lines are imported.
2. On the `staging` tab, start from `local` and change what differs. Variables only the other env has are listed under the table.
3. **Use staging** switches that one project. To switch several, pick an env on a session's card. Every project in the session switches at once. Launch applies it too. To pin one project to an env, edit the session and set it on that tab.

In a terminal:

| | |
| --- | --- |
| `ss daily staging` | Switch the session, then open its tabs |
| `swenv staging daily` | Switch a running session |
| `swenv staging` | Switch the project in this folder |
| `swenv staging -Project api` | Pick the project when a session has the same name |

- **Which file:** an existing `.env.local`, otherwise `.env`. New Node projects get `.env.local`. You can set another name on the Projects page.
- **Running servers:** Vite restarts by itself. For `uvicorn ... --reload`, Tern updates the modified time of the app module (such as `main.py`), because uvicorn doesn't watch `.env`. The file's contents don't change. Other servers need a manual restart.
- **Adding many at once:** choose **Add from**, then **Pasted lines** or **Another env file**. Tern reads:
  - `KEY=value` lines, with or without `export`, `set`, `ENV` or `$env:`
  - YAML: `KEY: value`, Kubernetes `name`/`value` lists, ConfigMaps and Secrets (decoded), and Docker Compose `environment`
  - JSON: an object of names and values, or a list of `name`/`value` pairs

  In a whole manifest, only its env sections are read. Values a manifest takes from elsewhere (`valueFrom`) aren't in it, so Tern lists those lines as unread.
- **Exporting one env:** open the **More** menu (the three dots) beside the project's name and choose **Export to an env file**. The file is plain text. To export every project's envs, encrypted, use **Backup**.
- **Changes made outside Tern:** Tern won't overwrite a file holding values it hasn't saved. You choose to save them or replace the file. **Restore previous file** brings back the last one it replaced.
- **What encryption covers:** the vault uses Windows DPAPI, so it can't be read if it's copied to another PC or Windows account, and that includes you after a reinstall. Export your envs to keep a copy that can. It doesn't protect against programs running as you. The live env file in a project is plain text, because your apps have to read it, so keep it in `.gitignore`.

## Back up or move to another PC

Use the **Backup** page, or Ctrl K. One `.tern` file holds all of Tern: sessions and projects, envs, prompt, shell and appearance. You can leave out any part.

- **With envs** the whole file is encrypted with a password you choose (Argon2id and XChaCha20-Poly1305), so unlike `vault.bin` it opens on any PC. Tern can't recover the password.
- **Without envs** it is plain text. Your commands are in it, so check them for secrets before you share it.
- **Importing** shows what's in the file first, and you choose the parts. Where both have the same thing, the file wins; anything only your Tern has stays. Projects are matched by key, then by folder, and keep their folder on this PC. You can undo it straight away, and the settings from before are kept in `~/.config/tern/backups/before-import.*`.

## Keys

| | |
| --- | --- |
| `Ctrl K` | Search: launch, open, switch env, free a port, go to a page |
| `Ctrl 1`–`Ctrl 9` | Switch pages |
| `Ctrl B` | Sidebar with names, or icons only |
| `Ctrl S` | Save now (Tern also autosaves). On Envs, saves the variables you're editing |

## The logo

The mark is generated by an algorithm called "Migratory Wake" (`brand/PHILOSOPHY.md`). The strokes are nested, asymmetric wing chevrons. Together they read as a tern in flight, a V-formation and the shell prompt `❯`. `brand/explorer.html` lets you explore seeds in a browser. To regenerate the icons, run:

```powershell
cargo run --bin logogen --features logo [seed]
```
