//! Small custom-painted widgets so every control shares one vocabulary.
use crate::theme::{Palette, mix};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, vec2,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub fn radius(ui: &Ui) -> CornerRadius {
    ui.visuals().widgets.inactive.corner_radius
}

fn press_rect(ui: &Ui, resp: &Response, rect: Rect) -> (Rect, f32) {
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);
    let down = resp.is_pointer_button_down_on();
    let press = ui.ctx().animate_bool_with_time(resp.id.with("press"), down, 0.08);
    // Scale on press: 0.96, never lower.
    let s = 1.0 - 0.04 * press;
    (Rect::from_center_size(rect.center(), rect.size() * s), hover)
}

fn focus_ring(ui: &Ui, pal: &Palette, resp: &Response, rect: Rect, r: CornerRadius) {
    if resp.has_focus() && ui.memory(|m| m.focused().is_some()) && resp.ctx.input(|i| !i.pointer.any_down()) {
        ui.painter().rect_stroke(rect.expand(2.0), r, Stroke::new(2.0, pal.accent), StrokeKind::Outside);
    }
}

pub fn button(ui: &mut Ui, pal: &Palette, kind: Kind, icon: Option<&str>, label: &str) -> Response {
    let font = TextStyle::Button.resolve(ui.style());
    let enabled = ui.is_enabled();
    let fg = match kind {
        Kind::Primary => pal.on_accent(),
        Kind::Danger => pal.err(),
        _ => pal.text(),
    };
    let text = match (icon, label.is_empty()) {
        (Some(i), false) => format!("{i}  {label}"),
        (Some(i), true) => i.to_string(),
        (None, _) => label.to_string(),
    };
    let galley = ui.painter().layout_no_wrap(text, font, fg);
    let h = ui.spacing().interact_size.y;
    let w = if label.is_empty() { h.max(32.0) } else { galley.size().x + 26.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if ui.is_rect_visible(rect) {
        let (r, t) = press_rect(ui, &resp, rect);
        let rad = radius(ui);
        let lift = if pal.dark { Color32::WHITE } else { Color32::BLACK };
        let bg = match kind {
            Kind::Primary => mix(pal.accent, lift, 0.10 * t),
            Kind::Secondary => mix(pal.surface0(), pal.surface1(), t),
            Kind::Ghost => pal.surface0().gamma_multiply(t),
            Kind::Danger => pal.err().gamma_multiply(0.12 + 0.12 * t),
        };
        let p = ui.painter();
        let alpha = if enabled { 1.0 } else { 0.45 };
        p.rect_filled(r, rad, bg.gamma_multiply(alpha));
        let pos = r.center() - galley.size() / 2.0;
        p.galley_with_override_text_color(pos, galley, fg.gamma_multiply(alpha));
        focus_ring(ui, pal, &resp, rect, rad);
    }
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// Square icon-only ghost button with a tooltip; 36px hit area.
pub fn icon_button(ui: &mut Ui, pal: &Palette, icon: &str, tip: &str) -> Response {
    icon_button_tinted(ui, pal, icon, tip, pal.sub())
}

pub fn icon_button_tinted(ui: &mut Ui, pal: &Palette, icon: &str, tip: &str, tint: Color32) -> Response {
    let size = Vec2::splat(ui.spacing().interact_size.y.max(32.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let (r, t) = press_rect(ui, &resp, rect);
        let rad = radius(ui);
        ui.painter().rect_filled(r, rad, pal.surface0().gamma_multiply(t));
        let fg = mix(tint, pal.text(), t);
        let fg = if ui.is_enabled() { fg } else { fg.gamma_multiply(0.4) };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(17.0), fg);
        focus_ring(ui, pal, &resp, rect, rad);
    }
    resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand)
}

pub fn switch(ui: &mut Ui, pal: &Palette, on: &mut bool) -> Response {
    let size = vec2(36.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(size.x, ui.spacing().interact_size.y), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.16);
    let track = Rect::from_center_size(rect.center(), size);
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(10), mix(pal.surface1(), pal.accent, t));
    let x = egui::lerp(track.left() + 10.0..=track.right() - 10.0, t);
    let knob = if *on { pal.on_accent() } else { pal.text() };
    p.circle_filled(egui::pos2(x, track.center().y), 7.0, knob);
    focus_ring(ui, pal, &resp, track, CornerRadius::same(10));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// One line of a settings group: title and help on the left, the control on the right.
/// Rows after the first are separated by a hairline. Use inside [`group`].
pub fn row<R>(ui: &mut Ui, pal: &Palette, title: &str, help: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let first = ui.min_rect().height() < 1.0;
    let h = ui.spacing().interact_size.y + if help.is_empty() { 12.0 } else { 22.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    if !first {
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, crate::theme::hairline(pal)));
    }
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
    let out = control(&mut right);
    let text_w = (right.min_rect().left() - rect.left() - 16.0).max(40.0);
    let line = |s: &str, size: f32, col: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(s.to_string(), FontId::proportional(size), col);
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
        ui.painter().layout_job(job)
    };
    let t = line(title, 14.0, pal.text());
    if help.is_empty() {
        ui.painter().galley(egui::pos2(rect.left(), rect.center().y - t.size().y / 2.0), t, pal.text());
    } else {
        let s = line(help, 12.0, pal.sub());
        let top = rect.center().y - (t.size().y + 2.0 + s.size().y) / 2.0;
        let y = top + t.size().y + 2.0;
        ui.painter().galley(egui::pos2(rect.left(), top), t, pal.text());
        ui.painter().galley(egui::pos2(rect.left(), y), s, pal.sub());
    }
    out
}

/// A settings row with a switch. Clicking anywhere on the row flips it.
pub fn switch_row(ui: &mut Ui, pal: &Palette, on: &mut bool, title: &str, help: &str) -> bool {
    let h = ui.spacing().interact_size.y + if help.is_empty() { 12.0 } else { 22.0 };
    let hit = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), h));
    let r = ui.interact(hit, ui.scope_id().with(("switch-row", title)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let mut changed = row(ui, pal, title, help, |ui| switch(ui, pal, on).changed());
    if r.clicked() {
        *on = !*on;
        changed = true;
    }
    changed
}

/// A titled group of settings rows. The title sits outside the surface, so the surface holds only rows.
pub fn group<R>(ui: &mut Ui, pal: &Palette, title: &str, help: &str, actions: impl FnOnce(&mut Ui), add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).text_style(TextStyle::Name("title".into())).color(pal.text()));
            if !help.is_empty() {
                ui.label(RichText::new(help).size(12.5).color(pal.sub()));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
    });
    ui.add_space(2.0);
    let out = surface(ui, pal, egui::Margin::symmetric(16, 4), |ui| {
        let gap = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing.y = 0.0;
        // Rows butt together; what they contain keeps its normal spacing.
        ui.spacing_mut().item_spacing.x = gap.x;
        add(ui)
    });
    ui.add_space(22.0);
    out
}

/// A clickable line that opens or closes the detail under it.
pub fn disclosure(ui: &mut Ui, pal: &Palette, open: &mut bool, title: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ui.spacing().interact_size.y), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
    let col = mix(pal.sub(), pal.text(), hover);
    let icon = if *open { egui_phosphor::regular::CARET_DOWN } else { egui_phosphor::regular::CARET_RIGHT };
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, icon, FontId::proportional(13.0), col);
    ui.painter().text(rect.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, title, FontId::proportional(14.0), col);
    if r.clicked() {
        *open = !*open;
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// egui sizes a slider's handle from the row height, which is far too big at 36 px.
pub fn slider(ui: &mut Ui, s: egui::Slider<'_>) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 22.0;
        ui.spacing_mut().slider_width = 160.0;
        ui.add(s)
    })
    .inner
}

pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, pal: &Palette, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    let h = ui.spacing().interact_size.y;
    let font = TextStyle::Button.resolve(ui.style());
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), pal.text()).size().x + 24.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let (outer, _) = ui.allocate_exact_size(vec2(total, h), Sense::hover());
    let rad = radius(ui);
    let inner_rad = CornerRadius::same(rad.nw.saturating_sub(3));
    ui.painter().rect_filled(outer, rad, pal.crust());
    let mut x = outer.left() + 3.0;
    let sel_idx = options.iter().position(|(v, _)| v == value).unwrap_or(0);
    // Animated selection pill.
    let target_x: f32 = outer.left() + 3.0 + widths[..sel_idx].iter().sum::<f32>();
    let id = ui.scope_id().with(("seg", options.len(), total as i32));
    let ax = ui.ctx().animate_value_with_time(id, target_x, 0.16);
    let pill = Rect::from_min_size(egui::pos2(ax, outer.top() + 3.0), vec2(widths[sel_idx], h - 6.0));
    ui.painter().rect_filled(pill, inner_rad, pal.surface1());
    for (i, (v, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(egui::pos2(x, outer.top()), vec2(widths[i], h));
        let resp = ui.interact(r, id.with(i), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() && *value != *v {
            *value = *v;
            changed = true;
        }
        let col = if i == sel_idx { pal.text() } else if resp.hovered() { pal.get("subtext1") } else { pal.sub() };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, font.clone(), col);
        x += widths[i];
    }
    changed
}

pub fn dot(ui: &mut Ui, color: Color32, tip: &str) {
    let (rect, resp) = ui.allocate_exact_size(vec2(10.0, ui.spacing().interact_size.y), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    if !tip.is_empty() {
        resp.on_hover_text(tip);
    }
}

pub fn chip(ui: &mut Ui, pal: &Palette, icon: Option<&str>, text: &str, tint: Color32) {
    let font = FontId::new(12.0, egui::FontFamily::Proportional);
    let s = match icon {
        Some(i) => format!("{i} {text}"),
        None => text.to_string(),
    };
    let galley = ui.painter().layout_no_wrap(s, font, tint);
    let size = vec2(galley.size().x + 14.0, 22.0);
    let (rect, _) = ui.allocate_exact_size(vec2(size.x, ui.spacing().interact_size.y), Sense::hover());
    let r = Rect::from_center_size(rect.center(), size);
    ui.painter().rect_filled(r, CornerRadius::same(11), mix(pal.base(), tint, if pal.dark { 0.14 } else { 0.12 }));
    ui.painter().galley(r.center() - galley.size() / 2.0, galley, tint);
}

pub fn label_caps(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(RichText::new(text).text_style(TextStyle::Name("label".into())).color(pal.sub()));
}

pub fn page_header(ui: &mut Ui, pal: &Palette, title: &str, sub: &str, actions: impl FnOnce(&mut Ui)) {
    ui.add_space(4.0);
    // Actions take their room first; the title and its line get what is left.
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 52.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        actions(ui);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.heading(RichText::new(title).color(pal.text()));
            ui.add(egui::Label::new(RichText::new(sub).color(pal.sub())).truncate());
        });
    });
    ui.add_space(14.0);
}

pub fn divider(ui: &mut Ui, pal: &Palette) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, mix(pal.base(), pal.surface0(), 0.9)));
}

/// A grouped surface: mantle fill, radius = control radius + padding (concentric).
pub fn panel<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    surface(ui, pal, egui::Margin::same(14), add)
}

fn surface<R>(ui: &mut Ui, pal: &Palette, margin: egui::Margin, add: impl FnOnce(&mut Ui) -> R) -> R {
    let r = radius(ui).nw.saturating_add(7);
    egui::Frame::new()
        .fill(pal.mantle())
        .corner_radius(CornerRadius::same(r))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32, mono: bool) -> Response {
    let mut te = egui::TextEdit::singleline(text).hint_text(hint).desired_width(width).margin(vec2(10.0, 6.0)).align(Align2::LEFT_CENTER);
    if mono {
        te = te.font(TextStyle::Monospace);
    }
    ui.add(te)
}

/// A fixed-width, left-aligned, truncating table cell.
pub fn cell(ui: &mut Ui, w: f32, text: RichText) -> Response {
    let h = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(vec2(w, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(w);
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}

/// One line of a popup menu, also usable as a plain list of choices. True when picked.
pub fn menu_item(ui: &mut Ui, pal: &Palette, icon: &str, label: &str, enabled: bool) -> bool {
    let font = TextStyle::Button.resolve(ui.style());
    let col = if enabled { pal.text() } else { pal.faint() };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, col);
    let w = (galley.size().x + 52.0).max(250.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, ui.spacing().interact_size.y), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && (resp.hovered() || resp.has_focus()) {
        ui.painter().rect_filled(rect, radius(ui), pal.surface0());
    }
    let tint = if enabled { pal.sub() } else { pal.faint() };
    ui.painter().text(rect.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), tint);
    ui.painter().galley(egui::pos2(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0), galley, col);
    enabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
