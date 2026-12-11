use crate::config::{Appearance, Config, Density, Paths, write_atomic};
use crate::kit;
use crate::live::Live;
use crate::prompt::{AnsiColor, Preview, Prompt, Sgr};
use crate::theme::{self, Metrics, Palette, mix};
use crate::{generate, launch};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Key, Layout, Margin, RichText, Sense,
    Stroke, TextFormat, Ui, text::LayoutJob, vec2,
};
use egui_phosphor::regular as ic;
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Sessions,
    Projects,
    Ports,
    Prompt,
    Shell,
    Appearance,
}
impl Page {
    pub const ALL: [Page; 6] = [Page::Sessions, Page::Projects, Page::Ports, Page::Prompt, Page::Shell, Page::Appearance];
    pub fn label(self) -> &'static str {
        match self {
            Page::Sessions => "Sessions",
            Page::Projects => "Projects",
            Page::Ports => "Ports",
            Page::Prompt => "Prompt",
            Page::Shell => "Shell",
            Page::Appearance => "Appearance",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Page::Sessions => ic::ROCKET_LAUNCH,
            Page::Projects => ic::FOLDER_SIMPLE,
            Page::Ports => ic::PLUGS,
            Page::Prompt => ic::TERMINAL,
            Page::Shell => ic::GEAR,
            Page::Appearance => ic::PAINT_BRUSH,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Page::Sessions => "sessions",
            Page::Projects => "projects",
            Page::Ports => "ports",
            Page::Prompt => "prompt",
            Page::Shell => "shell",
            Page::Appearance => "appearance",
        }
    }
    pub fn from_key(k: &str) -> Page {
        Page::ALL.into_iter().find(|p| p.key() == k).unwrap_or(Page::Sessions)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum ToastKind {
    Ok,
    Err,
    Info,
}
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub born: Instant,
}

#[derive(Clone, Copy, PartialEq)]
pub enum PromptTab {
    Modules,
    Palette,
    Toml,
}

#[derive(Clone)]
enum Action {
    Go(Page),
    Launch(usize),
    Terminal(String),
    Editor(String),
    Explorer(String),
    Kill(u32, u16),
}

pub struct App {
    pub paths: Paths,
    pub cfg: Config,
    saved_cfg: Config,
    pub prompt: Prompt,
    saved_prompt: String,
    pub prompt_raw: String,
    pub prompt_raw_error: Option<String>,
    pub page: Page,
    pub pal: Palette,
    applied: Option<Appearance>,
    pub font_index: BTreeMap<String, PathBuf>,
    pub live: Live,
    pub preview: Preview,
    pub preview_project: String,
    pub preview_ok: bool,
    preview_sig: String,
    preview_changed: Option<Instant>,
    pub toasts: Vec<Toast>,
    dirty_since: Option<Instant>,
    pub saved_at: Option<Instant>,
    pub save_error: Option<String>,
    logo: Option<egui::TextureHandle>,
    palette_open: bool,
    palette_query: String,
    palette_sel: usize,
    // page-local state
    pub open_session: Option<usize>,
    pub editing_session: Option<usize>,
    pub confirm_delete: Option<String>,
    pub editing_project: Option<usize>,
    pub project_filter: String,
    pub port_filter: String,
    pub dev_only: bool,
    pub confirm_kill: Option<u32>,
    pub free_port: String,
    pub sel_module: Option<String>,
    pub prompt_tab: PromptTab,
    pub new_option: String,
    pub new_module: String,
    pub confirm_profile: bool,
    pub show_generated: bool,
    pub first_run_note: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let paths = Paths::resolve();
        let mut first_run_note = None;
        let cfg = if paths.config.exists() {
            match Config::load(&paths.config) {
                Ok(c) => c,
                Err(e) => {
                    first_run_note = Some(format!("{e:#}. Using defaults; fix the file or save to overwrite it."));
                    Config::default()
                }
            }
        } else if let Ok(text) = std::fs::read_to_string(&paths.user_profile) {
            let c = crate::config::import_profile(&text);
            first_run_note = Some(format!(
                "Imported {} projects and {} sessions from your PowerShell profile.",
                c.projects.len(),
                c.sessions.len()
            ));
            c
        } else {
            Config::default()
        };

        let prompt_text = std::fs::read_to_string(&paths.starship).ok().or_else(|| {
            let src = std::env::var("STARSHIP_CONFIG")
                .ok()
                .map(PathBuf::from)
                .filter(|p| p.exists() && *p != paths.starship)
                .or_else(|| dirs::home_dir().map(|h| h.join(".config").join("starship.toml")).filter(|p| p.exists()));
            src.and_then(|p| std::fs::read_to_string(p).ok())
        });
        let prompt_text = prompt_text.unwrap_or_else(|| "add_newline = false\nformat = \"$all\"\n".into());
        let prompt = Prompt::from_str(&prompt_text);

        let live = Live::start(cc.egui_ctx.clone());
        // `tern --page ports` opens a specific page (handy for shortcuts and pinned taskbar jump lists).
        let args: Vec<String> = std::env::args().collect();
        let page = match args.iter().position(|a| a == "--page").and_then(|i| args.get(i + 1)) {
            Some(k) => Page::from_key(k),
            None => Page::from_key(&cfg.appearance.start_page),
        };
        let pal = Palette::new(cfg.appearance.flavour, &cfg.appearance.accent, &cfg.appearance.overrides);
        let preview_project = cfg.projects.first().map(|p| p.key.clone()).unwrap_or_default();

        let logo = image::load_from_memory(include_bytes!("../assets/tern-128.png")).ok().map(|img| {
            let img = img.to_rgba8();
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
            cc.egui_ctx.load_texture("tern-logo", ci, egui::TextureOptions::LINEAR)
        });

        let mut app = Self {
            saved_cfg: cfg.clone(),
            saved_prompt: String::new(), // force first save so generated files exist
            prompt_raw: prompt.text(),
            prompt_raw_error: prompt.parse_error.clone(),
            cfg,
            prompt,
            paths,
            page,
            pal,
            applied: None,
            font_index: scan_fonts(),
            live,
            preview: Preview::default(),
            preview_project,
            preview_ok: true,
            preview_sig: String::new(),
            preview_changed: Some(Instant::now()),
            toasts: vec![],
            dirty_since: Some(Instant::now() - Duration::from_secs(5)),
            saved_at: None,
            save_error: None,
            logo,
            palette_open: false,
            palette_query: String::new(),
            palette_sel: 0,
            open_session: None,
            editing_session: None,
            confirm_delete: None,
            editing_project: None,
            project_filter: String::new(),
            port_filter: String::new(),
            dev_only: true,
            confirm_kill: None,
            free_port: String::new(),
            sel_module: None,
            prompt_tab: PromptTab::Modules,
            new_option: String::new(),
            new_module: String::new(),
            confirm_profile: false,
            show_generated: false,
            first_run_note,
        };
        if let Some(n) = app.first_run_note.clone() {
            app.toast(ToastKind::Info, n);
        }
        app.apply_look(&cc.egui_ctx);
        if args.iter().any(|a| a == "--palette") {
            app.open_palette();
        }
        app
    }

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toasts.push(Toast { text: text.into(), kind, born: Instant::now() });
    }

    pub fn mark_prompt_dirty(&mut self) {
        self.prompt_raw = self.prompt.text();
        self.prompt_raw_error = None;
    }

    /// Prompt surfaces imitate the terminal, which is dark even when Tern is light.
    pub fn term_palette(&self) -> Palette {
        if self.pal.dark { self.pal.clone() } else { Palette::new(theme::Flavour::Mocha, "mauve", &Default::default()) }
    }

    pub fn metrics(&self) -> Metrics {
        let (row_h, gap) = match self.cfg.appearance.density {
            Density::Compact => (28.0, 6.0),
            Density::Comfortable => (32.0, 8.0),
            Density::Spacious => (36.0, 10.0),
        };
        Metrics { radius: self.cfg.appearance.radius, row_h, gap, pad: 14 }
    }

    fn apply_look(&mut self, ctx: &egui::Context) {
        let a = &self.cfg.appearance;
        if self.applied.as_ref() == Some(a) {
            return;
        }
        let fonts_changed = self
            .applied
            .as_ref()
            .map(|o| o.ui_font != a.ui_font || o.mono_font != a.mono_font || o.prompt_font != a.prompt_font)
            .unwrap_or(true);
        if fonts_changed {
            ctx.set_fonts(build_fonts(&self.font_index, a));
        }
        self.pal = Palette::new(a.flavour, &a.accent, &a.overrides);
        theme::apply(ctx, &self.pal, self.metrics(), a.motion);
        ctx.set_zoom_factor(a.scale.clamp(0.7, 2.0));
        self.applied = Some(a.clone());
    }

    fn autosave(&mut self) {
        let prompt_text = self.prompt.text();
        let changed = self.cfg != self.saved_cfg || prompt_text != self.saved_prompt;
        if changed && self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
        if !changed {
            self.dirty_since = None;
            return;
        }
        if self.dirty_since.map(|t| t.elapsed() > Duration::from_millis(700)).unwrap_or(false) {
            self.save_now();
        }
    }

    pub fn save_now(&mut self) {
        let prompt_text = self.prompt.text();
        let res = (|| -> anyhow::Result<()> {
            self.cfg.save(&self.paths.config)?;
            write_atomic(&self.paths.starship, &prompt_text)?;
            write_atomic(&self.paths.profile_out, &generate::profile(&self.cfg, &self.paths))?;
            Ok(())
        })();
        match res {
            Ok(()) => {
                self.saved_cfg = self.cfg.clone();
                self.saved_prompt = prompt_text;
                self.saved_at = Some(Instant::now());
                self.save_error = None;
            }
            Err(e) => {
                let msg = format!("Couldn't save: {e:#}");
                if self.save_error.as_deref() != Some(&msg) {
                    self.toast(ToastKind::Err, msg.clone());
                }
                self.save_error = Some(msg);
            }
        }
        self.dirty_since = None;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty_since.is_some()
    }

    pub fn profile_connected(&self) -> bool {
        std::fs::read_to_string(&self.paths.user_profile).map(|t| t.contains(generate::HOOK_MARKER)).unwrap_or(false)
    }

    pub fn launch_session(&mut self, i: usize) {
        let Some(s) = self.cfg.sessions.get(i).cloned() else { return };
        match launch::launch_session(&self.cfg, &s) {
            Ok((n, missing)) => {
                let mut msg = format!("Opened {n} tab{} for “{}”.", if n == 1 { "" } else { "s" }, s.name);
                if !missing.is_empty() {
                    msg.push_str(&format!(" Skipped unknown project: {}.", missing.join(", ")));
                }
                self.toast(if missing.is_empty() { ToastKind::Ok } else { ToastKind::Info }, msg);
                self.live.refresh();
            }
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't launch “{}”: {e:#}", s.name)),
        }
    }

    pub fn open_terminal(&mut self, key: &str) {
        let Some(p) = self.cfg.project(key).cloned() else { return };
        match launch::open_tabs(&self.cfg, &[(&p, "")]) {
            Ok(_) => self.toast(ToastKind::Ok, format!("Opened a tab in {}.", p.title)),
            Err(e) => self.toast(ToastKind::Err, format!("Couldn't open a terminal: {e:#}")),
        }
    }
    pub fn open_editor(&mut self, key: &str) {
        let Some(p) = self.cfg.project(key).cloned() else { return };
        if let Err(e) = launch::open_editor(&self.cfg, &p.path) {
            self.toast(ToastKind::Err, format!("Couldn't open the editor: {e:#}"));
        }
    }
    pub fn open_explorer(&mut self, key: &str) {
        let Some(p) = self.cfg.project(key).cloned() else { return };
        if let Err(e) = launch::open_explorer(&p.path) {
            self.toast(ToastKind::Err, format!("Couldn't open Explorer: {e:#}"));
        }
    }
    pub fn kill(&mut self, pid: u32, port: u16) {
        match self.live.kill(pid) {
            Ok(()) => self.toast(ToastKind::Ok, format!("Stopped PID {pid}. Port {port} is free.")),
            Err(e) => self.toast(ToastKind::Err, e),
        }
        self.confirm_kill = None;
    }

    // ── Chrome ────────────────────────────────────────────────────────────────

    fn rail(&mut self, ui: &mut Ui) {
        let pal = self.pal.clone();
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(t) = &self.logo {
                ui.add(egui::Image::new(t).fit_to_exact_size(vec2(30.0, 30.0)).corner_radius(CornerRadius::same(7)));
            }
            ui.add_space(2.0);
            ui.label(RichText::new("Tern").size(19.0).family(FontFamily::Name("semibold".into())).color(pal.text()));
        });
        ui.add_space(22.0);
        for (i, p) in Page::ALL.into_iter().enumerate() {
            let selected = self.page == p;
            let h = 36.0;
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
            let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || selected, 0.12);
            let bg = if selected { pal.surface0() } else { pal.surface0().gamma_multiply(0.55 * t) };
            ui.painter().rect_filled(rect, kit::radius(ui), bg);
            let fg = if selected { pal.text() } else { mix(pal.sub(), pal.text(), t) };
            let icon_col = if selected { pal.accent } else { fg };
            ui.painter().text(rect.left_center() + vec2(14.0, 0.0), egui::Align2::LEFT_CENTER, p.icon(), FontId::proportional(17.0), icon_col);
            ui.painter().text(rect.left_center() + vec2(42.0, 0.0), egui::Align2::LEFT_CENTER, p.label(), FontId::proportional(14.0), fg);
            ui.painter().text(
                rect.right_center() - vec2(12.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                format!("Ctrl {}", i + 1),
                FontId::monospace(11.0),
                pal.faint().gamma_multiply(t),
            );
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.page = p;
            }
            ui.add_space(2.0);
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(14.0);
            // Save state
            let (txt, col) = if let Some(e) = &self.save_error {
                (format!("{}  Not saved", ic::WARNING), pal.err()).also_tip(ui, e)
            } else if self.is_dirty() {
                (format!("{}  Saving…", ic::CIRCLE), pal.warn())
            } else {
                (format!("{}  Saved", ic::CHECK), pal.sub())
            };
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(txt).small().color(col));
            });
            ui.add_space(6.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
            ui.painter().rect_filled(rect, kit::radius(ui), mix(pal.mantle(), pal.surface0(), 0.5 + 0.5 * t));
            ui.painter().text(rect.left_center() + vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, format!("{}  Search", ic::MAGNIFYING_GLASS), FontId::proportional(13.0), pal.sub());
            ui.painter().text(rect.right_center() - vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, "Ctrl K", FontId::monospace(11.0), pal.faint());
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.open_palette();
            }
        });
    }

    fn prompt_strip(&mut self, ui: &mut Ui) {
        let pal = self.pal.clone();
        let term = self.term_palette();
        let st = self.preview.state.lock().unwrap();
        let result = st.result.clone();
        drop(st);
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            kit::label_caps(ui, &term, "PROMPT");
            ui.add_space(6.0);
            match result {
                Some(Ok(spans)) => {
                    // The strip shows the first line only; the Prompt page shows both.
                    let first: Vec<(String, Sgr)> = first_line(&spans);
                    let mut job = layout_ansi(&first, &term, 13.5);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
                    let r = ui.add(egui::Label::new(job).sense(Sense::click()));
                    if r.on_hover_text("Edit your prompt").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.page = Page::Prompt;
                    }
                }
                Some(Err(e)) => {
                    ui.add(egui::Label::new(RichText::new(format!("{}  {e}", ic::WARNING)).small().color(pal.err())).truncate());
                }
                None => {
                    ui.label(RichText::new("Rendering…").small().color(pal.faint()));
                }
            }
        });
    }

    fn update_preview(&mut self, ctx: &egui::Context) {
        let cwd = self.cfg.project(&self.preview_project).map(|p| p.path.clone()).unwrap_or_default();
        let toml = self.prompt.text();
        let sig = format!("{cwd}\u{0}{}\u{0}{toml}", self.preview_ok);
        if sig != self.preview_sig {
            self.preview_sig = sig;
            self.preview_changed = Some(Instant::now());
        }
        if let Some(t) = self.preview_changed {
            if t.elapsed() > Duration::from_millis(220) {
                self.preview_changed = None;
                self.preview.request(ctx, toml, cwd, self.preview_ok);
            } else {
                ctx.request_repaint_after(Duration::from_millis(230));
            }
        }
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let pal = self.pal.clone();
        self.toasts.retain(|t| t.born.elapsed() < Duration::from_millis(5200));
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(32));
        let n = self.toasts.len();
        egui::Area::new(egui::Id::new("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-20.0, -64.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                for (i, t) in self.toasts.iter().enumerate().skip(n.saturating_sub(4)) {
                    let age = t.born.elapsed().as_secs_f32();
                    // Enter: 180ms ease-out from 8px below; exit: fade over the last 400ms.
                    let enter = if self.cfg.appearance.motion { ease_out((age / 0.18).min(1.0)) } else { 1.0 };
                    let exit = ((5.2 - age) / 0.4).clamp(0.0, 1.0);
                    let alpha = enter * exit;
                    let (icon, col) = match t.kind {
                        ToastKind::Ok => (ic::CHECK, pal.ok()),
                        ToastKind::Err => (ic::WARNING, pal.err()),
                        ToastKind::Info => (ic::INFO, pal.get("blue")),
                    };
                    ui.add_space((1.0 - enter) * 8.0);
                    egui::Frame::new()
                        .fill(pal.surface0().gamma_multiply(alpha))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 10))
                        .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha((90.0 * alpha) as u8) })
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(icon).size(15.0).color(col.gamma_multiply(alpha)));
                                ui.label(RichText::new(&t.text).color(pal.text().gamma_multiply(alpha)));
                            });
                        });
                    if i + 1 < n {
                        ui.add_space(8.0);
                    }
                }
            });
    }

    // ── Command palette ───────────────────────────────────────────────────────

    fn open_palette(&mut self) {
        self.palette_open = true;
        self.palette_query.clear();
        self.palette_sel = 0;
    }

    fn palette_items(&self) -> Vec<(String, String, &'static str, Action)> {
        let mut v = vec![];
        for (i, s) in self.cfg.sessions.iter().enumerate() {
            v.push((format!("Launch {}", s.name), format!("{} tabs", s.tabs.len()), ic::ROCKET_LAUNCH, Action::Launch(i)));
        }
        for p in &self.cfg.projects {
            v.push((format!("Terminal in {}", p.title), p.key.clone(), ic::TERMINAL_WINDOW, Action::Terminal(p.key.clone())));
            v.push((format!("Open {} in editor", p.title), p.key.clone(), ic::CODE, Action::Editor(p.key.clone())));
            v.push((format!("Reveal {} in Explorer", p.title), p.key.clone(), ic::FOLDER_OPEN, Action::Explorer(p.key.clone())));
        }
        let snap = self.live.snap.lock().unwrap();
        for l in &snap.listeners {
            v.push((format!("Free port {}", l.port), format!("stop {} ({})", l.process, l.pid), ic::PROHIBIT, Action::Kill(l.pid, l.port)));
        }
        drop(snap);
        for p in Page::ALL {
            v.push((format!("Go to {}", p.label()), String::new(), p.icon(), Action::Go(p)));
        }
        v
    }

    fn palette_ui(&mut self, ctx: &egui::Context) {
        if !self.palette_open {
            return;
        }
        let pal = self.pal.clone();
        let items = self.palette_items();
        let matcher = SkimMatcherV2::default();
        let mut hits: Vec<(i64, usize)> = items
            .iter()
            .enumerate()
            .filter_map(|(i, (label, hint, _, _))| {
                if self.palette_query.is_empty() {
                    return Some((0, i));
                }
                matcher.fuzzy_match(&format!("{label} {hint}"), &self.palette_query).map(|s| (s, i))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        hits.truncate(9);
        let (down, up, enter, esc) = ctx.input(|i| {
            (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape))
        });
        if down {
            self.palette_sel = (self.palette_sel + 1).min(hits.len().saturating_sub(1));
        }
        if up {
            self.palette_sel = self.palette_sel.saturating_sub(1);
        }
        let mut run: Option<Action> = None;
        if enter {
            run = hits.get(self.palette_sel).map(|(_, i)| items[*i].3.clone());
        }

        let modal = egui::Modal::new(egui::Id::new("palette"))
            .backdrop_color(Color32::from_black_alpha(if pal.dark { 120 } else { 60 }))
            .area(egui::Modal::default_area(egui::Id::new("palette-area")).anchor(egui::Align2::CENTER_TOP, vec2(0.0, 110.0)))
            .frame(
                egui::Frame::new()
                    .fill(pal.mantle())
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(8))
                    .stroke(Stroke::new(1.0, pal.surface0()))
                    .shadow(egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: Color32::from_black_alpha(120) }),
            );
        let resp = modal.show(ctx, |ui| {
            ui.set_width(560.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(ic::MAGNIFYING_GLASS).size(17.0).color(pal.sub()));
                let te = egui::TextEdit::singleline(&mut self.palette_query)
                    .hint_text("Launch a session, open a project, free a port…")
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY)
                    .font(FontId::proportional(16.0))
                    .margin(vec2(4.0, 10.0));
                let r = ui.add(te);
                r.request_focus();
                if r.changed() {
                    self.palette_sel = 0;
                }
            });
            kit::divider(ui, &pal);
            ui.add_space(4.0);
            if hits.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new("No matches. Try a project key, a session name or a port number.").color(pal.sub()));
                ui.add_space(10.0);
            }
            for (row, (_, i)) in hits.iter().enumerate() {
                let (label, hint, icon, action) = &items[*i];
                let sel = row == self.palette_sel;
                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                if r.hovered() && ui.ctx().input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                    self.palette_sel = row;
                }
                if sel {
                    ui.painter().rect_filled(rect, CornerRadius::same(8), pal.surface0());
                }
                let c = if sel { pal.accent } else { pal.sub() };
                ui.painter().text(rect.left_center() + vec2(14.0, 0.0), egui::Align2::LEFT_CENTER, *icon, FontId::proportional(16.0), c);
                ui.painter().text(rect.left_center() + vec2(42.0, 0.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(14.0), pal.text());
                ui.painter().text(rect.right_center() - vec2(14.0, 0.0), egui::Align2::RIGHT_CENTER, hint, FontId::monospace(12.0), pal.faint());
                if r.clicked() {
                    run = Some(action.clone());
                }
            }
        });
        if esc || resp.should_close() {
            self.palette_open = false;
        }
        if let Some(a) = run {
            self.palette_open = false;
            match a {
                Action::Go(p) => self.page = p,
                Action::Launch(i) => self.launch_session(i),
                Action::Terminal(k) => self.open_terminal(&k),
                Action::Editor(k) => self.open_editor(&k),
                Action::Explorer(k) => self.open_explorer(&k),
                Action::Kill(pid, port) => self.kill(pid, port),
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (pal_key, save, num) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let num = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6].iter().position(|k| cmd && i.key_pressed(*k));
            (cmd && i.key_pressed(Key::K), cmd && i.key_pressed(Key::S), num)
        });
        if pal_key {
            if self.palette_open { self.palette_open = false } else { self.open_palette() }
        }
        if save {
            self.save_now();
            self.toast(ToastKind::Ok, "Saved. Run `reload` in open terminals to pick up changes.");
        }
        if let Some(n) = num {
            self.page = Page::ALL[n];
        }
    }
}

trait AlsoTip {
    fn also_tip(self, ui: &Ui, tip: &str) -> Self;
}
impl AlsoTip for (String, Color32) {
    fn also_tip(self, _ui: &Ui, _tip: &str) -> Self {
        self
    }
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_look(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.shortcuts(&ctx);
        self.live.set_project_paths(self.cfg.projects.iter().map(|p| p.path.clone()).collect());
        if self.cfg.project(&self.preview_project).is_none() {
            self.preview_project = self.cfg.projects.first().map(|p| p.key.clone()).unwrap_or_default();
        }
        let pal = self.pal.clone();

        egui::Panel::left("rail")
            .exact_size(212.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(pal.crust()).inner_margin(Margin::symmetric(12, 0)))
            .show(ui, |ui| self.rail(ui));

        egui::Panel::bottom("strip")
            .exact_size(40.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(self.term_palette().mantle()).inner_margin(Margin::symmetric(20, 0)))
            .show(ui, |ui| self.prompt_strip(ui));

        egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().fill(pal.base()).inner_margin(Margin { left: 32, right: 20, top: 22, bottom: 0 }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(self.page.key()).auto_shrink([false, false]).show(ui, |ui| {
                    // Keep 12px clear of the floating scrollbar; cap and centre the column on wide windows.
                    let avail = ui.available_width() - 12.0;
                    let w = avail.min(1180.0);
                    let pad = ((avail - w) / 2.0).max(0.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(pad);
                        ui.vertical(|ui| {
                            ui.set_max_width(w);
                            ui.set_min_width(w);
                            match self.page {
                                Page::Sessions => crate::pages::sessions(self, ui),
                                Page::Projects => crate::pages::projects(self, ui),
                                Page::Ports => crate::pages::ports(self, ui),
                                Page::Prompt => crate::pages::prompt(self, ui),
                                Page::Shell => crate::pages::shell(self, ui),
                                Page::Appearance => crate::pages::appearance(self, ui),
                            }
                            ui.add_space(28.0);
                        });
                    });
                });
            });

        self.palette_ui(&ctx);
        self.toasts(&ctx);
        self.update_preview(&ctx);
        self.autosave();
        if self.is_dirty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.is_dirty() {
            self.save_now();
        }
    }
}

// ── Prompt rendering helpers ──────────────────────────────────────────────────

pub fn first_line(spans: &[(String, Sgr)]) -> Vec<(String, Sgr)> {
    let mut out = vec![];
    for (t, s) in spans {
        if let Some(idx) = t.find('\n') {
            out.push((t[..idx].to_string(), *s));
            break;
        }
        out.push((t.clone(), *s));
    }
    out
}

fn xterm256(i: u8, pal: &Palette) -> Color32 {
    match i {
        0..=15 => pal.ansi(i),
        16..=231 => {
            let i = i - 16;
            let f = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(f(i / 36), f((i / 6) % 6), f(i % 6))
        }
        _ => {
            let v = 8 + (i - 232) * 10;
            Color32::from_rgb(v, v, v)
        }
    }
}

pub fn layout_ansi(spans: &[(String, Sgr)], pal: &Palette, size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (text, s) in spans {
        let mut fg = match s.fg {
            AnsiColor::Default => pal.text(),
            AnsiColor::Index(i) => xterm256(if s.bold && i < 8 { i + 8 } else { i }, pal),
            AnsiColor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        };
        if s.dim {
            fg = fg.gamma_multiply(0.6);
        }
        let bg = match s.bg {
            AnsiColor::Default => Color32::TRANSPARENT,
            AnsiColor::Index(i) => xterm256(i, pal),
            AnsiColor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        };
        let family = FontFamily::Name(if s.bold { "nerd-bold" } else { "nerd" }.into());
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: FontId::new(size, family),
                color: fg,
                background: bg,
                italics: s.italic,
                underline: if s.underline { Stroke::new(1.0, fg) } else { Stroke::NONE },
                ..Default::default()
            },
        );
    }
    job
}

// ── Fonts ─────────────────────────────────────────────────────────────────────

pub fn scan_fonts() -> BTreeMap<String, PathBuf> {
    let mut map = BTreeMap::new();
    let mut dirs_ = vec![PathBuf::from(r"C:\Windows\Fonts")];
    if let Some(l) = dirs::data_local_dir() {
        dirs_.push(l.join("Microsoft").join("Windows").join("Fonts"));
    }
    for d in dirs_ {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
                if ext == "ttf" || ext == "otf" {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        map.entry(stem.to_string()).or_insert(p.clone());
                    }
                }
            }
        }
    }
    map
}

fn bold_variant(index: &BTreeMap<String, PathBuf>, stem: &str, weight: &str) -> Option<PathBuf> {
    let special = match (stem.to_ascii_lowercase().as_str(), weight) {
        ("segoeui", "semibold") => Some("seguisb"),
        ("segoeui", "bold") => Some("segoeuib"),
        _ => None,
    };
    if let Some(s) = special {
        if let Some(p) = index.get(s) {
            return Some(p.clone());
        }
    }
    let base = stem.trim_end_matches("-Regular").trim_end_matches("Regular");
    let cap = if weight == "semibold" { ["-SemiBold", "-Semibold", "-Medium", "-Bold"] } else { ["-Bold", "-Bold", "-SemiBold", "-ExtraBold"] };
    cap.iter().find_map(|suf| index.get(&format!("{base}{suf}")).cloned())
}

fn load(index: &BTreeMap<String, PathBuf>, stem: &str) -> Option<Vec<u8>> {
    index.get(stem).and_then(|p| std::fs::read(p).ok())
}

pub fn build_fonts(index: &BTreeMap<String, PathBuf>, a: &Appearance) -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let put = |f: &mut FontDefinitions, name: &str, bytes: Vec<u8>| {
        f.font_data.insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
    };
    let mut prop = vec![];
    let mut mono = vec![];
    let mut semi = vec![];
    let mut nerd = vec![];
    let mut nerd_bold = vec![];

    if let Some(b) = load(index, &a.ui_font) {
        put(&mut f, "ui", b);
        prop.push("ui".to_string());
    }
    let semibold = bold_variant(index, &a.ui_font, "semibold").and_then(|p| std::fs::read(p).ok());
    if let Some(b) = semibold {
        put(&mut f, "ui-semibold", b);
        semi.push("ui-semibold".to_string());
    } else if !prop.is_empty() {
        semi.push("ui".to_string());
    }
    if let Some(b) = load(index, &a.mono_font) {
        put(&mut f, "mono", b);
        mono.push("mono".to_string());
    }
    if let Some(b) = load(index, &a.prompt_font) {
        put(&mut f, "nerd", b);
        nerd.push("nerd".to_string());
    }
    match bold_variant(index, &a.prompt_font, "bold").and_then(|p| std::fs::read(p).ok()) {
        Some(b) => {
            put(&mut f, "nerd-b", b);
            nerd_bold.push("nerd-b".to_string());
        }
        None => nerd_bold.extend(nerd.clone()),
    }
    if let Some(b) = load(index, "seguisym") {
        put(&mut f, "symbols", b);
    }
    // CJK fallback (e.g. a STARSHIP_DISTRO like "者"); face 0 of Yu Gothic.
    if let Ok(b) = std::fs::read(r"C:\Windows\Fonts\YuGothR.ttc") {
        put(&mut f, "cjk", b);
    }

    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);

    let defaults_prop = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let defaults_mono = f.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let with_tail = |mut v: Vec<String>, tail: &[String]| {
        for t in tail {
            if !v.contains(t) {
                v.push(t.clone());
            }
        }
        for fallback in ["symbols", "cjk"] {
            if f.font_data.contains_key(fallback) && !v.contains(&fallback.to_string()) {
                v.push(fallback.into());
            }
        }
        v
    };
    let prop_full = with_tail(prop.clone(), &defaults_prop);
    let mono_full = with_tail(mono, &defaults_mono);
    let mut semi_full = with_tail(semi, &prop_full);
    let mut nerd_full = with_tail(nerd, &mono_full);
    let mut nerd_bold_full = with_tail(nerd_bold, &nerd_full);
    // Phosphor icons inside headings too.
    for v in [&mut semi_full, &mut nerd_full, &mut nerd_bold_full] {
        if !v.contains(&"phosphor".to_string()) {
            v.push("phosphor".into());
        }
    }
    f.families.insert(FontFamily::Proportional, prop_full);
    f.families.insert(FontFamily::Monospace, mono_full);
    f.families.insert(FontFamily::Name("semibold".into()), semi_full);
    f.families.insert(FontFamily::Name("nerd".into()), nerd_full);
    f.families.insert(FontFamily::Name("nerd-bold".into()), nerd_bold_full);
    f
}
