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

/// A labelled switch row: title + helper text on the left, switch on the right.
pub fn switch_row(ui: &mut Ui, pal: &Palette, on: &mut bool, title: &str, help: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).color(pal.text()));
            if !help.is_empty() {
                ui.label(RichText::new(help).small().color(pal.sub()));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = switch(ui, pal, on).changed();
        });
    });
    changed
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
    ui.painter().rect_filled(outer, rad, pal.mantle());
    let mut x = outer.left() + 3.0;
    let sel_idx = options.iter().position(|(v, _)| v == value).unwrap_or(0);
    // Animated selection pill.
    let target_x: f32 = outer.left() + 3.0 + widths[..sel_idx].iter().sum::<f32>();
    let id = ui.id().with(("seg", options.len(), total as i32));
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
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.heading(RichText::new(title).color(pal.text()));
            ui.label(RichText::new(sub).color(pal.sub()));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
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
    let pad: i8 = 14;
    let r = radius(ui).nw.saturating_add(pad as u8 / 2);
    egui::Frame::new()
        .fill(pal.mantle())
        .corner_radius(CornerRadius::same(r))
        .inner_margin(egui::Margin::same(pad))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32, mono: bool) -> Response {
    let mut te = egui::TextEdit::singleline(text).hint_text(hint).desired_width(width).margin(vec2(8.0, 6.0));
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

/// A clickable, left-aligned cell with a selected/hover background.
pub fn select_cell(ui: &mut Ui, pal: &Palette, w: f32, text: RichText, selected: bool) -> Response {
    let h = ui.spacing().interact_size.y;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let bg = if selected { pal.surface0() } else { pal.surface0().gamma_multiply(0.6 * t) };
    ui.painter().rect_filled(rect, radius(ui), bg);
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), w - 20.0, TextStyle::Monospace);
    ui.painter().galley(egui::pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0), galley, pal.text());
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
