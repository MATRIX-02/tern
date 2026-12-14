//! The Modules tab of the Prompt page: the prompt as a list of named parts,
//! each with plain-language settings.
use super::*;
use crate::modules::{self, Cat, join_style, parse_style, split_styled};

const TEXT_SEL: &str = "#text:";

/// Resolve a Starship colour word (palette key, ANSI name or #hex) for display.
fn resolve(app: &App, name: &str) -> Option<Color32> {
    if let Some(c) = hex_to_color(name) {
        return Some(c);
    }
    if let Some((_, v)) = app.prompt.palette().into_iter().find(|(k, _)| k == name) {
        return hex_to_color(&v);
    }
    let term = app.term_palette();
    let ansi = |i: u8| Some(term.ansi(i));
    match name {
        "black" => ansi(0),
        "red" => ansi(1),
        "green" => ansi(2),
        "yellow" => ansi(3),
        "blue" => ansi(4),
        "purple" | "magenta" => ansi(5),
        "cyan" => ansi(6),
        "white" => ansi(7),
        n if n.starts_with("bright-") => resolve(app, &n["bright-".len()..]),
        _ => None,
    }
}

fn style_color(app: &App, style: &str) -> Option<Color32> {
    parse_style(style).fg.and_then(|f| resolve(app, &f))
}

/// Colours offered as swatches: the prompt palette if there is one, else the ANSI names.
fn colour_choices(app: &App) -> Vec<(String, Color32)> {
    let pal = app.prompt.palette();
    let keys: Vec<String> = if pal.is_empty() {
        ["red", "green", "yellow", "blue", "purple", "cyan", "white"].iter().map(|s| s.to_string()).collect()
    } else {
        let accent: Vec<&str> = theme::ACCENTS.to_vec();
        let mut v: Vec<String> = pal.iter().map(|(k, _)| k.clone()).filter(|k| accent.contains(&k.as_str())).collect();
        v.extend(["text", "subtext0", "overlay1"].iter().filter(|k| pal.iter().any(|(p, _)| p == *k)).map(|s| s.to_string()));
        if v.is_empty() {
            pal.iter().map(|(k, _)| k.clone()).collect()
        } else {
            v
        }
    };
    keys.into_iter().filter_map(|k| resolve(app, &k).map(|c| (k, c))).collect()
}

/// Colour swatches and weight toggles for a style string. Returns the new style when it changes.
fn style_controls(app: &App, ui: &mut Ui, pal: &Palette, current: &str) -> Option<String> {
    let mut st = parse_style(current);
    let before = st.clone();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
        let (rect, r) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
        ui.painter().circle_stroke(rect.center(), 8.0, egui::Stroke::new(1.0, pal.faint()));
        ui.painter().line_segment([rect.center() + vec2(-5.0, 5.0), rect.center() + vec2(5.0, -5.0)], egui::Stroke::new(1.0, pal.faint()));
        if st.fg.is_none() {
            ui.painter().circle_stroke(rect.center(), 12.0, egui::Stroke::new(2.0, pal.text()));
        }
        if r.on_hover_text("Default colour").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            st.fg = None;
        }
        let choices = colour_choices(app);
        let named = st.fg.as_ref().is_some_and(|f| choices.iter().any(|(n, _)| n == f));
        for (name, c) in choices {
            if swatch(ui, pal, c, st.fg.as_deref() == Some(name.as_str()), &name).clicked() {
                st.fg = Some(name);
            }
        }
        // Any other colour, outlined when one is in use.
        ui.add_space(6.0);
        let mut c = st.fg.as_deref().and_then(|f| resolve(app, f)).unwrap_or(pal.surface1());
        ui.scope(|ui| {
            ui.spacing_mut().interact_size = vec2(34.0, 24.0);
            let r = egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque);
            if st.fg.is_some() && !named {
                ui.painter().rect_stroke(r.rect.expand(2.0), CornerRadius::same(7), egui::Stroke::new(2.0, pal.text()), egui::StrokeKind::Outside);
            }
            if r.on_hover_text("Any colour").changed() {
                st.fg = Some(color_to_hex(c));
            }
        });
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (on, label) in [(&mut st.bold, "Bold"), (&mut st.italic, "Italic"), (&mut st.dimmed, "Dim"), (&mut st.underline, "Underline")] {
            let fill = if *on { mix(pal.surface0(), pal.accent, 0.35) } else { pal.surface0() };
            let r = ui.add(egui::Button::new(RichText::new(label).color(if *on { pal.text() } else { pal.sub() })).fill(fill).min_size(vec2(64.0, 30.0)));
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *on = !*on;
            }
        }
    });
    (st != before).then(|| join_style(&st))
}

/// A setting that needs more room than a row: hairline, title, then the controls underneath.
fn block<R>(ui: &mut Ui, pal: &Palette, title: &str, reset: Option<&mut bool>, add: impl FnOnce(&mut Ui) -> R) -> R {
    hairline(ui, pal);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.set_min_height(ui.spacing().interact_size.y);
        ui.label(RichText::new(title).color(pal.text()));
        if let Some(reset) = reset {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                *reset = kit::icon_button(ui, pal, ic::ARROW_COUNTER_CLOCKWISE, "Back to Starship's default").clicked();
            });
        }
    });
    let out = add(ui);
    ui.add_space(14.0);
    out
}

fn hairline(ui: &mut Ui, pal: &Palette) {
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(line.x_range(), line.top(), egui::Stroke::new(1.0, theme::hairline(pal)));
}

/// What a literal token shows, its style, and whether the style is written without brackets
/// (`╭─(bold green)`), which Starship treats as hidden text.
fn text_parts(t: &str) -> (String, String, bool) {
    if let Some((text, style)) = split_styled(t) {
        return (text, style, false);
    }
    let tt = t.trim_end();
    match tt.rfind('(') {
        Some(open) if open > 0 && tt.ends_with(')') => (t[..open].to_string(), tt[open + 1..tt.len() - 1].to_string(), true),
        _ => (t.to_string(), String::new(), false),
    }
}

/// The style a part is really drawn with: its own option, or the one written into its layout.
fn shown_style(app: &App, module: &str) -> String {
    let get = |k: &str| app.prompt.table(module).and_then(|t| t.get(k)).and_then(|v| v.as_str()).map(String::from);
    if let Some(l) = get("format") {
        if let Some(r) = modules::layout_style(&l) {
            return l[r].to_string();
        }
    }
    get(if module == "username" { "style_user" } else { "style" }).unwrap_or_else(|| modules::default_style(module).into())
}

fn key_of(i: usize, t: &Token) -> String {
    match t {
        Token::Module(m) => m.clone(),
        Token::Text(_) => format!("{TEXT_SEL}{i}"),
    }
}

/// Where the selected part is in the prompt.
fn selected_index(app: &App, tokens: &[Token]) -> Option<usize> {
    let sel = app.sel_module.as_deref()?;
    let top = sel.split('.').next().unwrap_or(sel);
    tokens.iter().enumerate().position(|(i, t)| {
        let k = key_of(i, t);
        k == sel || k == top
    })
}

fn move_token(app: &mut App, tokens: &mut Vec<Token>, from: usize, to: usize) {
    let t = tokens.remove(from);
    app.sel_module = Some(key_of(to, &t));
    tokens.insert(to, t);
}

/// The editor: parts in prompt order on the left, the selected part's settings on the right.
/// Both columns fill the height and scroll on their own, so the preview never leaves the screen.
pub(super) fn prompt_modules(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let mut tokens = app.prompt.tokens();
    let before = tokens.clone();
    if selected_index(app, &tokens).is_none() {
        app.sel_module = tokens.iter().enumerate().find(|(_, t)| matches!(t, Token::Module(m) if m != "line_break")).map(|(i, t)| key_of(i, t));
    }

    let mut full = ui.available_rect_before_wrap();
    // On a tall window, stop where the content does instead of drawing two empty columns.
    full.max.y = full.max.y.min(full.top() + (ROW * tokens.len() as f32 + 12.0).max(640.0));
    ui.allocate_rect(full, Sense::hover());
    let list_w = (full.width() * 0.38).clamp(270.0, 400.0);
    let (left, right) = full.split_left_right_at_x(full.left() + list_w);
    let right = egui::Rect::from_min_max(right.min + vec2(12.0, 0.0), right.max);
    let rad = CornerRadius::same(kit::radius(ui).nw.saturating_add(7));
    for r in [left, right] {
        ui.painter().rect_filled(r, rad, pal.mantle());
    }

    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(left.shrink(6.0)));
    parts_list(app, &mut lui, &pal, &mut tokens);

    let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(right.shrink2(vec2(0.0, 6.0))));
    let salt = app.sel_module.clone().unwrap_or_default();
    egui::ScrollArea::vertical().id_salt(("inspector", salt, app.module_picker)).auto_shrink([false, false]).show(&mut rui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if app.module_picker {
                picker(app, ui, &pal, &mut tokens);
            } else {
                inspector(app, ui, &pal, &mut tokens);
            }
        });
    });

    if tokens != before {
        app.prompt.set_tokens(&tokens);
    }
}

// ── The list ──────────────────────────────────────────────────────────────────

const ROW: f32 = 38.0;

fn parts_list(app: &mut App, ui: &mut Ui, pal: &Palette, tokens: &mut Vec<Token>) {
    egui::ScrollArea::vertical().id_salt("parts").auto_shrink([false, false]).show(ui, |ui| {
        let n = tokens.len();
        if n == 0 {
            ui.add_space(12.0);
            ui.label(RichText::new("  Your prompt is empty. Use Add a part to start it.").color(pal.sub()));
            return;
        }
        let (list, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW * n as f32), Sense::hover());
        let motion = if app.cfg.appearance.motion { 0.16 } else { 0.0 };

        // The row being dragged and where in the row it was grabbed, so it stays under the pointer.
        let drag_id = ui.scope_id().with("part-drag");
        let mut drag: Option<(usize, f32)> = ui.data(|d| d.get_temp::<Option<(usize, f32)>>(drag_id)).flatten().filter(|(i, _)| *i < n);
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            drag = None;
        }
        let pointer = ui.ctx().pointer_latest_pos();
        let last = ROW * (n - 1) as f32;
        let floating = drag.zip(pointer).map(|((i, grab), p)| (i, (p.y - grab - list.top()).clamp(-10.0, last + 10.0)));
        let target = floating.map(|(_, y)| ((y / ROW).round().max(0.0) as usize).min(n - 1));
        if let (Some(_), Some(p)) = (drag, pointer) {
            let clip = ui.clip_rect();
            let d = if p.y < clip.top() + 24.0 { 8.0 } else if p.y > clip.bottom() - 24.0 { -8.0 } else { 0.0 };
            if d != 0.0 {
                ui.scroll_with_delta(vec2(0.0, d));
                ui.ctx().request_repaint();
            }
        }

        // Paint the dragged row last so it floats above the others.
        let mut order: Vec<usize> = (0..n).collect();
        if let Some((d, _)) = floating {
            order.retain(|i| *i != d);
            order.push(d);
        }
        let mut drop = None;
        for i in order {
            let key = key_of(i, &tokens[i]);
            // The same part keeps the same id when it moves, so it glides from where it was.
            let same = tokens[..i].iter().filter(|t| **t == tokens[i]).count();
            let id = ui.scope_id().with(("part", crate::prompt::join_format(&tokens[i..=i]), same));
            let is_dragged = floating.is_some_and(|(d, _)| d == i);
            let y = match (floating, target) {
                (Some((d, y)), _) if d == i => ui.ctx().animate_value_with_time(id.with("y"), y, 0.0),
                (Some((d, _)), Some(t)) => {
                    let slot = if d < i && i <= t { i - 1 } else if t <= i && i < d { i + 1 } else { i };
                    ui.ctx().animate_value_with_time(id.with("y"), slot as f32 * ROW, motion)
                }
                _ => ui.ctx().animate_value_with_time(id.with("y"), i as f32 * ROW, motion),
            };
            let rect = egui::Rect::from_min_size(list.min + vec2(0.0, y), vec2(list.width(), ROW)).shrink2(vec2(0.0, 1.0));
            let r = ui.interact(rect, id, Sense::click_and_drag());
            let sel = app.sel_module.as_deref() == Some(key.as_str()) && !app.module_picker;
            let hover = ui.ctx().animate_bool_with_time(id.with("hover"), r.hovered() && drag.is_none(), 0.1);
            let rad = CornerRadius::same(kit::radius(ui).nw.saturating_add(1));
            if is_dragged {
                let shadow = egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(if pal.dark { 120 } else { 45 }) };
                ui.painter().add(shadow.as_shape(rect, rad));
                ui.painter().rect_filled(rect, rad, pal.surface1());
            } else if sel {
                ui.painter().rect_filled(rect, rad, mix(pal.surface0(), pal.accent, 0.28));
            } else if hover > 0.0 {
                ui.painter().rect_filled(rect, rad, pal.surface0().gamma_multiply(0.7 * hover));
            }
            part_row(app, ui, pal, &tokens[i], rect, hover.max(if sel || is_dragged { 1.0 } else { 0.0 }), id);

            if r.drag_started() {
                let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(rect.center());
                drag = Some((i, origin.y - rect.top()));
                app.sel_module = Some(key);
                app.module_picker = false;
            } else if r.drag_stopped() {
                if let (Some((d, _)), Some(t)) = (drag.take(), target) {
                    drop = Some((d, t));
                }
            } else if r.clicked() {
                app.sel_module = Some(key);
                app.module_picker = false;
            }
            r.on_hover_cursor(if drag.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::PointingHand });
            if sel && ui.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("show-selected-part"))).is_some() {
                ui.scroll_to_rect(rect, None);
            }
        }
        ui.data_mut(|d| d.insert_temp(drag_id, drag));
        if let Some((from, to)) = drop {
            if from != to {
                move_token(app, tokens, from, to);
            }
        }
    });
}

fn part_row(app: &mut App, ui: &mut Ui, pal: &Palette, t: &Token, rect: egui::Rect, active: f32, id: egui::Id) {
    let p = ui.painter().clone();
    // Prompt colours are made for a dark terminal, so deepen them on a light theme.
    let on_panel = |c: Color32| if pal.dark { c } else { mix(c, Color32::BLACK, 0.38) };
    let mid = |x: f32| egui::pos2(rect.left() + x, rect.center().y);
    let left = egui::Align2::LEFT_CENTER;
    p.text(mid(8.0), left, ic::DOTS_SIX_VERTICAL, egui::FontId::proportional(15.0), pal.faint().gamma_multiply(0.45 + 0.55 * active));
    let label = |s: &str, font: egui::FontId, col: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(s.to_string(), font, col);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 100.0);
        let g = p.layout_job(job);
        p.galley(egui::pos2(rect.left() + 58.0, rect.center().y - g.size().y / 2.0), g, col);
    };
    match t {
        Token::Module(name) if name == "line_break" => {
            p.text(mid(32.0), left, modules::icon(name), egui::FontId::proportional(16.0), pal.faint());
            label("New line", egui::FontId::proportional(13.0), pal.faint());
            p.hline((rect.left() + 122.0)..=(rect.right() - 12.0), rect.center().y, egui::Stroke::new(1.0, theme::hairline(pal)));
        }
        Token::Module(name) => {
            let on = app.prompt.enabled(name);
            let tint = style_color(app, &shown_style(app, name)).map(on_panel).unwrap_or(pal.sub());
            p.text(mid(32.0), left, modules::icon(name), egui::FontId::proportional(17.0), if on { tint } else { pal.faint().gamma_multiply(0.6) });
            // Its own words go around the name as they do in the prompt: "via Git branch".
            let words = layout_of(app, name).filter(|_| name != "character").map(|l| modules::words(&l)).unwrap_or_default();
            let word = |l: &str| words.iter().find(|w| w.label == l).map(|w| w.text.trim().to_string()).unwrap_or_default();
            let mut job = egui::text::LayoutJob::default();
            let mut add = |s: String, font: egui::FontId, color: Color32| job.append(&s, 0.0, egui::TextFormat { font_id: font, color, valign: Align::Center, ..Default::default() });
            let nerd = egui::FontId::new(13.0, egui::FontFamily::Name("nerd".into()));
            let quiet = if on { pal.sub() } else { pal.faint() };
            let (before, after) = (word(modules::BEFORE), word(modules::AFTER));
            if !before.is_empty() {
                add(format!("{before} "), nerd.clone(), quiet);
            }
            add(modules::label(name), egui::FontId::proportional(14.0), if on { pal.text() } else { pal.faint() });
            if !after.is_empty() {
                add(format!(" {after}"), nerd, quiet);
            }
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 100.0);
            let g = p.layout_job(job);
            p.galley(egui::pos2(rect.left() + 58.0, rect.center().y - g.size().y / 2.0), g, pal.text());
            let eye = egui::Rect::from_min_max(egui::pos2(rect.right() - 38.0, rect.top()), rect.max);
            let r = ui.interact(eye, id.with("eye"), Sense::click());
            let h = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
            let alpha = if on { 0.35 + 0.65 * active } else { 1.0 };
            let icon = if on { ic::EYE } else { ic::EYE_SLASH };
            p.text(eye.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(16.0), mix(pal.faint(), pal.text(), h).gamma_multiply(alpha));
            let tip = if on { "Hide this part. Its settings are kept" } else { "Show this part" };
            if r.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.prompt.set_enabled(name, !on);
            }
        }
        Token::Text(t) => {
            let (text, style, broken) = text_parts(t);
            p.text(mid(32.0), left, ic::TEXT_T, egui::FontId::proportional(16.0), pal.faint());
            let c = if broken { pal.text() } else { style_color(app, &style).map(on_panel).unwrap_or(pal.text()) };
            if text.trim().is_empty() {
                label("Space", egui::FontId::proportional(13.0), pal.faint());
            } else {
                label(&text, egui::FontId::new(15.0, egui::FontFamily::Name("nerd".into())), c);
            }
            if broken {
                p.text(egui::pos2(rect.right() - 19.0, rect.center().y), egui::Align2::CENTER_CENTER, ic::WARNING, egui::FontId::proportional(15.0), pal.warn());
            }
        }
    }
}

// ── Adding a part ─────────────────────────────────────────────────────────────

fn picker(app: &mut App, ui: &mut Ui, pal: &Palette, tokens: &mut Vec<Token>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Add a part").size(17.0).family(egui::FontFamily::Name("semibold".into())).color(pal.text()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if kit::icon_button(ui, pal, ic::X, "Close").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                app.module_picker = false;
            }
        });
    });
    ui.label(RichText::new("It goes in after the selected part. Drag it anywhere from there.").small().color(pal.sub()));
    ui.add_space(4.0);
    let w = ui.available_width();
    let r = kit::text_field(ui, &mut app.new_module, "Search, e.g. git, python, battery", w, false);
    if ui.memory(|m| m.focused().is_none()) {
        r.request_focus();
    }
    let mut pick: Option<Token> = None;
    let q = app.new_module.trim().to_lowercase();
    let present: Vec<&str> = tokens.iter().filter_map(|t| if let Token::Module(m) = t { Some(m.as_str()) } else { None }).collect();
    let item = |ui: &mut Ui, icon: &str, label: &str, about: &str| {
        let r = ui.add(egui::Button::new(RichText::new(format!("{icon}  {label}")).color(pal.text())).fill(pal.surface0()).min_size(vec2(0.0, 34.0)));
        r.on_hover_text(about).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    };
    if q.is_empty() {
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if item(ui, ic::TEXT_T, "Text or symbol", "Fixed characters, like ╭─ or a space") {
                pick = Some(Token::Text(" ".into()));
            }
            if item(ui, ic::ARROW_ELBOW_DOWN_LEFT, "New line", "What follows starts on the next line") {
                pick = Some(Token::Module("line_break".into()));
            }
        });
    }
    let mut any = false;
    for cat in Cat::ALL {
        let items: Vec<&modules::Info> = modules::MODULES
            .iter()
            .filter(|m| m.cat == cat && m.name != "line_break" && !present.contains(&m.name))
            .filter(|m| q.is_empty() || m.label.to_lowercase().contains(&q) || m.name.contains(&q) || m.about.to_lowercase().contains(&q))
            .collect();
        if items.is_empty() {
            continue;
        }
        any = true;
        ui.add_space(12.0);
        kit::label_caps(ui, pal, cat.label());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for m in items {
                if item(ui, m.icon, m.label, m.about) {
                    pick = Some(Token::Module(m.name.to_string()));
                }
            }
        });
    }
    // Any other Starship module by its exact name.
    let exact = !q.is_empty() && modules::info(&q).is_none() && q.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !any && !q.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("Nothing here by that name, or it's already in your prompt.").color(pal.sub()));
    }
    if exact && !any && kit::button(ui, pal, Kind::Ghost, Some(ic::PUZZLE_PIECE), &format!("Add Starship module “{q}”")).clicked() {
        pick = Some(Token::Module(q.clone()));
    }
    if let Some(t) = pick {
        let at = selected_index(app, tokens).map(|i| i + 1).unwrap_or(tokens.len());
        if let Token::Module(m) = &t {
            // Some parts are off until told otherwise; adding one means you want to see it.
            if m != "line_break" && !app.prompt.enabled(m) {
                app.prompt.set_enabled(m, true);
            }
        }
        app.sel_module = Some(key_of(at, &t));
        tokens.insert(at, t);
        app.module_picker = false;
        ui.data_mut(|d| d.insert_temp(egui::Id::unique("show-selected-part"), true));
    }
}

// ── Settings for the selected part ────────────────────────────────────────────

fn inspector(app: &mut App, ui: &mut Ui, pal: &Palette, tokens: &mut Vec<Token>) {
    let Some(sel) = app.sel_module.clone() else { return };
    let at = selected_index(app, tokens);
    let is_text = sel.starts_with(TEXT_SEL);
    let sub = !is_text && sel.contains('.');
    let (icon, title, about) = if is_text {
        (ic::TEXT_T, "Text or symbol".to_string(), "Fixed characters, like ╭─ or a space.".to_string())
    } else {
        let about = modules::info(&sel).map(|i| i.about.to_string()).unwrap_or_else(|| format!("Starship module “{sel}”"));
        (modules::icon(&sel), modules::label(&sel), about)
    };

    ui.horizontal(|ui| {
        if sub && kit::icon_button(ui, pal, ic::ARROW_LEFT, "Back").clicked() {
            app.sel_module = sel.rsplit_once('.').map(|(p, _)| p.to_string());
        }
        ui.label(RichText::new(icon).size(22.0).color(pal.accent));
        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(title).size(17.0).family(egui::FontFamily::Name("semibold".into())).color(pal.text()));
            ui.add(egui::Label::new(RichText::new(about).small().color(pal.sub())).truncate());
        });
    });
    ui.add_space(6.0);

    ui.spacing_mut().item_spacing.y = 4.0;
    if is_text {
        if let Some((i, Token::Text(t))) = at.and_then(|i| Some((i, tokens.get(i).cloned()?))) {
            if let Some(new) = text_settings(app, ui, pal, &t) {
                tokens[i] = Token::Text(new);
            }
        }
    } else if sel == "line_break" {
        ui.label(RichText::new("Everything after this starts on the next line. There is nothing else to set.").color(pal.sub()));
        ui.add_space(8.0);
    } else {
        module_settings(app, ui, pal, &sel);
    }

    // Moving without a mouse drag, and removing.
    if let (Some(i), false) = (at, sub) {
        hairline(ui, pal);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_enabled_ui(i > 0, |ui| {
                if kit::button(ui, pal, Kind::Ghost, Some(ic::ARROW_UP), "Move up").clicked() {
                    move_token(app, tokens, i, i - 1);
                }
            });
            ui.add_enabled_ui(i + 1 < tokens.len(), |ui| {
                if kit::button(ui, pal, Kind::Ghost, Some(ic::ARROW_DOWN), "Move down").clicked() {
                    move_token(app, tokens, i, i + 1);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = kit::button(ui, pal, Kind::Danger, Some(ic::TRASH), "Remove");
                if r.on_hover_text("Takes it out of the prompt. Its settings stay in starship.toml").clicked() {
                    tokens.remove(i);
                    let next = i.min(tokens.len().saturating_sub(1));
                    app.sel_module = tokens.get(next).map(|t| key_of(next, t));
                }
            });
        });
    }
}

fn module_settings(app: &mut App, ui: &mut Ui, pal: &Palette, module: &str) {
    let (current, nested) = app.prompt.options(module);
    let get = |k: &str| current.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    let text_of = |k: &str| match get(k) {
        Some(Scalar::Str(s)) => Some(s),
        _ => None,
    };
    let layout = text_of("format");
    let sub = module.contains('.');
    let mut set: Vec<(String, Scalar)> = vec![];
    let mut del: Vec<String> = vec![];

    if !sub {
        let mut on = app.prompt.enabled(module);
        if kit::switch_row(ui, pal, &mut on, "Show in prompt", "") {
            app.prompt.set_enabled(module, on);
        }
    }

    if module != "character" {
        if let Some(l) = layout_of(app, module) {
            if let Some(new) = word_rows(ui, pal, module, &l) {
                set.push(("format".into(), Scalar::Str(new)));
            }
        }
    }

    for opt in modules::suggested(module) {
        let is_set = get(opt.key).is_some();
        match opt.kind {
            modules::Kind::Style => {
                // A colour written into the layout wins over the style option, so edit the one that counts.
                let inline = layout.as_ref().and_then(|l| modules::layout_style(l).map(|r| (l.clone(), r)));
                let cur = match &inline {
                    Some((l, r)) => l[r.clone()].to_string(),
                    None => text_of(opt.key).unwrap_or_else(|| modules::default_style(module).into()),
                };
                let mut reset = false;
                let new = block(ui, pal, opt.label, (is_set && inline.is_none()).then_some(&mut reset), |ui| style_controls(app, ui, pal, &cur));
                match (new, inline) {
                    (Some(s), Some((mut l, r))) => {
                        l.replace_range(r, &s);
                        set.push(("format".into(), Scalar::Str(l)));
                    }
                    // Nothing picked means plain text, which Starship calls "none". Reset brings its default back.
                    (Some(s), None) if s.is_empty() => set.push((opt.key.into(), Scalar::Str("none".into()))),
                    (Some(s), None) => set.push((opt.key.into(), Scalar::Str(s))),
                    _ => {}
                }
                if reset {
                    del.push(opt.key.into());
                }
            }
            modules::Kind::Format if opt.key == "format" => {} // under More options
            modules::Kind::Format => {
                // The prompt arrow: a symbol with its own colour.
                let fallback = if opt.key == "error_symbol" { "[❯](bold red)" } else { "[❯](bold green)" };
                let val = text_of(opt.key).unwrap_or_else(|| fallback.into());
                let mut reset = false;
                let new = block(ui, pal, opt.label, is_set.then_some(&mut reset), |ui| ui.push_id(opt.key, |ui| styled_text(app, ui, pal, &val)).inner);
                if let Some(s) = new {
                    set.push((opt.key.into(), Scalar::Str(s)));
                }
                if reset {
                    del.push(opt.key.into());
                }
            }
            // A layout without $symbol never shows it.
            modules::Kind::Symbol if opt.key == "symbol" && layout.as_ref().is_some_and(|l| !l.contains("$symbol")) => {}
            _ => {
                kit::row(ui, pal, opt.label, opt.help, |ui| {
                    match opt.kind {
                        modules::Kind::Bool => {
                            let mut b = match get(opt.key) {
                                Some(Scalar::Bool(b)) => b,
                                _ => modules::bool_default(module, opt.key),
                            };
                            if kit::switch(ui, pal, &mut b).changed() {
                                set.push((opt.key.into(), Scalar::Bool(b)));
                            }
                        }
                        modules::Kind::Number => {
                            // Empty means Starship's default; only whole numbers are written.
                            let mut s = match get(opt.key) {
                                Some(Scalar::Int(i)) => i.to_string(),
                                Some(Scalar::Float(f)) => (f as i64).to_string(),
                                _ => String::new(),
                            };
                            if kit::text_field(ui, &mut s, "default", 80.0, false).changed() {
                                let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
                                match digits.parse::<i64>() {
                                    Ok(n) => set.push((opt.key.into(), Scalar::Int(n))),
                                    Err(_) => del.push(opt.key.into()),
                                }
                            }
                        }
                        _ => {
                            let mut s = text_of(opt.key).unwrap_or_default();
                            let w = if opt.kind == modules::Kind::Symbol { 90.0 } else { 180.0 };
                            if nerd_field(ui, &mut s, "default", w).changed() {
                                if s.is_empty() { del.push(opt.key.into()) } else { set.push((opt.key.into(), Scalar::Str(s))) }
                            }
                        }
                    }
                    if is_set {
                        reset_button(ui, pal, opt.key, &mut del);
                    }
                });
            }
        }
    }

    // Everything else in the file, one level deeper.
    let known: Vec<&str> = modules::suggested(module).iter().map(|o| o.key).collect();
    let others: Vec<(String, Scalar)> = current.iter().filter(|(k, _)| !known.contains(&k.as_str()) && k != "disabled").cloned().collect();
    let more_id = egui::Id::unique("prompt-more-options");
    let mut open = sub || ui.data(|d| d.get_temp(more_id)).unwrap_or(false);
    if !sub {
        hairline(ui, pal);
        kit::disclosure(ui, pal, &mut open, "More options");
        ui.data_mut(|d| d.insert_temp(more_id, open));
    }
    if open {
        if known.contains(&"format") {
            let mut s = layout.clone().unwrap_or_default();
            let mut reset = false;
            block(ui, pal, "Layout", layout.is_some().then_some(&mut reset), |ui| {
                ui.label(RichText::new("What this part prints. Starship fills in the $names; [text](bold green) colours text.").small().color(pal.sub()));
                let w = ui.available_width();
                if nerd_field(ui, &mut s, "Starship's default", w).changed() {
                    if s.is_empty() { del.push("format".into()) } else { set.push(("format".into(), Scalar::Str(s.clone()))) }
                }
            });
            if reset {
                del.push("format".into());
            }
        }
        for (k, v) in others {
            kit::row(ui, pal, &modules::humanize(&k), "", |ui| {
                match v {
                    Scalar::Str(mut s) => {
                        if nerd_field(ui, &mut s, "", 200.0).changed() {
                            set.push((k.clone(), Scalar::Str(s)));
                        }
                    }
                    Scalar::Bool(mut b) => {
                        if kit::switch(ui, pal, &mut b).changed() {
                            set.push((k.clone(), Scalar::Bool(b)));
                        }
                    }
                    Scalar::Int(mut i) => {
                        if ui.add(egui::DragValue::new(&mut i)).changed() {
                            set.push((k.clone(), Scalar::Int(i)));
                        }
                    }
                    Scalar::Float(mut f) => {
                        if ui.add(egui::DragValue::new(&mut f).speed(0.1)).changed() {
                            set.push((k.clone(), Scalar::Float(f)));
                        }
                    }
                }
                reset_button(ui, pal, &k, &mut del);
            });
        }
        for n in nested {
            let name = modules::humanize(n.rsplit('.').next().unwrap_or(&n));
            kit::row(ui, pal, &name, "", |ui| {
                if kit::button(ui, pal, Kind::Secondary, None, "Edit").clicked() {
                    app.sel_module = Some(n);
                }
            });
        }
        kit::row(ui, pal, "Add a setting", "By its name in Starship's docs", |ui| {
            let ready = !app.new_option.trim().is_empty();
            ui.add_enabled_ui(ready, |ui| {
                if kit::button(ui, pal, Kind::Secondary, None, "Add").clicked() {
                    let k = std::mem::take(&mut app.new_option).trim().to_string();
                    let v = if k.starts_with("show_") || k.ends_with("_only") { Scalar::Bool(false) } else { Scalar::Str(String::new()) };
                    set.push((k, v));
                }
            });
            kit::text_field(ui, &mut app.new_option, "name", 160.0, true);
        });
        if !sub && kit::button(ui, pal, Kind::Ghost, Some(ic::ARROW_SQUARE_OUT), "Every option, in Starship's docs").clicked() {
            let _ = open::that(format!("https://starship.rs/config/#{}", module.replace('_', "-")));
        }
        ui.add_space(8.0);
    }

    for (k, v) in set {
        app.prompt.set_option(module, &k, &v);
    }
    for k in del {
        app.prompt.remove_option(module, &k);
    }
}

/// The layout a part is drawn with: its own, or Starship's default.
fn layout_of(app: &App, module: &str) -> Option<String> {
    let own = app.prompt.table(module).and_then(|t| t.get("format")).and_then(|v| v.as_str()).map(String::from);
    own.or_else(|| modules::default_layout(module).map(String::from))
}

/// A word being edited: which one, and whether a space sits on each side of it.
/// The spaces keep parts apart. They aren't shown in the field, and come back when it is written.
#[derive(Clone)]
struct WordField {
    slot: usize,
    label: String,
    lead: bool,
    trail: bool,
}

impl WordField {
    fn new(w: &modules::Word) -> Self {
        let (blank, after) = (w.text.trim().is_empty(), w.label == modules::AFTER);
        Self {
            slot: w.slot,
            label: w.label.clone(),
            lead: if blank { after } else { w.text.starts_with(' ') },
            trail: w.text.ends_with(' ') || w.text.is_empty() && !after,
        }
    }

    fn shown<'a>(&self, text: &'a str) -> &'a str {
        if text.trim_matches(' ').is_empty() && text.len() <= 1 {
            return "";
        }
        let t = if self.lead { text.strip_prefix(' ').unwrap_or(text) } else { text };
        if self.trail { t.strip_suffix(' ').unwrap_or(t) } else { t }
    }

    fn written(&self, shown: &str) -> String {
        let space = |on: bool| if on { " " } else { "" };
        if shown.is_empty() {
            // Without a word, the part still needs its gap to the next one.
            return space(self.trail && self.label == modules::AFTER).into();
        }
        format!("{}{shown}{}", space(self.lead), space(self.trail))
    }
}

/// The words around and inside a part, such as the "via" before a branch. Returns the new layout when one changes.
fn word_rows(ui: &mut Ui, pal: &Palette, module: &str, layout: &str) -> Option<String> {
    let words = modules::words(layout);
    // While one is being typed in, the rows stay as they were, so clearing a word doesn't take its field away.
    let id = egui::Id::unique(("prompt-words", module));
    let held: Option<Vec<WordField>> = ui.data(|d| d.get_temp(id));
    let fields = held.unwrap_or_else(|| words.iter().map(WordField::new).collect());
    let (mut new, mut focused) = (None, false);
    for f in &fields {
        let text = modules::word_at(layout, f.slot);
        let mut s = f.shown(&text).to_string();
        let help = match f.label.as_str() {
            modules::BEFORE => "Like on, at or via",
            _ => "",
        };
        kit::row(ui, pal, &f.label, help, |ui| {
            let r = nerd_field(ui, &mut s, "none", if f.label == "Symbol" { 90.0 } else { 180.0 });
            focused |= r.has_focus();
            if r.changed() {
                new = Some(modules::set_word(layout, f.slot, &f.written(&s)));
            }
        });
    }
    ui.data_mut(|d| {
        if focused {
            d.insert_temp(id, fields);
        } else {
            d.remove::<Vec<WordField>>(id);
        }
    });
    new
}

/// Sits to the left of a row's control, so the controls keep one right edge.
fn reset_button(ui: &mut Ui, pal: &Palette, key: &str, del: &mut Vec<String>) {
    if kit::icon_button(ui, pal, ic::ARROW_COUNTER_CLOCKWISE, "Back to Starship's default").clicked() {
        del.push(key.into());
    }
}

/// A text field in the prompt's own font, so Nerd Font symbols are readable.
fn nerd_field(ui: &mut Ui, s: &mut String, hint: &str, w: f32) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(s)
            .hint_text(hint)
            .desired_width(w)
            .margin(vec2(10.0, 6.0))
            .align(egui::Align2::LEFT_CENTER)
            .font(egui::FontId::new(14.0, egui::FontFamily::Name("nerd".into()))),
    )
}

/// Edit `[text](style)` as a text field plus colour controls. Returns the new format when it changes.
fn styled_text(app: &App, ui: &mut Ui, pal: &Palette, value: &str) -> Option<String> {
    let (mut text, mut style, broken) = text_parts(value);
    let tail = if split_styled(value).is_some() { &value[value.trim_end().len()..] } else { "" };
    let edited = nerd_field(ui, &mut text, "nothing", 220.0).changed();
    ui.add_space(6.0);
    let restyled = style_controls(app, ui, pal, if broken { "" } else { &style });
    if !edited && restyled.is_none() {
        return None;
    }
    if broken && restyled.is_none() {
        return Some(format!("{text}({style})"));
    }
    if let Some(s) = restyled {
        style = s;
    }
    Some(if style.trim().is_empty() { text } else { format!("[{text}]({style}){tail}") })
}

/// Settings for a literal piece of the prompt. Returns the new token text when edited.
fn text_settings(app: &App, ui: &mut Ui, pal: &Palette, t: &str) -> Option<String> {
    let (text, style, broken) = text_parts(t);
    let mut fixed = None;
    if broken {
        egui::Frame::new().fill(mix(pal.base(), pal.warn(), 0.12)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("This is meant to be “{style}”, but the brackets Starship needs are missing, so it has no colour.")).color(pal.text()));
            ui.add_space(4.0);
            if kit::button(ui, pal, Kind::Secondary, Some(ic::MAGIC_WAND), &format!("Make it {style}")).clicked() {
                fixed = Some(format!("[{text}]({style})"));
            }
        });
        ui.add_space(8.0);
    }
    let edited = block(ui, pal, "Text", None, |ui| styled_text(app, ui, pal, t));
    fixed.or(edited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_a_word_keeps_the_gaps_between_parts() {
        // Each keystroke is written to the layout and read back, as the editor does.
        let typed = |layout: &str, label: &str, steps: &[&str]| {
            let w = modules::words(layout).into_iter().find(|w| w.label == label).unwrap();
            let f = WordField::new(&w);
            steps.iter().fold(layout.to_string(), |l, s| {
                let l = modules::set_word(&l, f.slot, &f.written(s));
                assert_eq!(f.shown(&modules::word_at(&l, f.slot)), *s, "{l:?}");
                l
            })
        };
        let (b, a) = (modules::BEFORE, modules::AFTER);
        assert_eq!(typed("via [$x]($style)", b, &["vi", "", "o", "on", "on ", "on m"]), "on m [$x]($style)");
        assert_eq!(typed("via [$x]($style)", b, &[""]), "[$x]($style)");
        assert_eq!(typed("[$x]($style) ", b, &["a"]), "a [$x]($style) ");
        assert_eq!(typed("[$x]($style) ", a, &["i", "in"]), "[$x]($style) in ");
        assert_eq!(typed("[$x]($style) in ", a, &[""]), "[$x]($style) ");
    }
}
