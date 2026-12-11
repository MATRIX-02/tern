//! The Modules tab of the Prompt page: the prompt as a list of named parts,
//! each with plain-language settings.
use super::*;
use crate::modules::{self, Cat, Style, join_style, parse_style, split_styled};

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

/// Swatches plus weight toggles; returns the new style string when changed.
fn style_editor(app: &App, ui: &mut Ui, pal: &Palette, id: &str, current: &str) -> Option<String> {
    let mut st: Style = parse_style(current);
    let before = st.clone();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
        for (name, c) in colour_choices(app) {
            if swatch(ui, pal, c, st.fg.as_deref() == Some(name.as_str()), &name).clicked() {
                st.fg = Some(name);
            }
        }
        let (rect, r) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
        ui.painter().circle_stroke(rect.center(), 8.0, egui::Stroke::new(1.0, pal.faint()));
        ui.painter().line_segment([rect.center() + vec2(-5.0, 5.0), rect.center() + vec2(5.0, -5.0)], egui::Stroke::new(1.0, pal.faint()));
        if st.fg.is_none() {
            ui.painter().circle_stroke(rect.center(), 12.0, egui::Stroke::new(2.0, pal.text()));
        }
        if r.on_hover_text("Default colour").clicked() {
            st.fg = None;
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let mut toggle = |ui: &mut Ui, on: &mut bool, label: &str| {
            let fill = if *on { mix(pal.surface0(), pal.accent, 0.25) } else { pal.surface0() };
            let r = ui.add(egui::Button::new(RichText::new(label).color(if *on { pal.text() } else { pal.sub() })).fill(fill).min_size(vec2(64.0, 26.0)));
            if r.clicked() {
                *on = !*on;
            }
        };
        toggle(ui, &mut st.bold, "Bold");
        toggle(ui, &mut st.italic, "Italic");
        toggle(ui, &mut st.dimmed, "Dim");
        toggle(ui, &mut st.underline, "Underline");
    });
    // The raw field edits the stored text directly so typing (spaces included) isn't reformatted.
    let mut raw = current.to_string();
    let raw_before = raw.clone();
    ui.add_space(4.0);
    ui.push_id(id, |ui| {
        let r = kit::text_field(ui, &mut raw, "e.g. bold green, or #ff9e64", 260.0, true);
        r.on_hover_text("The same style as Starship text. Colours can be palette names or #hex.");
    });
    if raw != raw_before {
        return Some(raw);
    }
    (st != before).then(|| join_style(&st))
}

pub(super) fn prompt_modules(app: &mut App, ui: &mut Ui) {
    let pal = app.pal.clone();
    let mut tokens = app.prompt.tokens();
    let mut changed = false;
    let mut toggles: Vec<(String, bool)> = vec![];

    ui.columns(2, |cols| {
        // ── Left: the parts, in order ──
        let ui = &mut cols[0];
        kit::panel(ui, &pal, |ui| {
            kit::label_caps(ui, &pal, "YOUR PROMPT, LEFT TO RIGHT");
            ui.label(RichText::new("Click a part to change it. Switching one off hides it and keeps its settings.").small().color(pal.sub()));
            ui.add_space(8.0);
            let n = tokens.len();
            let mut swap = None;
            let mut remove = None;
            for i in 0..n {
                let key = match &tokens[i] {
                    Token::Module(m) => m.clone(),
                    Token::Text(_) => format!("{TEXT_SEL}{i}"),
                };
                let sel = app.sel_module.as_deref() == Some(key.as_str());
                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.1);
                if sel {
                    ui.painter().rect(rect, CornerRadius::same(10), mix(pal.surface0(), pal.accent, 0.10), egui::Stroke::new(1.0, pal.accent.gamma_multiply(0.5)), egui::StrokeKind::Inside);
                } else if hover > 0.0 {
                    ui.painter().rect_filled(rect, CornerRadius::same(10), pal.surface0().gamma_multiply(0.6 * hover));
                }
                let mut ch = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(12.0, 4.0))).layout(Layout::left_to_right(Align::Center)));
                let ui2 = &mut ch;
                match &tokens[i] {
                    Token::Module(name) if name == "line_break" => {
                        ui2.label(RichText::new(modules::icon(name)).size(17.0).color(pal.faint()));
                        ui2.add_space(8.0);
                        ui2.label(RichText::new("New line").color(pal.sub()));
                        let (l, _) = ui2.allocate_exact_size(vec2((ui2.available_width() - 110.0).max(0.0), 1.0), Sense::hover());
                        ui2.painter().hline(l.x_range(), l.center().y, egui::Stroke::new(1.0, theme::hairline(&pal)));
                    }
                    Token::Module(name) => {
                        let on = app.prompt.enabled(name);
                        let style = app.prompt.table(name).and_then(|t| t.get("style")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let tint = style_color(app, &style).unwrap_or(pal.sub());
                        ui2.label(RichText::new(modules::icon(name)).size(18.0).color(if on { tint } else { pal.faint() }));
                        ui2.add_space(8.0);
                        ui2.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(3.0);
                            ui.label(RichText::new(modules::label(name)).family(egui::FontFamily::Name("semibold".into())).color(if on { pal.text() } else { pal.faint() }));
                            let about = modules::info(name).map(|i| i.about.to_string()).unwrap_or_else(|| format!("Starship module “{name}”"));
                            ui.add(egui::Label::new(RichText::new(about).size(11.5).color(pal.faint())).truncate());
                        });
                        ui2.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut v = on;
                            if kit::switch(ui, &pal, &mut v).on_hover_text(if on { "Shown. Click to hide" } else { "Hidden. Click to show" }).changed() {
                                toggles.push((name.clone(), v));
                            }
                        });
                    }
                    Token::Text(t) => {
                        let (text, style) = split_styled(t).unwrap_or((t.clone(), String::new()));
                        ui2.label(RichText::new(ic::TEXT_T).size(18.0).color(pal.faint()));
                        ui2.add_space(8.0);
                        ui2.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(3.0);
                            let shown = if text.trim().is_empty() { "(space)".to_string() } else { text.clone() };
                            let c = style_color(app, &style).unwrap_or(pal.text());
                            ui.label(RichText::new(shown).font(egui::FontId::new(15.0, egui::FontFamily::Name("nerd".into()))).color(c));
                            ui.label(RichText::new("Text or symbol").size(11.5).color(pal.faint()));
                        });
                    }
                }
                // Reorder and remove, revealed on hover or selection.
                if hover > 0.05 || sel {
                    let mut tools = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(70.0, 8.0))).layout(Layout::right_to_left(Align::Center)));
                    tools.set_opacity(if sel { 1.0 } else { hover });
                    if kit::icon_button(&mut tools, &pal, ic::TRASH, "Remove from the prompt").clicked() {
                        remove = Some(i);
                    }
                    tools.add_enabled_ui(i + 1 < n, |ui| {
                        if kit::icon_button(ui, &pal, ic::ARROW_DOWN, "Move right / down").clicked() {
                            swap = Some((i, i + 1));
                        }
                    });
                    tools.add_enabled_ui(i > 0, |ui| {
                        if kit::icon_button(ui, &pal, ic::ARROW_UP, "Move left / up").clicked() {
                            swap = Some((i, i - 1));
                        }
                    });
                }
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    app.sel_module = Some(key);
                }
                ui.add_space(2.0);
            }
            if let Some((a, b)) = swap {
                tokens.swap(a, b);
                changed = true;
                app.sel_module = None;
            }
            if let Some(i) = remove {
                tokens.remove(i);
                changed = true;
                app.sel_module = None;
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if kit::button(ui, &pal, if app.module_picker { Kind::Secondary } else { Kind::Primary }, Some(ic::PLUS), "Add a part").clicked() {
                    app.module_picker = !app.module_picker;
                    app.new_module.clear();
                }
                if kit::button(ui, &pal, Kind::Ghost, Some(ic::TEXT_T), "Text or symbol").clicked() {
                    tokens.push(Token::Text(" ".into()));
                    app.sel_module = Some(format!("{TEXT_SEL}{}", tokens.len() - 1));
                    changed = true;
                }
                if kit::button(ui, &pal, Kind::Ghost, Some(ic::ARROW_ELBOW_DOWN_LEFT), "New line").clicked() {
                    tokens.push(Token::Module("line_break".into()));
                    changed = true;
                }
            });
            if app.module_picker {
                ui.add_space(10.0);
                if let Some(name) = module_picker(app, ui, &pal, &tokens) {
                    let at = tokens.iter().position(|t| matches!(t, Token::Module(m) if m == "line_break")).unwrap_or(tokens.len());
                    tokens.insert(at, Token::Module(name.clone()));
                    app.sel_module = Some(name);
                    app.module_picker = false;
                    changed = true;
                }
            }
        });

        // ── Right: settings for the selected part ──
        let ui = &mut cols[1];
        kit::panel(ui, &pal, |ui| match app.sel_module.clone() {
            None => {
                kit::label_caps(ui, &pal, "SETTINGS");
                ui.add_space(6.0);
                ui.label(RichText::new("Pick a part on the left to change its colour, symbol and what it shows.").color(pal.sub()));
            }
            Some(k) if k.starts_with(TEXT_SEL) => {
                let i: usize = k[TEXT_SEL.len()..].parse().unwrap_or(usize::MAX);
                if let Some(Token::Text(t)) = tokens.get(i).cloned() {
                    if let Some(new) = text_settings(app, ui, &pal, &t) {
                        tokens[i] = Token::Text(new);
                        changed = true;
                    }
                } else {
                    app.sel_module = None;
                }
            }
            Some(m) => module_settings(app, ui, &pal, &m),
        });
    });

    for (m, on) in toggles {
        app.prompt.set_enabled(&m, on);
    }
    if changed {
        app.prompt.set_tokens(&tokens);
    }
}

fn module_picker(app: &mut App, ui: &mut Ui, pal: &Palette, tokens: &[Token]) -> Option<String> {
    let present: Vec<&str> = tokens.iter().filter_map(|t| if let Token::Module(m) = t { Some(m.as_str()) } else { None }).collect();
    let mut pick = None;
    egui::Frame::new().fill(pal.base()).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(12)).stroke(egui::Stroke::new(1.0, theme::hairline(pal))).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(ic::MAGNIFYING_GLASS).color(pal.sub()));
            kit::text_field(ui, &mut app.new_module, "Search, e.g. git, python, battery", ui.available_width(), false).request_focus();
        });
        let q = app.new_module.to_lowercase();
        for cat in Cat::ALL {
            let items: Vec<&modules::Info> = modules::MODULES
                .iter()
                .filter(|m| m.cat == cat && m.name != "line_break" && !present.contains(&m.name))
                .filter(|m| q.is_empty() || m.label.to_lowercase().contains(&q) || m.name.contains(&q) || m.about.to_lowercase().contains(&q))
                .collect();
            if items.is_empty() {
                continue;
            }
            ui.add_space(8.0);
            ui.label(RichText::new(cat.label()).small().color(pal.faint()));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for m in items {
                    let r = ui.add(egui::Button::new(RichText::new(format!("{}  {}", m.icon, m.label)).color(pal.text())).fill(pal.surface0()).min_size(vec2(0.0, 30.0)));
                    if r.on_hover_text(m.about).clicked() {
                        pick = Some(m.name.to_string());
                    }
                }
            });
        }
        // Any other Starship module by its exact name.
        let raw = app.new_module.trim().to_string();
        if !raw.is_empty() && modules::info(&raw).is_none() && raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            ui.add_space(8.0);
            if kit::button(ui, pal, Kind::Ghost, Some(ic::PUZZLE_PIECE), &format!("Add Starship module “{raw}”")).clicked() {
                pick = Some(raw);
            }
        }
    });
    pick
}

fn field_label(ui: &mut Ui, pal: &Palette, label: &str, help: &str, is_set: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(pal.text()));
        if !is_set {
            ui.label(RichText::new("default").size(11.0).color(pal.faint()));
        }
    });
    if !help.is_empty() {
        ui.label(RichText::new(help).size(11.5).color(pal.faint()));
    }
}

fn module_settings(app: &mut App, ui: &mut Ui, pal: &Palette, module: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(modules::icon(module)).size(22.0).color(pal.accent));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(modules::label(module)).size(16.0).family(egui::FontFamily::Name("semibold".into())).color(pal.text()));
            if let Some(i) = modules::info(module) {
                ui.label(RichText::new(i.about).small().color(pal.sub()));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let url = format!("https://starship.rs/config/#{}", module.split('.').next().unwrap_or("").replace('_', "-"));
            if kit::icon_button(ui, pal, ic::ARROW_SQUARE_OUT, "Every option, in Starship's docs").clicked() {
                let _ = open::that(url);
            }
        });
    });
    ui.add_space(8.0);
    kit::divider(ui, pal);
    ui.add_space(8.0);

    let (current, nested) = app.prompt.options(module);
    let get = |k: &str| current.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    let mut set: Vec<(String, Scalar)> = vec![];
    let mut del: Vec<String> = vec![];

    if module == "line_break" {
        ui.label(RichText::new("Nothing to set: everything after this starts on a new line.").color(pal.sub()));
    }
    for opt in modules::suggested(module) {
        let val = get(opt.key);
        let is_set = val.is_some();
        field_label(ui, pal, opt.label, opt.help, is_set);
        ui.horizontal(|ui| {
            match opt.kind {
                modules::Kind::Style => {
                    let cur = match &val {
                        Some(Scalar::Str(s)) => s.clone(),
                        _ => String::new(),
                    };
                    ui.vertical(|ui| {
                        if let Some(new) = style_editor(app, ui, pal, &format!("style-{module}-{}", opt.key), &cur) {
                            if new.is_empty() { del.push(opt.key.into()) } else { set.push((opt.key.into(), Scalar::Str(new))) }
                        }
                    });
                }
                modules::Kind::Bool => {
                    let mut b = matches!(val, Some(Scalar::Bool(true)));
                    if kit::switch(ui, pal, &mut b).changed() {
                        set.push((opt.key.into(), Scalar::Bool(b)));
                    }
                }
                modules::Kind::Number => {
                    // Empty means Starship's default; only whole numbers are written.
                    let mut s = match val {
                        Some(Scalar::Int(i)) => i.to_string(),
                        Some(Scalar::Float(f)) => (f as i64).to_string(),
                        _ => String::new(),
                    };
                    let r = ui.add(egui::TextEdit::singleline(&mut s).hint_text("default").desired_width(90.0));
                    if r.changed() {
                        let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
                        match digits.parse::<i64>() {
                            Ok(n) => set.push((opt.key.into(), Scalar::Int(n))),
                            Err(_) => del.push(opt.key.into()),
                        }
                    }
                }
                modules::Kind::Text | modules::Kind::Symbol | modules::Kind::Format => {
                    let mut s = match &val {
                        Some(Scalar::Str(s)) => s.clone(),
                        Some(other) => format!("{other:?}"),
                        None => String::new(),
                    };
                    let hint = if opt.kind == modules::Kind::Symbol { "Starship's default" } else { "Starship's default" };
                    let w = if opt.kind == modules::Kind::Symbol { 140.0 } else { (ui.available_width() - 40.0).max(160.0) };
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut s)
                            .hint_text(hint)
                            .desired_width(w)
                            .font(egui::FontId::new(14.0, egui::FontFamily::Name("nerd".into()))),
                    );
                    if r.changed() {
                        if s.is_empty() { del.push(opt.key.into()) } else { set.push((opt.key.into(), Scalar::Str(s))) }
                    }
                }
            }
            if is_set && kit::icon_button(ui, pal, ic::ARROW_COUNTER_CLOCKWISE, "Back to Starship's default").clicked() {
                del.push(opt.key.into());
            }
        });
        ui.add_space(10.0);
    }

    // Settings in the file that the catalogue doesn't describe.
    let known: Vec<&str> = modules::suggested(module).iter().map(|o| o.key).collect();
    let others: Vec<(String, Scalar)> = current.iter().filter(|(k, _)| !known.contains(&k.as_str()) && k != "disabled").cloned().collect();
    if !others.is_empty() || !nested.is_empty() {
        kit::divider(ui, pal);
        ui.add_space(8.0);
        ui.label(RichText::new("More settings").color(pal.sub()));
        ui.add_space(4.0);
        egui::Grid::new(("more", module)).num_columns(3).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
            for (k, v) in others {
                ui.label(RichText::new(modules::humanize(&k)).color(pal.text())).on_hover_text(&k);
                match v {
                    Scalar::Str(mut s) => {
                        if kit::text_field(ui, &mut s, "", (ui.available_width() - 44.0).max(120.0), true).changed() {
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
                if kit::icon_button(ui, pal, ic::ARROW_COUNTER_CLOCKWISE, "Back to Starship's default").clicked() {
                    del.push(k.clone());
                }
                ui.end_row();
            }
        });
        for n in nested {
            let sub = n.rsplit('.').next().unwrap_or(&n).to_string();
            if kit::button(ui, pal, Kind::Ghost, Some(ic::CARET_RIGHT), &modules::humanize(&sub)).clicked() {
                app.sel_module = Some(n);
            }
        }
    }

    ui.add_space(8.0);
    ui.collapsing(RichText::new("Add a setting by name").small().color(pal.sub()), |ui| {
        ui.horizontal(|ui| {
            kit::text_field(ui, &mut app.new_option, "option name from the docs", 200.0, true);
            ui.add_enabled_ui(!app.new_option.trim().is_empty(), |ui| {
                if kit::button(ui, pal, Kind::Secondary, Some(ic::PLUS), "Add").clicked() {
                    let k = std::mem::take(&mut app.new_option).trim().to_string();
                    let v = if k.starts_with("show_") || k.ends_with("_only") { Scalar::Bool(false) } else { Scalar::Str(String::new()) };
                    set.push((k, v));
                }
            });
        });
    });
    if module.contains('.') {
        let parent = module.rsplit_once('.').map(|(p, _)| p.to_string()).unwrap_or_default();
        if kit::button(ui, pal, Kind::Ghost, Some(ic::ARROW_LEFT), &format!("Back to {}", modules::label(&parent))).clicked() {
            app.sel_module = Some(parent);
        }
    }

    for (k, v) in set {
        app.prompt.set_option(module, &k, &v);
    }
    for k in del {
        app.prompt.remove_option(module, &k);
    }
}

/// Settings for a literal piece of the format. Returns the new token text when edited.
fn text_settings(app: &mut App, ui: &mut Ui, pal: &Palette, t: &str) -> Option<String> {
    ui.horizontal(|ui| {
        ui.label(RichText::new(ic::TEXT_T).size(22.0).color(pal.accent));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new("Text or symbol").size(16.0).family(egui::FontFamily::Name("semibold".into())).color(pal.text()));
            ui.label(RichText::new("Fixed characters between parts, like ╭─ or a space.").small().color(pal.sub()));
        });
    });
    ui.add_space(8.0);
    kit::divider(ui, pal);
    ui.add_space(8.0);

    let (mut text, mut style) = split_styled(t).unwrap_or((t.to_string(), String::new()));
    let mut out = None;

    // `╭─(bold green)`: a style written without brackets, which Starship treats as hidden text.
    let looks_broken = split_styled(t).is_none() && {
        let tt = t.trim_end();
        tt.ends_with(')') && tt.contains('(') && !tt.starts_with('(')
    };
    if looks_broken {
        let open = t.rfind('(').unwrap_or(0);
        let (head, tail) = (t[..open].to_string(), t[open + 1..].trim_end().trim_end_matches(')').to_string());
        egui::Frame::new().fill(mix(pal.base(), pal.warn(), 0.12)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("{}  “({tail})” isn't applied: Starship needs [text](style). Right now it shows “{head}” with no colour.", ic::WARNING)).color(pal.text()));
            if kit::button(ui, pal, Kind::Secondary, Some(ic::MAGIC_WAND), &format!("Colour “{}” {tail}", head.trim())).clicked() {
                out = Some(format!("[{head}]({tail})"));
            }
        });
        ui.add_space(10.0);
    }

    field_label(ui, pal, "Text", "Nerd Font symbols work here", true);
    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(220.0).font(egui::FontId::new(16.0, egui::FontFamily::Name("nerd".into()))));
    let text_changed = r.changed();
    ui.add_space(10.0);
    field_label(ui, pal, "Colour & weight", "", !style.is_empty());
    let new_style = style_editor(app, ui, pal, "text-style", &style);
    if let Some(s) = new_style {
        style = s;
    }
    if out.is_none() && (text_changed || style != split_styled(t).map(|(_, s)| s).unwrap_or_default()) {
        out = Some(if style.trim().is_empty() { text.clone() } else { format!("[{text}]({style})") });
    }
    if out.as_deref() == Some(t) { None } else { out }
}
