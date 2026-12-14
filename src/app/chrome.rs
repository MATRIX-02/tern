//! Window chrome: one full-height sidebar and the page. The window has no title bar of its own;
//! a thin strip across the top drags it and holds the caption buttons.

use crate::update::Phase;
use super::*;
use eframe::egui::{Align2, CursorIcon, Rect, ResizeDirection, ViewportCommand};

const STRIP_H: f32 = 36.0;
const SIDEBAR_W: f32 = 216.0;
/// Collapsed, the sidebar keeps its icons, so every page stays one click away.
const RAIL_W: f32 = 60.0;

const WORKSPACE: [Page; 4] = [Page::Sessions, Page::Projects, Page::Envs, Page::Ports];
const CUSTOMIZE: [Page; 4] = [Page::Prompt, Page::Shell, Page::Appearance, Page::Backup];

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

    /// Make an area move the window, as a title bar would. Widgets added later take their own clicks.
    fn drag_area(&self, ui: &mut Ui, rect: Rect, id: &str) {
        let ctx = ui.ctx().clone();
        let drag = ui.interact(rect, egui::Id::unique(id), Sense::click_and_drag());
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!Self::maximized(&ctx)));
        }
    }

    fn caption_buttons(&mut self, ui: &mut Ui, strip: Rect) {
        let pal = self.pal.clone();
        let ctx = ui.ctx().clone();
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(strip).layout(Layout::right_to_left(Align::Center)));
        let ui = &mut ui;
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
    }

    // ── Sidebar ───────────────────────────────────────────────────────────────

    /// `open` runs from 0 (icons only) to 1 (icons and names). Icons never move between the two.
    fn sidebar(&mut self, ui: &mut Ui, open: f32) {
        let pal = self.pal.clone();
        ui.spacing_mut().item_spacing.y = 2.0;

        // Logo and name, which double as a drag handle.
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        self.drag_area(ui, head, "drag-sidebar");
        if let Some(t) = &self.logo {
            let r = Rect::from_center_size(egui::pos2(head.left() + 20.0, head.center().y), vec2(24.0, 24.0));
            egui::Image::new(t).corner_radius(CornerRadius::same(6)).paint_at(ui, r);
        }
        let name = FontId::new(15.0, FontFamily::Name("semibold".into()));
        ui.painter().text(egui::pos2(head.left() + 44.0, head.center().y), Align2::LEFT_CENTER, "Tern", name, pal.text().gamma_multiply(open));

        // Search looks like the field it opens.
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
        let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
        let fill = mix(pal.mantle(), pal.surface0(), 0.5 + 0.5 * t);
        ui.painter().rect_filled(rect, CornerRadius::same(8), theme::glass(fill, self.translucent(), 200));
        ui.painter().text(egui::pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, ic::MAGNIFYING_GLASS, FontId::proportional(16.0), pal.sub());
        ui.painter().text(egui::pos2(rect.left() + 40.0, rect.center().y), Align2::LEFT_CENTER, "Search", FontId::proportional(13.5), pal.sub().gamma_multiply(open));
        ui.painter().text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, "Ctrl K", FontId::proportional(11.5), pal.faint().gamma_multiply(open * open));
        if r.on_hover_text("Launch, open, switch or stop anything  (Ctrl K)").on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.open_palette();
        }
        ui.add_space(12.0);

        for p in WORKSPACE {
            self.nav_item(ui, &pal, p, open);
        }
        // The gap holds the heading; collapsed, a short rule takes its place.
        let (gap, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        ui.painter().text(egui::pos2(gap.left() + 12.0, gap.bottom() - 11.0), Align2::LEFT_CENTER, "Customize", FontId::proportional(12.0), pal.faint().gamma_multiply(open));
        if open < 1.0 {
            let c = theme::hairline(&pal).gamma_multiply(1.0 - open);
            ui.painter().hline((gap.left() + 10.0)..=(gap.left() + 30.0), gap.center().y, Stroke::new(1.0, c));
        }
        for p in CUSTOMIZE {
            self.nav_item(ui, &pal, p, open);
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let expanded = self.cfg.appearance.sidebar_open;
            let (icon, tip) = if expanded { (ic::CARET_DOUBLE_LEFT, "Show icons only  (Ctrl B)") } else { (ic::CARET_DOUBLE_RIGHT, "Show names  (Ctrl B)") };
            // Saving is automatic, so the foot only reports it; problems take the warning colour.
            let (state, col, detail) = if let Some(e) = &self.save_error {
                ("Couldn't save", pal.err(), e.clone())
            } else if self.is_dirty() {
                ("Saving…", pal.faint(), tip.to_string())
            } else {
                ("Saved", pal.faint(), tip.to_string())
            };
            let icon = if self.save_error.is_some() && !expanded { ic::WARNING } else { icon };
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
            ui.painter().rect_filled(rect, CornerRadius::same(8), pal.surface0().gamma_multiply(0.6 * t));
            let tint = if self.save_error.is_some() { pal.err() } else { mix(pal.faint(), pal.text(), t) };
            ui.painter().text(egui::pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), tint);
            ui.painter().text(egui::pos2(rect.left() + 40.0, rect.center().y), Align2::LEFT_CENTER, state, FontId::proportional(12.5), col.gamma_multiply(open));
            if r.on_hover_text(detail).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.cfg.appearance.sidebar_open = !expanded;
            }
            self.nav_item(ui, &pal, Page::About, open);
            // It stands out while something is missing, until that's been skipped.
            let todo = self.setup.status.todo();
            let (note, tip) = if todo == 0 { (ic::CHECK.to_string(), "Everything Tern needs is here") } else { (format!("{}/{}", crate::setup::Status::TOTAL - todo, crate::setup::Status::TOTAL), "Install and connect what's missing on this PC") };
            if self.foot_item(ui, &pal, self.setup.open, todo > 0 && !self.cfg.setup_done, ic::LIST_CHECKS, "Requirements", &note, tip, open) {
                self.open_setup();
            }
            let up = self.update.updater.state();
            if let Some(r) = &up.release {
                let (label, note) = match up.phase {
                    Phase::Installing(p) => ("Updating", format!("{p}%")),
                    Phase::Ready => ("Restart to update", String::new()),
                    _ => ("Update Tern", r.version.clone()),
                };
                if self.foot_item(ui, &pal, self.update.open, true, ic::ARROW_CIRCLE_UP, label, &note, "See what's new and install it", open) {
                    self.open_update();
                }
            }
        });
    }

    fn nav_item(&mut self, ui: &mut Ui, pal: &Palette, p: Page, open: f32) {
        let sel = self.page == p && !self.setup.open && !self.update.open;
        let i = Page::ALL.iter().position(|x| *x == p).unwrap_or(0);
        let count = match p {
            Page::Ports => self.live.snap.lock().map(|s| s.listeners.len()).unwrap_or(0),
            Page::Sessions => self.cfg.sessions.len(),
            Page::Projects => self.cfg.projects.len(),
            Page::Envs => self.cfg.envs.len(),
            _ => 0,
        };
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
        if sel {
            ui.painter().rect_filled(rect, CornerRadius::same(8), mix(pal.surface0(), pal.text(), 0.04));
        } else if t > 0.0 {
            ui.painter().rect_filled(rect, CornerRadius::same(8), pal.surface0().gamma_multiply(0.6 * t));
        }
        let tint = if sel { pal.accent } else { mix(pal.sub(), pal.text(), t) };
        ui.painter().text(egui::pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, p.icon(), FontId::proportional(18.0), tint);
        let fg = if sel { pal.text() } else { mix(pal.sub(), pal.text(), t) };
        let font = FontId::new(14.0, if sel { FontFamily::Name("semibold".into()) } else { FontFamily::Proportional });
        ui.painter().text(egui::pos2(rect.left() + 40.0, rect.center().y), Align2::LEFT_CENTER, p.label(), font, fg.gamma_multiply(open));
        if count > 0 {
            ui.painter().text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, count.to_string(), FontId::proportional(12.0), pal.faint().gamma_multiply(open * open));
        }
        let tip = if open < 0.5 { format!("{}  (Ctrl {})", p.label(), i + 1) } else { format!("Ctrl {}", i + 1) };
        if r.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.page = p;
            self.close_overlay();
        }
    }

    /// An entry at the foot of the sidebar that isn't a page. `loud` ones are waiting for the user. True when clicked.
    #[allow(clippy::too_many_arguments)]
    fn foot_item(&self, ui: &mut Ui, pal: &Palette, sel: bool, loud: bool, icon: &str, label: &str, note: &str, tip: &str, open: f32) -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
        let fill = match (sel, loud) {
            (true, _) => mix(pal.surface0(), pal.text(), 0.04),
            (_, true) => mix(pal.crust(), pal.accent, 0.14 + 0.08 * t),
            _ => pal.surface0().gamma_multiply(0.6 * t),
        };
        let quiet = mix(pal.sub(), pal.text(), t);
        let (tint, fg) = (if sel || loud { pal.accent } else { quiet }, if sel || loud { pal.text() } else { quiet });
        let font = FontId::new(14.0, if sel { FontFamily::Name("semibold".into()) } else { FontFamily::Proportional });
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
        ui.painter().text(egui::pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), tint);
        ui.painter().text(egui::pos2(rect.left() + 40.0, rect.center().y), Align2::LEFT_CENTER, label, font, fg.gamma_multiply(open));
        ui.painter().text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, note, FontId::proportional(12.0), pal.sub().gamma_multiply(open * open));
        r.on_hover_text(if open < 0.5 { format!("{label}. {tip}") } else { tip.into() }).on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    // ── Frame layout ──────────────────────────────────────────────────────────

    pub(super) fn chrome(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let pal = self.pal.clone();
        let floor = self.floor();
        ui.painter().rect_filled(ctx.content_rect(), CornerRadius::ZERO, floor);
        self.resize_edges(&ctx);

        // The sidebar narrows to icons; the page follows.
        let motion = if self.cfg.appearance.motion { 0.2 } else { 0.0 };
        let open = ease_out(ctx.animate_bool_with_time(egui::Id::unique("sidebar-open"), self.cfg.appearance.sidebar_open, motion));
        let side_w = egui::lerp(RAIL_W..=SIDEBAR_W, open).round();
        let full = ui.max_rect();
        let side = Rect::from_min_max(full.min, egui::pos2(full.left() + side_w, full.bottom()));
        let page = Rect::from_min_max(egui::pos2(side.right(), full.top()), full.max);

        let mut s = ui.new_child(egui::UiBuilder::new().id_salt("sidebar").max_rect(side.shrink2(vec2(10.0, 0.0)).with_min_y(side.top() + 4.0).with_max_y(side.bottom() - 10.0)));
        s.set_clip_rect(side);
        self.sidebar(&mut s, open);

        // The page runs to the window's edges; only a change of shade separates it from the sidebar.
        let alpha = if pal.dark { 236 } else { 242 };
        ui.painter().rect_filled(page, CornerRadius::ZERO, theme::glass(pal.base(), self.translucent(), alpha));
        ui.painter().vline(page.left(), page.y_range(), Stroke::new(1.0, theme::hairline(&pal)));

        let strip = Rect::from_min_max(page.min, egui::pos2(page.right(), page.top() + STRIP_H));
        self.drag_area(ui, strip, "drag-strip");
        self.caption_buttons(ui, strip);

        let body = Rect::from_min_max(egui::pos2(page.left() + 1.0, strip.bottom()), page.max);
        let mut content = ui.new_child(egui::UiBuilder::new().id_salt("page").max_rect(body));
        let ui = &mut content;
        ui.set_clip_rect(body);

        // Settings read best as one narrow column; tables and the prompt editor use the width.
        let limit = if self.overlay() || matches!(self.page, Page::Shell | Page::Appearance | Page::Backup | Page::About) { 720.0 } else { 1180.0 };
        let w = (body.width() - 64.0).min(limit);
        let pad = (body.width() - w) / 2.0;

        // The prompt and env editors fill the height and scroll inside, so their lists stay in view.
        if !self.overlay() && matches!(self.page, Page::Prompt | Page::Envs) {
            let r = Rect::from_min_size(body.min + vec2(pad, 4.0), vec2(w, body.height() - 24.0));
            let mut inner = ui.new_child(egui::UiBuilder::new().id_salt(self.page.key()).max_rect(r));
            return if self.page == Page::Prompt { crate::pages::prompt(self, &mut inner) } else { crate::pages::envs(self, &mut inner) };
        }
        let out = egui::ScrollArea::vertical().id_salt(if self.transfer.is_some() { "transfer" } else if self.setup.open { "setup" } else if self.update.open { "update" } else { self.page.key() }).auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(pad);
                ui.spacing_mut().item_spacing.x = self.metrics().gap;
                ui.vertical(|ui| {
                    ui.set_max_width(w);
                    ui.set_min_width(w);
                    match self.page {
                        _ if self.transfer.is_some() => crate::pages::transfer(self, ui),
                        _ if self.setup.open => crate::pages::setup(self, ui),
                        _ if self.update.open => crate::pages::update(self, ui),
                        Page::Sessions => crate::pages::sessions(self, ui),
                        Page::Projects => crate::pages::projects(self, ui),
                        Page::Ports => crate::pages::ports(self, ui),
                        Page::Shell => crate::pages::shell(self, ui),
                        Page::Appearance => crate::pages::appearance(self, ui),
                        Page::Backup => crate::pages::backup(self, ui),
                        Page::About => crate::pages::about(self, ui),
                        Page::Prompt | Page::Envs => {}
                    }
                    ui.add_space(28.0);
                });
            });
        });
        // Scrolled content fades out under the strip instead of meeting a line.
        let fade = (out.state.clamped_offset().y / 24.0).clamp(0.0, 1.0);
        if fade > 0.0 && !self.translucent() {
            let r = Rect::from_min_size(body.min, vec2(body.width(), 20.0));
            let (solid, clear) = (pal.base().gamma_multiply(fade), Color32::TRANSPARENT);
            let mut m = egui::Mesh::default();
            for (p, c) in [(r.left_top(), solid), (r.right_top(), solid), (r.right_bottom(), clear), (r.left_bottom(), clear)] {
                m.colored_vertex(p, c);
            }
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            ui.painter().add(m);
        }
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

        self.tick_setup(&ctx);
        self.tick_update(&ctx);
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
