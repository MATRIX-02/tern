# Design

Mode: Operate. Tern sits next to a dark Windows Terminal and is used many times a day, usually for a few seconds at a time. It should disappear into the task.

## Direction

- **Thesis:** an instrument panel for the shell, not a settings dialog. Every surface shows live truth: real ports, real branches, the real prompt.
- **World:** a file-manager shell (after rustyfiles): frameless window, a tab-style title bar, an address bar with breadcrumbs, a grouped sidebar sitting on the window floor, and one inset content card with a hairline edge and a status bar. Default neutrals are Graphite (dark) and Porcelain (light), untinted greys; Catppuccin flavours remain. Hairlines are text colour at low alpha. Mica is opt-in. One accent is used only for primary actions, selection and focus. Green, yellow and red mean live, partial and failed.
- **Signature:** the live prompt in the status bar, bottom right. It shows the actual `starship` output for the selected project and stays dark even in Latte, because it is the terminal.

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
- Destructive actions confirm inline (Delete → Confirm delete). There are no modals except the command palette.
- Monospace is used only for data a user types or reads back exactly.
