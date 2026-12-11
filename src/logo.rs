//! Migratory Wake: the generative Tern mark.
//!
//! Pure geometry with no rendering dependencies. `stamps()` returns the discs that,
//! laid down in order, form the mark inside a unit square. The same algorithm lives
//! in `brand/explorer.html` (JS) using the same PRNG, so seeds match exactly.

#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub seed: u32,
    pub strokes: usize,
    pub spread: f64,
    pub shrink: f64,
    pub sweep_deg: f64,
    pub camber: f64,
    pub asym: f64,
    pub weight: f64,
    pub taper: f64,
    pub jitter: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            seed: 1873, // tuned by hand in the explorer
            strokes: 5,
            spread: 0.105,
            shrink: 0.15,
            sweep_deg: 30.0,
            camber: 0.17,
            asym: 0.58,
            weight: 0.052,
            taper: 0.72,
            jitter: 0.35,
        }
    }
}

impl Params {
    /// Fewer, heavier strokes for small icon sizes so the silhouette survives.
    pub fn for_size(px: u32) -> Self {
        let mut p = Self::default();
        if px <= 48 {
            p.strokes = 3;
            p.weight *= 1.55;
            p.spread *= 1.35;
        }
        p
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub rgba: [u8; 4],
}

pub const MAUVE: [u8; 3] = [0xcb, 0xa6, 0xf7];
pub const BLUE: [u8; 3] = [0x89, 0xb4, 0xfa];
pub const TEAL: [u8; 3] = [0x94, 0xe2, 0xd5];
pub const BASE: [u8; 3] = [0x1e, 0x1e, 0x2e];
pub const CRUST: [u8; 3] = [0x11, 0x11, 0x1b];

struct Mulberry32(u32);
impl Mulberry32 {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B79F5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

fn lerp3(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let f = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round() as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

fn ramp(t: f64) -> [u8; 3] {
    if t < 0.5 { lerp3(MAUVE, BLUE, t * 2.0) } else { lerp3(BLUE, TEAL, (t - 0.5) * 2.0) }
}

type P = (f64, f64);

fn quad(a: P, c: P, b: P, t: f64) -> P {
    let u = 1.0 - t;
    (u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1)
}

/// One wing arm: apex -> tip, bowed by `camber` along the perpendicular (`side` picks direction).
fn arm(apex: P, angle: f64, len: f64, camber: f64, side: f64) -> (P, P, P) {
    let tip = (apex.0 - angle.cos() * len, apex.1 + angle.sin() * len);
    let mid = ((apex.0 + tip.0) / 2.0, (apex.1 + tip.1) / 2.0);
    let (dx, dy) = (tip.0 - apex.0, tip.1 - apex.1);
    let n = (dx * dx + dy * dy).sqrt().max(1e-9);
    let perp = (-dy / n * side, dx / n * side);
    (apex, (mid.0 + perp.0 * camber * len, mid.1 + perp.1 * camber * len), tip)
}

pub fn stamps(p: &Params, px: f64) -> Vec<Stamp> {
    let mut rng = Mulberry32(p.seed);
    let sweep = p.sweep_deg.to_radians();
    let len0 = 0.62;
    let mut raw: Vec<(f64, f64, f64, [u8; 4])> = Vec::new();

    let n = p.strokes.max(1);
    for i in 0..n {
        let k = if n == 1 { 0.0 } else { i as f64 / (n - 1) as f64 };
        let len = len0 * (1.0 - i as f64 * p.shrink);
        let apex = (0.0 - i as f64 * p.spread, 0.0);
        let cam_up = p.camber * (1.0 + p.jitter * (rng.next() - 0.5));
        let cam_lo = p.camber * 0.55 * (1.0 + p.jitter * (rng.next() - 0.5));
        let drift = (rng.next() - 0.5) * 3.0_f64.to_radians() * p.jitter;
        // upper arm points up-left (negative y), lower arm down-left.
        let up = arm(apex, -sweep, len, cam_up, 1.0);
        let lo = arm(apex, sweep * 1.3 + drift, len * p.asym, cam_lo, -1.0);

        let c = ramp(k);
        let alpha = (255.0 * (1.0 - k * 0.22)).round() as u8;
        let w = p.weight * (1.0 - i as f64 * 0.08);
        for (a, ctl, b) in [up, lo] {
            let steps = (px * 1.4).max(64.0) as usize;
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let pt = quad(a, ctl, b, t);
                let r = w * 0.5 * (1.0 - p.taper * t.powf(1.4));
                raw.push((pt.0, pt.1, r, [c[0], c[1], c[2], alpha]));
            }
        }
    }

    // Fit to the unit square with a margin, centred on the bounding box.
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y, r, _) in &raw {
        x0 = x0.min(x - r);
        y0 = y0.min(y - r);
        x1 = x1.max(x + r);
        y1 = y1.max(y + r);
    }
    let margin = 0.2;
    let scale = (1.0 - 2.0 * margin) / (x1 - x0).max(y1 - y0);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // Optical nudge: the apex is visually heavy, shift slightly left of centre.
    raw.into_iter()
        .map(|(x, y, r, rgba)| Stamp { x: 0.5 + (x - cx) * scale - 0.01, y: 0.5 + (y - cy) * scale, r: r * scale, rgba })
        .collect()
}
