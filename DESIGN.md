# Design

Mode: Operate. Tern sits next to a dark Windows Terminal and is used many times a day, usually for a few seconds at a time. It should disappear into the task.

## Direction

- **Thesis:** an instrument panel for the shell, not a settings dialog. Every surface shows live truth: real ports, real branches, the real prompt.
- **World:** a settings-app shell. One full-height sidebar (logo, search, seven pages, save state) sits on the window floor, and the page fills the rest to the window's edges. There is no title bar, tab, address bar, breadcrumb or status bar: the selected sidebar row and the page title already say where you are. A 36 px strip above the page drags the window and holds the caption buttons; scrolled content fades out under it. Collapsed (Ctrl B), the sidebar keeps its icons, so no page is ever more than one click away. Default neutrals are Graphite (dark) and Porcelain (light), untinted greys; Catppuccin flavours remain. Hairlines are text colour at low alpha. Mica is opt-in. One accent is used only for primary actions, selection and focus. Green, yellow and red mean live, partial and failed.
- **Signature:** the live prompt on the Prompt page. It shows the actual `starship` output for the selected project, stays in view while you edit, and stays dark even in a light theme, because it is the terminal.

## Tokens (in code: `src/theme.rs`, `src/kit.rs`)

| Token | Value |
| --- | --- |
| Control radius | user setting, default 6 px |
| Panel radius | control radius + 7 (concentric with 14 px padding) |
| Row height | 28 / 32 / 36 px (compact / comfortable / spacious) |
| Type | Segoe UI 14 body, Segoe UI Semibold 22 headings and 15 titles, 12 caps labels; Cascadia Code 13 for keys, paths, commands and ports; Hack Nerd Font for prompt rendering only |
| Motion | 120–180 ms ease-out; press scale 0.96; toast enter 180 ms, exit fades over 400 ms; the prompt cursor blink is the only ambient motion, and it turns off with Animations |
| Icons | Phosphor Regular, a single set |

## Rules

- Elevation is drawn as fill steps (crust → base → mantle → surface0), not borders. Borders appear only for focus and selection.
- Destructive actions confirm inline (Delete → Confirm delete). There are no modals except the command palette. The confirm button never appears where the first click landed.
- Monospace is used only for data a user types or reads back exactly.

## Page shapes

- **Work pages** (Sessions, Projects, Envs, Ports) use up to 1180 px.
- **Settings pages** (Shell, Appearance) are one column, 720 px at most: named groups (`kit::group`) of rows (`kit::row`), title and help on the left, control on the right edge. A switch row flips wherever you click it. When a page would need more than about three groups, split it into named sections.
- **Envs** fills the height too: projects on the left, one project's variables on the right, each scrolling on its own. Env tabs sit above the variables, with a dot on the one in the project's file. Edits wait for Save, because saving can rewrite a live file; the save bar appears only when there is something to save, and asks before a click leaves unsaved changes behind.
- **Export and import** cover all of Tern, so they live on their own page, Backup, and not on any one feature's. Each opens as one settings column and closes back to it.
- **The prompt editor** fills the height. The preview and toolbar never scroll; the list of parts and the selected part's settings scroll separately. Parts are dragged into order, stay under the pointer at the point they were grabbed, and the rest glide out of the way (160 ms, interruptible). Move up and Move down do the same without dragging.
- Show the common settings first and put raw formats, unlisted options and generated files under More options or Advanced.
- When something Tern needs is missing, say so where it matters, with a button that leads to Requirements. Nothing is installed without a click.
- A control edits what is really in effect. If a prompt part's colour is written into its layout, the swatches change it there; unset options show Starship's own default.
