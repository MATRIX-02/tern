//! Renders the Tern mark to PNG and ICO.  `cargo run --bin logogen --features logo [seed]`
#[path = "../logo.rs"]
mod logo;

use tiny_skia::*;

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    // Continuous-ish corner: cubic with k=0.62 instead of the circular 0.552 for a softer squircle.
    let k = 0.62 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish().unwrap()
}

fn render(size: u32, seed: Option<u32>, with_bg: bool) -> Pixmap {
    let mut pm = Pixmap::new(size, size).unwrap();
    let s = size as f32;
    if with_bg {
        let inset = s * 0.03;
        let path = rounded_rect(inset, inset, s - 2.0 * inset, s - 2.0 * inset, s * 0.23);
        let [r0, g0, b0] = logo::BASE;
        let [r1, g1, b1] = logo::CRUST;
        let shader = LinearGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(0.0, s),
            vec![
                GradientStop::new(0.0, Color::from_rgba8(r0 + 8, g0 + 8, b0 + 12, 255)),
                GradientStop::new(1.0, Color::from_rgba8(r1, g1, b1, 255)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        let mut paint = Paint::default();
        paint.shader = shader;
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
    let mut p = logo::Params::for_size(size);
    if let Some(seed) = seed {
        p.seed = seed;
    }
    // Draw trailing strokes first so the leading (mauve) stroke sits on top.
    let mut st = logo::stamps(&p, s as f64);
    st.reverse();
    let mut paint = Paint::default();
    paint.anti_alias = true;
    for d in st {
        let r = (d.r * s as f64) as f32;
        if r <= 0.05 {
            continue;
        }
        let a = d.rgba[3] as f32 / 255.0;
        let mix = |c: u8, b: u8| (b as f32 + (c as f32 - b as f32) * a).round() as u8;
        let b = logo::BASE;
        paint.set_color_rgba8(mix(d.rgba[0], b[0]), mix(d.rgba[1], b[1]), mix(d.rgba[2], b[2]), 255);
        if let Some(c) = PathBuilder::from_circle((d.x * s as f64) as f32, (d.y * s as f64) as f32, r) {
            pm.fill_path(&c, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    pm
}

fn main() {
    let seed = std::env::args().nth(1).and_then(|s| s.parse().ok());
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    std::fs::create_dir_all(&out).unwrap();
    render(1024, seed, true).save_png(out.join("tern-1024.png")).unwrap();
    render(256, seed, true).save_png(out.join("tern-256.png")).unwrap();
    render(128, seed, true).save_png(out.join("tern-128.png")).unwrap();
    render(512, seed, false).save_png(out.join("tern-mark.png")).unwrap();
    render(32, seed, true).save_png(out.join("tern-32.png")).unwrap();
    render(16, seed, true).save_png(out.join("tern-16.png")).unwrap();

    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
    for sz in [16u32, 20, 24, 32, 40, 48, 64, 128, 256] {
        let pm = render(sz, seed, true);
        let img = ico::IconImage::from_rgba_data(sz, sz, demultiply(&pm));
        dir.add_entry(ico::IconDirEntry::encode(&img).unwrap());
    }
    dir.write(std::fs::File::create(out.join("tern.ico")).unwrap()).unwrap();
    println!("wrote {}", out.display());
}

fn demultiply(pm: &Pixmap) -> Vec<u8> {
    pm.pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}
