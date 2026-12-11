//! Catppuccin flavours, user overrides, and mapping onto egui's Style.
use eframe::egui::{self, Color32, CornerRadius, Margin, Shadow, Stroke};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const KEYS: [&str; 26] = [
    "rosewater", "flamingo", "pink", "mauve", "red", "maroon", "peach", "yellow", "green", "teal", "sky",
    "sapphire", "blue", "lavender", "text", "subtext1", "subtext0", "overlay2", "overlay1", "overlay0",
    "surface2", "surface1", "surface0", "base", "mantle", "crust",
];
pub const ACCENTS: [&str; 14] = [
    "rosewater", "flamingo", "pink", "mauve", "red", "maroon", "peach", "yellow", "green", "teal", "sky",
    "sapphire", "blue", "lavender",
];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Flavour {
    #[default]
    Graphite,
    Porcelain,
    Latte,
    Frappe,
    Macchiato,
    Mocha,
}
impl Flavour {
    pub const ALL: [Flavour; 6] =
        [Flavour::Graphite, Flavour::Porcelain, Flavour::Mocha, Flavour::Macchiato, Flavour::Frappe, Flavour::Latte];
    pub fn label(self) -> &'static str {
        match self {
            Flavour::Graphite => "Graphite",
            Flavour::Porcelain => "Porcelain",
            Flavour::Latte => "Latte",
            Flavour::Frappe => "Frappé",
            Flavour::Macchiato => "Macchiato",
            Flavour::Mocha => "Mocha",
        }
    }
    pub fn is_dark(self) -> bool {
        !matches!(self, Flavour::Latte | Flavour::Porcelain)
    }
    fn hex(self) -> [u32; 26] {
        match self {
            // Neutral greys (no tint) with Mocha accents: the rustyfiles-style default.
            Flavour::Graphite => [
                0xf5e0dc, 0xf2cdcd, 0xf5c2e7, 0xcba6f7, 0xf38ba8, 0xeba0ac, 0xfab387, 0xf9e2af, 0xa6e3a1, 0x94e2d5,
                0x89dceb, 0x74c7ec, 0x89b4fa, 0xb4befe, 0xececec, 0xc9c9c9, 0xa9a9a9, 0x8e8e8e, 0x7a7a7a, 0x656565,
                0x4a4a4a, 0x393939, 0x2c2c2c, 0x202020, 0x1a1a1a, 0x141414,
            ],
            Flavour::Porcelain => [
                0xdc8a78, 0xdd7878, 0xea76cb, 0x8839ef, 0xd20f39, 0xe64553, 0xfe640b, 0xdf8e1d, 0x40a02b, 0x179299,
                0x04a5e5, 0x209fb5, 0x1e66f5, 0x7287fd, 0x1b1b1b, 0x383838, 0x5a5a5a, 0x6b6b6b, 0x7d7d7d, 0x919191,
                0xbababa, 0xd4d4d4, 0xe4e4e4, 0xfbfbfb, 0xf3f3f3, 0xeaeaea,
            ],
            Flavour::Mocha => [
                0xf5e0dc, 0xf2cdcd, 0xf5c2e7, 0xcba6f7, 0xf38ba8, 0xeba0ac, 0xfab387, 0xf9e2af, 0xa6e3a1, 0x94e2d5,
                0x89dceb, 0x74c7ec, 0x89b4fa, 0xb4befe, 0xcdd6f4, 0xbac2de, 0xa6adc8, 0x9399b2, 0x7f849c, 0x6c7086,
                0x585b70, 0x45475a, 0x313244, 0x1e1e2e, 0x181825, 0x11111b,
            ],
            Flavour::Macchiato => [
                0xf4dbd6, 0xf0c6c6, 0xf5bde6, 0xc6a0f6, 0xed8796, 0xee99a0, 0xf5a97f, 0xeed49f, 0xa6da95, 0x8bd5ca,
                0x91d7e3, 0x7dc4e4, 0x8aadf4, 0xb7bdf8, 0xcad3f5, 0xb8c0e0, 0xa5adcb, 0x939ab7, 0x8087a2, 0x6e738d,
                0x5b6078, 0x494d64, 0x363a4f, 0x24273a, 0x1e2030, 0x181926,
            ],
            Flavour::Frappe => [
                0xf2d5cf, 0xeebebe, 0xf4b8e4, 0xca9ee6, 0xe78284, 0xea999c, 0xef9f76, 0xe5c890, 0xa6d189, 0x81c8be,
                0x99d1db, 0x85c1dc, 0x8caaee, 0xbabbf1, 0xc6d0f5, 0xb5bfe2, 0xa5adce, 0x949cbb, 0x838ba7, 0x737994,
                0x626880, 0x51576d, 0x414559, 0x303446, 0x292c3c, 0x232634,
            ],
            Flavour::Latte => [
                0xdc8a78, 0xdd7878, 0xea76cb, 0x8839ef, 0xd20f39, 0xe64553, 0xfe640b, 0xdf8e1d, 0x40a02b, 0x179299,
                0x04a5e5, 0x209fb5, 0x1e66f5, 0x7287fd, 0x4c4f69, 0x5c5f77, 0x6c6f85, 0x7c7f93, 0x8c8fa1, 0x9ca0b0,
                0xacb0be, 0xbcc0cc, 0xccd0da, 0xeff1f5, 0xe6e9ef, 0xdce0e8,
            ],
        }
    }
}

pub fn hex_to_color(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}
pub fn color_to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Resolved palette used everywhere in the UI.
#[derive(Clone, Debug)]
pub struct Palette {
    pub dark: bool,
    map: BTreeMap<&'static str, Color32>,
    pub accent: Color32,
}

impl Palette {
    pub fn new(flavour: Flavour, accent: &str, overrides: &BTreeMap<String, String>) -> Self {
        let hex = flavour.hex();
        let mut map = BTreeMap::new();
        for (i, k) in KEYS.iter().enumerate() {
            let v = hex[i];
            let mut c = Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
            if let Some(o) = overrides.get(*k).and_then(|s| hex_to_color(s)) {
                c = o;
            }
            map.insert(*k, c);
        }
        let accent = overrides
            .get("accent")
            .and_then(|s| hex_to_color(s))
            .or_else(|| map.get(accent).copied())
            .unwrap_or(map["mauve"]);
        Self { dark: flavour.is_dark(), map, accent }
    }
    pub fn get(&self, k: &str) -> Color32 {
        self.map.get(k).copied().unwrap_or(Color32::MAGENTA)
    }
    pub fn defaults(flavour: Flavour) -> BTreeMap<&'static str, Color32> {
        Palette::new(flavour, "mauve", &BTreeMap::new()).map
    }
    pub fn text(&self) -> Color32 { self.get("text") }
    pub fn sub(&self) -> Color32 { self.get("subtext0") }
    pub fn faint(&self) -> Color32 { self.get("overlay1") }
    pub fn base(&self) -> Color32 { self.get("base") }
    pub fn mantle(&self) -> Color32 { self.get("mantle") }
    pub fn crust(&self) -> Color32 { self.get("crust") }
    pub fn surface0(&self) -> Color32 { self.get("surface0") }
    pub fn surface1(&self) -> Color32 { self.get("surface1") }
    pub fn ok(&self) -> Color32 { self.get("green") }
    pub fn err(&self) -> Color32 { self.get("red") }
    pub fn warn(&self) -> Color32 { self.get("yellow") }
    /// Text colour that reads on top of the accent.
    pub fn on_accent(&self) -> Color32 {
        let a = self.accent;
        let l = 0.2126 * a.r() as f32 + 0.7152 * a.g() as f32 + 0.0722 * a.b() as f32;
        if l > 140.0 { Color32::from_rgb(0x11, 0x11, 0x1b) } else { Color32::WHITE }
    }
    /// The 16 ANSI colours, Catppuccin's terminal mapping.
    pub fn ansi(&self, i: u8) -> Color32 {
        let k = match i {
            0 => if self.dark { "surface1" } else { "subtext1" },
            1 | 9 => "red",
            2 | 10 => "green",
            3 | 11 => "yellow",
            4 | 12 => "blue",
            5 | 13 => "pink",
            6 | 14 => "teal",
            7 => if self.dark { "subtext1" } else { "surface2" },
            8 => if self.dark { "surface2" } else { "subtext0" },
            _ => if self.dark { "subtext0" } else { "surface1" },
        };
        self.get(k)
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

#[derive(Clone, Copy)]
pub struct Metrics {
    pub radius: u8,
    pub row_h: f32,
    pub gap: f32,
    pub pad: i8,
}

pub fn apply(ctx: &egui::Context, p: &Palette, m: Metrics, motion: bool) {
    let r = CornerRadius::same(m.radius);
    let accent = p.accent;
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.override_text_color = Some(p.text());
    v.panel_fill = p.base();
    v.window_fill = p.mantle();
    v.extreme_bg_color = p.crust();
    v.faint_bg_color = mix(p.base(), p.surface0(), 0.35);
    v.hyperlink_color = accent;
    v.warn_fg_color = p.warn();
    v.error_fg_color = p.err();
    v.selection.bg_fill = accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, accent);
    v.text_cursor.stroke = Stroke::new(2.0, accent);
    v.window_corner_radius = CornerRadius::same(m.radius.saturating_add(6));
    v.menu_corner_radius = CornerRadius::same(m.radius.saturating_add(2));
    v.window_stroke = Stroke::new(1.0, p.surface0());
    let sh = if p.dark { Color32::from_black_alpha(110) } else { Color32::from_black_alpha(40) };
    v.window_shadow = Shadow { offset: [0, 10], blur: 28, spread: 0, color: sh };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: sh };
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.indent_has_left_vline = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.base();
    w.noninteractive.weak_bg_fill = p.base();
    w.noninteractive.bg_stroke = Stroke::new(1.0, mix(p.base(), p.surface0(), 0.8));
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text());
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = p.surface0();
    w.inactive.weak_bg_fill = p.surface0();
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, p.text());
    w.inactive.corner_radius = r;
    w.inactive.expansion = 0.0;

    w.hovered.bg_fill = p.surface1();
    w.hovered.weak_bg_fill = p.surface1();
    w.hovered.bg_stroke = Stroke::NONE;
    w.hovered.fg_stroke = Stroke::new(1.5, p.text());
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = mix(p.surface1(), accent, 0.25);
    w.active.weak_bg_fill = mix(p.surface1(), accent, 0.25);
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = Stroke::new(1.5, p.text());
    w.active.corner_radius = r;
    w.active.expansion = 0.0;

    w.open.bg_fill = p.surface1();
    w.open.weak_bg_fill = p.surface1();
    w.open.corner_radius = r;

    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(m.gap, m.gap);
        s.spacing.button_padding = egui::vec2(12.0, 0.0);
        s.spacing.interact_size.y = m.row_h;
        s.spacing.combo_height = 320.0;
        s.spacing.text_edit_width = 240.0;
        s.spacing.window_margin = Margin::same(16);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.scroll.floating = true;
        s.spacing.scroll.bar_width = 8.0;
        s.animation_time = if motion { 0.18 } else { 0.0 };
        s.interaction.selectable_labels = false;
        use egui::{FontFamily, FontId, TextStyle};
        s.text_styles = [
            (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
            (TextStyle::Heading, FontId::new(22.0, FontFamily::Name("semibold".into()))),
            (TextStyle::Name("title".into()), FontId::new(15.0, FontFamily::Name("semibold".into()))),
            (TextStyle::Name("label".into()), FontId::new(12.0, FontFamily::Name("semibold".into()))),
        ]
        .into();
    });
}

/// A 1px structural line: text colour at low alpha, so it works on any surface and over Mica.
pub fn hairline(p: &Palette) -> Color32 {
    let t = p.text();
    Color32::from_rgba_unmultiplied(t.r(), t.g(), t.b(), if p.dark { 22 } else { 30 })
}

/// A surface fill that lets Mica through when the window is translucent.
pub fn glass(c: Color32, translucent: bool, alpha: u8) -> Color32 {
    if translucent { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha) } else { c }
}
