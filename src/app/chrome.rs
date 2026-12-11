//! Window chrome: frameless title bar, sidebar, inset content card and status bar.
//! The layout follows the file-manager shape (tab strip, address bar, grouped sidebar,
//! one framed content surface) over a Mica backdrop.

use super::*;
use eframe::egui::{Align2, CursorIcon, Pos2, Rect, ResizeDirection, ViewportCommand};

const TITLE_H: f32 = 44.0;
const ADDRESS_H: f32 = 46.0;
const SIDEBAR_W: f32 = 224.0;
const STATUS_H: f32 = 32.0;
const CARD_R: u8 = 12;

const WORKSPACE: [Page; 4] = [Page::Sessions, Page::Projects, Page::Envs, Page::Ports];
const CUSTOMIZE: [Page; 2] = [Page::Prompt, Page::Shell];

impl App {
    fn maximized(ctx: &egui::Context) -> bool {
        ctx.input(|i| i.viewport().maximized.unwrap_or(false))
    }

    /// Mica on Windows 11, rounded corners for the frameless window. Re-applied when the theme flips.
    pub(super) fn apply_backdrop(&mut self, frame: &eframe::Frame) {
        let want = (self.cfg.appearance.translucent, self.pal.dark);
        if self.backdrop == Some(want) {
            return;
        }
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = frame.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    let hwnd = w.hwnd.get() as windows_sys::Win32::Foundation::HWND;
                    let pref: i32 = windows_sys::Win32::Graphics::Dwm::DWMWCP_ROUND;
                    unsafe {
                        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                            hwnd,
                            windows_sys::Win32::Graphics::Dwm::DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                            &pref as *const i32 as *const _,
                            4,
                        );
                    }
                }
            }
            if want.0 {
                let _ = window_vibrancy::apply_mica(frame, Some(want.1));
            } else {
                let _ = window_vibrancy::clear_mica(frame);
            }
        }
        self.backdrop = Some(want);
    }

    fn translucent(&self) -> bool {
        self.cfg.appearance.translucent
    }

    /// The window floor: Mica shows through when translucent, otherwise solid crust.
    fn floor(&self) -> Color32 {
        let c = self.pal.crust();
        if self.translucent() { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), if self.pal.dark { 150 } else { 120 }) } else { c }
    }

    /// Resize handles along the edges of the frameless window.
    fn resize_edges(&self, ctx: &egui::Context) {
        if Self::maximized(ctx) {
            return;
        }
        let screen = ctx.content_rect();
        let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
        let m = 6.0;
        let (l, r, t, b) = (p.x - screen.left() < m, screen.right() - p.x < m, p.y - screen.top() < m, screen.bottom() - p.y < m);
        let dir = match (l, r, t, b) {
            (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest)),
            (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast)),
            (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest)),
            (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast)),
            (true, ..) => Some((ResizeDirection::West, CursorIcon::ResizeWest)),
            (_, true, ..) => Some((ResizeDirection::East, CursorIcon::ResizeEast)),
            (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeNorth)),
            (.., true) => Some((ResizeDirection::South, CursorIcon::ResizeSouth)),
            _ => None,
        };
        if let Some((d, c)) = dir {
            ctx.set_cursor_icon(c);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
            }
        }
    }

    // ── Title bar: sidebar toggle, page "tab", drag area, window controls ─────

    fn title_bar(&mut self, ui: &mut Ui) {
        let pal = self.pal.clone();
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();

        // The whole bar drags the window; widgets placed on top take their own clicks.
        let drag = ui.interact(full, ui.scope_id().with("drag"), Sense::click_and_drag());
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!Self::maximized(&ctx)));
        }

        ui.horizontal_centered(|ui| {
            ui.add_space(10.0);
            let icon = if self.cfg.appearance.sidebar_open { ic::SIDEBAR_SIMPLE } else { ic::SIDEBAR };
            if chrome_icon(ui, &pal, icon, "Toggle sidebar  (Ctrl B)", 34.0).clicked() {
                self.cfg.appearance.sidebar_open = !self.cfg.appearance.sidebar_open;
            }
            ui.add_space(6.0);

            // The current page as a tab, with the logo as its favicon.
            let w = 200.0;
            let (rect, r) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
            let fill = mix(pal.surface0(), pal.text(), 0.04);
            ui.painter().rect_filled(rect, CornerRadius::same(9), theme::glass(fill, self.translucent(), 220));
            ui.painter().text(rect.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, self.page.icon(), FontId::proportional(16.0), pal.accent);
            ui.painter().text(rect.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, self.page.label(), FontId::proportional(14.0), pal.text());
            ui.painter().text(
                rect.right_center() - vec2(12.0, 0.0),
                Align2::RIGHT_CENTER,
                format!("Ctrl {}", Page::ALL.iter().position(|p| *p == self.page).unwrap_or(0) + 1),
                FontId::monospace(11.0),
                pal.faint(),
            );
            if r.on_hover_text("Search  (Ctrl K)").clicked() {
                self.open_palette();
            }
            ui.add_space(6.0);
            if chrome_icon(ui, &pal, ic::PLUS, "Launch a session or open a project  (Ctrl K)", 32.0).clicked() {
                self.open_palette();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if window_button(ui, &pal, ic::X, true).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                let max = Self::maximized(&ctx);
                if window_button(ui, &pal, if max { ic::COPY_SIMPLE } else { ic::SQUARE }, false).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
                }
                if window_button(ui, &pal, ic::MINUS, false).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            });
        });
    }

    // ── Address bar: breadcrumb pill, search, save state ──────────────────────

    fn address_bar(&mut self, ui: &mut Ui) {
        let pal = self.pal.clone();
        ui.horizontal_centered(|ui| {
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 34.0), Sense::hover());
            let fill = mix(pal.mantle(), pal.surface0(), 0.55);
            ui.painter().rect(rect, CornerRadius::same(17), theme::glass(fill, self.translucent(), 210), Stroke::new(1.0, theme::hairline(&pal)), egui::StrokeKind::Inside);

            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(12.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
            let ui = &mut child;
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(t) = &self.logo {
                ui.add(egui::Image::new(t).fit_to_exact_size(vec2(18.0, 18.0)).corner_radius(CornerRadius::same(4)));
            }
            let sep = |ui: &mut Ui| {
                ui.label(RichText::new(ic::CARET_RIGHT).size(11.0).color(pal.faint()));
            };
            sep(ui);
            if crumb(ui, &pal, "Tern", false).clicked() {
                self.page = Page::Sessions;
            }
            sep(ui);
            crumb(ui, &pal, self.page.label(), true);
            if let Some(extra) = self.crumb_tail() {
                sep(ui);
                ui.label(RichText::new(extra).size(13.0).color(pal.sub()));
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if chrome_icon(ui, &pal, ic::MAGNIFYING_GLASS, "Search everything  (Ctrl K)", 28.0).clicked() {
                    self.open_palette();
                }
                // Save state lives where the address bar would show a sync indicator.
                let (icon, col, tip) = if let Some(e) = &self.save_error {
                    (ic::WARNING, pal.err(), e.clone())
                } else if self.is_dirty() {
                    (ic::CIRCLE_NOTCH, pal.warn(), "Saving…".to_string())
                } else {
                    (ic::CHECK_CIRCLE, pal.faint(), "All changes saved  (Ctrl S)".to_string())
                };
                ui.add(egui::Label::new(RichText::new(icon).size(15.0).color(col)).sense(Sense::hover())).on_hover_text(tip);
                ui.add_space(4.0);
            });
        });
    }

    /// A third crumb for pages with a natural selection.
    fn crumb_tail(&self) -> Option<String> {
        match self.page {
            Page::Sessions => self.open_session.and_then(|i| self.cfg.sessions.get(i)).map(|s| s.name.clone()),
            Page::Prompt => Some(
                match self.prompt_tab {
                    PromptTab::Modules => match self.sel_module.as_deref() {
                        None => "Modules".into(),
                        Some(s) if s.starts_with("#text:") => "Text or symbol".into(),
                        Some(s) => crate::modules::label(s),
                    },
                    PromptTab::Palette => "Palette".into(),
                    PromptTab::Toml => "starship.toml".into(),
                },
            ),
            _ => None,
        }
    }

    // ── Sidebar ───────────────────────────────────────────────────────────────

    fn sidebar(&mut self, ui: &mut Ui) {
        let pal = self.pal.clone();
        ui.add_space(4.0);
        for p in WORKSPACE {
            self.nav_item(ui, &pal, p);
        }
        section(ui, &pal, "Customize");
        for p in CUSTOMIZE {
            self.nav_item(ui, &pal, p);
        }

        // Pinned projects: one click opens a terminal tab there.
        if !self.cfg.projects.is_empty() {
            section(ui, &pal, "Projects");
            let pinned: Vec<(String, String, Color32)> = self
                .cfg
                .projects
                .iter()
                .take(7)
                .map(|p| (p.key.clone(), p.title.clone(), pal.get(&p.color)))
                .collect();
            for (key, title, tint) in pinned {
                let r = side_row(ui, &pal, ic::FOLDER_SIMPLE, tint, &title, false, None);
                if r.on_hover_text(format!("Open a terminal in {title}")).clicked() {
                    self.open_terminal(&key);
                }
            }
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(8.0);
            let sel = self.page == Page::Appearance;
            if side_row(ui, &pal, Page::Appearance.icon(), if sel { pal.accent } else { pal.sub() }, "Appearance", sel, Some("Ctrl 6")).clicked() {
                self.page = Page::Appearance;
            }
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, theme::hairline(&pal)));
            ui.add_space(4.0);
        });
    }

    fn nav_item(&mut self, ui: &mut Ui, pal: &Palette, p: Page) {
        let sel = self.page == p;
        let i = Page::ALL.iter().position(|x| *x == p).unwrap_or(0);
        let hint = format!("Ctrl {}", i + 1);
        let badge = match p {
            Page::Ports => {
                let n = self.live.snap.lock().map(|s| s.listeners.len()).unwrap_or(0);
                (n > 0).then(|| n.to_string())
            }
            Page::Sessions => Some(self.cfg.sessions.len().to_string()),
            Page::Projects => Some(self.cfg.projects.len().to_string()),
            Page::Envs => Some(self.cfg.envs.len().to_string()),
            _ => None,
        };
        let tint = if sel { pal.accent } else { pal.sub() };
        let r = side_row(ui, pal, p.icon(), tint, p.label(), sel, badge.as_deref());
        if r.on_hover_text(hint).clicked() {
            self.page = p;
        }
    }

    // ── Status bar ────────────────────────────────────────────────────────────

    fn status_bar(&mut self, ui: &mut Ui) {
        let pal = self.pal.clone();
        let term = self.term_palette();
        let listening = self.live.snap.lock().map(|s| s.listeners.len()).unwrap_or(0);
        let result = self.preview.state.lock().unwrap().result.clone();
        ui.horizontal_centered(|ui| {
            ui.add_space(16.0);
            let small = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
            let left = format!(
                "{}   ·   {}   ·   {}",
                small(self.cfg.projects.len(), "project", "projects"),
                small(self.cfg.sessions.len(), "session", "sessions"),
                small(listening, "port listening", "ports listening"),
            );
            ui.label(RichText::new(left).size(12.5).color(pal.sub()));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                match result {
                    Some(Ok(spans)) => {
                        let first = first_line(&spans);
                        let mut job = layout_ansi(&first, &term, 12.5);
                        job.wrap = egui::text::TextWrapping::truncate_at_width((ui.available_width() - 40.0).max(80.0));
                        let galley = ui.painter().layout_job(job);
                        let size = galley.size() + vec2(20.0, 0.0);
                        let (rect, r) = ui.allocate_exact_size(vec2(size.x, 22.0), Sense::click());
                        let bg = if pal.dark { Color32::TRANSPARENT } else { term.crust() };
                        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
                        let hover = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.12);
                        if hover > 0.0 {
                            ui.painter().rect_filled(rect, CornerRadius::same(6), term.surface0().gamma_multiply(0.6 * hover));
                        }
                        ui.painter().galley(Pos2::new(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0), galley, term.text());
                        if r.on_hover_text("Your prompt, live. Click to edit.").on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.page = Page::Prompt;
                        }
                    }
                    Some(Err(e)) => {
                        ui.add(egui::Label::new(RichText::new(format!("{}  {e}", ic::WARNING)).size(12.0).color(pal.err())).truncate());
                    }
                    None => {
                        ui.label(RichText::new("Rendering prompt…").size(12.0).color(pal.faint()));
                    }
                }
            });
        });
    }

    // ── Frame layout ──────────────────────────────────────────────────────────

    pub(super) fn chrome(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let pal = self.pal.clone();
        let floor = self.floor();
        ui.painter().rect_filled(ctx.content_rect(), CornerRadius::ZERO, floor);
        self.resize_edges(&ctx);

        egui::Panel::top("title")
            .exact_size(TITLE_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.title_bar(ui));
        egui::Panel::top("address")
            .exact_size(ADDRESS_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.address_bar(ui));

        // Sidebar slides closed; the content card follows.
        let open = ctx.animate_bool_with_time(egui::Id::new("sidebar-open"), self.cfg.appearance.sidebar_open, if self.cfg.appearance.motion { 0.18 } else { 0.0 });
        let w = SIDEBAR_W * ease_out(open);
        if w > 1.0 {
            egui::Panel::left("sidebar")
                .exact_size(w)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.inner_margin(Margin { left: 10, right: 8, top: 2, bottom: 10 }))
                .show(ui, |ui| {
                    ui.set_clip_rect(ui.max_rect().expand2(vec2(0.0, 4.0)));
                    ui.set_opacity(open);
                    self.sidebar(ui)
                });
        }

        let margin = Margin { left: if w > 1.0 { 0 } else { 10 }, right: 10, top: 0, bottom: 10 };
        egui::CentralPanel::no_frame().frame(egui::Frame::NONE.inner_margin(margin)).show(ui, |ui| {
            let rect = ui.max_rect();
            let card = theme::glass(pal.base(), self.translucent(), if pal.dark { 236 } else { 242 });
            let shadow = egui::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(if pal.dark { 60 } else { 14 }) };
            ui.painter().add(shadow.as_shape(rect, CornerRadius::same(CARD_R)));
            ui.painter().rect(rect, CornerRadius::same(CARD_R), card, Stroke::new(1.0, theme::hairline(&pal)), egui::StrokeKind::Inside);

            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)));
            let ui = &mut inner;
            ui.set_clip_rect(rect.shrink(1.0));

            // Status bar along the bottom of the card.
            let status = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - STATUS_H), rect.right_bottom());
            ui.painter().hline(status.x_range().expand(-1.0), status.top(), Stroke::new(1.0, theme::hairline(&pal)));
            let mut sb = ui.new_child(egui::UiBuilder::new().max_rect(status).layout(Layout::left_to_right(Align::Center)));
            self.status_bar(&mut sb);

            let body = Rect::from_min_max(rect.min + vec2(0.0, 4.0), egui::pos2(rect.right(), status.top() - 1.0));
            let mut content = ui.new_child(egui::UiBuilder::new().max_rect(body));
            let ui = &mut content;
            ui.set_clip_rect(body);
            egui::ScrollArea::vertical().id_salt(self.page.key()).auto_shrink([false, false]).show(ui, |ui| {
                let avail = ui.available_width() - 12.0;
                let w = (avail - 48.0).min(1180.0);
                let pad = ((avail - w) / 2.0).max(28.0);
                ui.add_space(22.0);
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
                            Page::Envs => crate::pages::envs(self, ui),
                        }
                        ui.add_space(28.0);
                    });
                });
            });
        });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_look(ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_backdrop(frame);
        self.shortcuts(&ctx);
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::B)) {
            self.cfg.appearance.sidebar_open = !self.cfg.appearance.sidebar_open;
        }
        self.live.set_project_paths(self.cfg.projects.iter().map(|p| (p.path.clone(), p.env_file.clone())).collect());
        if self.cfg.project(&self.preview_project).is_none() {
            self.preview_project = self.cfg.projects.first().map(|p| p.key.clone()).unwrap_or_default();
        }

        self.chrome(ui);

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

// ── Chrome widgets ────────────────────────────────────────────────────────────

fn chrome_icon(ui: &mut Ui, pal: &Palette, icon: &str, tip: &str, size: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
    let press = if r.is_pointer_button_down_on() { 0.96 } else { 1.0 };
    if t > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::same(8), pal.surface0().gamma_multiply(t));
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0 * press), mix(pal.sub(), pal.text(), t));
    r.on_hover_text(tip)
}

/// Caption buttons: flush to the top edge, 46px wide like Windows' own.
fn window_button(ui: &mut Ui, pal: &Palette, icon: &str, close: bool) -> egui::Response {
    let h = ui.max_rect().height();
    let (rect, r) = ui.allocate_exact_size(vec2(46.0, h), Sense::click());
    let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.08);
    let hover_bg = if close { Color32::from_rgb(0xc4, 0x2b, 0x1c) } else { pal.surface0() };
    if t > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, hover_bg.gamma_multiply(t));
    }
    let fg = if close { mix(pal.sub(), Color32::WHITE, t) } else { mix(pal.sub(), pal.text(), t) };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), fg);
    r
}

fn crumb(ui: &mut Ui, pal: &Palette, text: &str, current: bool) -> egui::Response {
    let font = if current { FontFamily::Name("semibold".into()) } else { FontFamily::Proportional };
    let col = if current { pal.text() } else { pal.sub() };
    let r = ui.add(egui::Label::new(RichText::new(text).size(13.5).family(font).color(col)).sense(Sense::click()));
    if current { r } else { r.on_hover_cursor(CursorIcon::PointingHand) }
}

fn section(ui: &mut Ui, pal: &Palette, title: &str) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(title).size(12.0).color(pal.faint()));
    });
    ui.add_space(4.0);
}

/// A sidebar row. The selected row is a raised pill with a hairline, as in the reference.
fn side_row(ui: &mut Ui, pal: &Palette, icon: &str, tint: Color32, label: &str, selected: bool, badge: Option<&str>) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(r.id, r.hovered() || selected, 0.1);
    let radius = CornerRadius::same(9);
    if selected {
        let fill = mix(pal.surface0(), pal.text(), 0.05);
        ui.painter().rect(rect, radius, fill, Stroke::new(1.0, theme::hairline(pal)), egui::StrokeKind::Inside);
    } else if t > 0.0 {
        ui.painter().rect_filled(rect, radius, pal.surface0().gamma_multiply(0.6 * t));
    }
    ui.painter().text(rect.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, icon, FontId::proportional(16.0), tint);
    let fg = if selected { pal.text() } else { mix(pal.sub(), pal.text(), t) };
    let max_w = rect.width() - 76.0;
    let mut job = LayoutJob::simple_singleline(label.to_string(), FontId::proportional(14.0), fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let g = ui.painter().layout_job(job);
    ui.painter().galley(Pos2::new(rect.left() + 38.0, rect.center().y - g.size().y / 2.0), g, fg);
    if let Some(b) = badge {
        ui.painter().text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, b, FontId::monospace(11.5), pal.faint());
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}
