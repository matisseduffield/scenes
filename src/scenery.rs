//! The pictures on the cards. Every shape is a formula, worked out for each dot of the screen at the size it's shown, so they are
//! sharp at any size. Measured in heights: a point is `(across, down)` with down from 0 to 1.

use crate::backdrop::{Colours, Drawing};

type Rgb = [f32; 3];

fn hex(colour: u32) -> Rgb {
    [16, 8, 0].map(|shift| (colour >> shift & 0xFF) as f32 / 255.0)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
}

struct Paint {
    sky: [u32; 3],
    hills: [u32; 3],
}

fn paint(colours: Colours) -> Paint {
    match colours {
        Colours::Violet => Paint { sky: [0x3B1C7A, 0xA83E9E, 0xFF8A6B], hills: [0x7A2F8F, 0x4B2077, 0x2A1453] },
        Colours::Sky => Paint { sky: [0x2F6FDB, 0x6FB1F5, 0xD8EEFF], hills: [0x5C97DE, 0x3272C4, 0x1D4F9A] },
        Colours::Midnight => Paint { sky: [0x0B1030, 0x1B2559, 0x3A4A8C], hills: [0x27336F, 0x182250, 0x0E1535] },
        Colours::Dawn => Paint { sky: [0xB4476B, 0xF28C6A, 0xFFDDA3], hills: [0xC65D6B, 0x8E3B5E, 0x54234A] },
        Colours::Forest => Paint { sky: [0x0F5B5A, 0x3FA183, 0xCDEBB0], hills: [0x2F8A6C, 0x1C6353, 0x0F3F3B] },
        Colours::Rose => Paint { sky: [0x8A2F63, 0xE56F98, 0xFFD0CC], hills: [0xC2527F, 0x862F5F, 0x4C1B3D] },
        Colours::Ember => Paint { sky: [0x45121F, 0xB93A2C, 0xFFA856], hills: [0x93302D, 0x5E1C26, 0x32101B] },
        Colours::Ice => Paint { sky: [0x23607A, 0x74B7C9, 0xE6F7F6], hills: [0x5E9FB3, 0x38768D, 0x1F4F63] },
        Colours::Ash => Paint { sky: [0x23272E, 0x515A66, 0xA9B2BC], hills: [0x4D5762, 0x343B45, 0x1E2228] },
    }
}

/// Its sky and its hills, for a small sample of it.
pub fn sample(colours: Colours) -> [[u8; 3]; 2] {
    let paint = paint(colours);
    [mix(hex(paint.sky[1]), hex(paint.sky[2]), 0.15), hex(paint.hills[1])].map(|colour| colour.map(|c| (c * 255.0) as u8))
}

/// How high the top of each hill is, `u` going from 0 to 1 across. The furthest first.
fn hill(layer: usize, u: f32) -> f32 {
    let wave = |many: f32, from: f32| ((u * many + from) * std::f32::consts::TAU).sin();
    match layer {
        0 => 0.66 + 0.075 * wave(1.15, 0.42) + 0.03 * wave(2.3, 0.1),
        1 => 0.77 + 0.07 * wave(1.0, 0.02) + 0.022 * wave(2.6, 0.55),
        _ => 0.89 + 0.055 * wave(0.9, 0.62) + 0.015 * wave(2.1, 0.3),
    }
}

/// Where the planet, the sun and the moon are.
const ORB: (f32, f32) = (0.76, 0.40);

/// The settings have round buttons on the top right of their wide picture, so there everything is a little further to the left.
fn shifted(u: f32, aspect: f32) -> f32 {
    if aspect > 3.3 { u - 0.065 } else { u }
}

/// Across and down as parts of the picture, and how big and bright.
const STARS: [(f32, f32, f32, f32); 16] = [
    (0.36, 0.17, 0.011, 0.75), (0.45, 0.37, 0.008, 0.55), (0.52, 0.13, 0.013, 0.9), (0.585, 0.29, 0.009, 0.6), (0.63, 0.12, 0.008, 0.6), (0.90, 0.18, 0.012, 0.85), (0.955, 0.36, 0.009, 0.6),
    // Only at night.
    (0.29, 0.34, 0.008, 0.5), (0.41, 0.50, 0.009, 0.5), (0.49, 0.46, 0.010, 0.7), (0.56, 0.44, 0.008, 0.5), (0.68, 0.24, 0.010, 0.7), (0.855, 0.10, 0.008, 0.6), (0.865, 0.42, 0.008, 0.5), (0.22, 0.14, 0.009, 0.5), (0.975, 0.11, 0.009, 0.6),
];

/// Two clouds, each of a few circles over a flat bottom: the middle and how big it is.
const CLOUDS: [(f32, f32, f32); 2] = [(0.47, 0.30, 0.085), (0.925, 0.27, 0.062)];

/// How far a point is outside a pill lying flat.
fn pill(x: f32, y: f32, half: f32, radius: f32) -> f32 {
    ((x.abs() - half).max(0.0)).hypot(y) - radius
}

fn cloud(x: f32, y: f32) -> f32 {
    // Everything in sizes of the cloud.
    let round = |cx: f32, cy: f32, r: f32| (x - cx).hypot(y - cy) - r;
    pill(x, y - 0.45, 1.25, 0.45).min(round(-0.45, 0.02, 0.62)).min(round(0.45, -0.12, 0.8))
}

/// How much a picture moves, and where it is in that. Not at all is how it always looks at rest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Life {
    /// From 0 to 1.
    pub much: f32,
    /// In seconds. After `ROUND` of them it all starts again without a jump.
    pub at: f32,
}

pub const ROUND: f64 = 60.0;

impl Life {
    /// Goes to and fro this many times in a round, between -1 and 1.
    pub fn sway(self, times: f32, from: f32) -> f32 {
        if self.much > 0.0 { self.much * (self.at / ROUND as f32 * times * std::f32::consts::TAU + from).sin() } else { 0.0 }
    }
}

/// The dots from the top left, three bytes each. `dark` is how much the left side is dimmed for what's written there.
pub fn picture(of: (Drawing, Colours), wide: usize, high: usize, dark: f32, life: Life) -> Vec<u8> {
    let mut out = vec![0; wide * high * 3];
    fill(&mut out, of, wide, high, dark, life, [0, 0, wide, high]);
    out
}

/// Moves on a picture that was made with the same drawing, colours, size and darkness. Only the parts that can move are worked out again.
pub fn stir(out: &mut [u8], of: (Drawing, Colours), wide: usize, high: usize, dark: f32, life: Life) {
    let aspect = wide as f32 / high as f32;
    let mut boxed = |x: f32, y: f32, half: f32, tall: f32| {
        let dots = |at: f32, most: usize| (at * high as f32).clamp(0.0, most as f32) as usize;
        fill(out, of, wide, high, dark, life, [dots(x - half, wide), dots(y - tall, high), dots(x + half, wide) + 1, dots(y + tall, high) + 1]);
    };
    let dot = 2.0 / high as f32;
    let orb = shifted(ORB.0, aspect) * aspect;
    match of.0 {
        Drawing::Planet => boxed(orb, ORB.1, 0.31 + dot, 0.17 + dot),
        Drawing::Moon | Drawing::City => {}
        Drawing::Clouds | Drawing::Sun => boxed(orb, ORB.1, 0.245 + dot, 0.245 + dot),
        // With its light on the water.
        Drawing::Sea => boxed(orb, 0.63, 0.36 + dot, 0.37 + dot),
        Drawing::Peaks => boxed(PEAK.0 * aspect, PEAK.1, 0.245 + dot, 0.245 + dot),
    }
    if of.0 == Drawing::Clouds {
        for (x, y, size) in CLOUDS {
            // With room for how far they drift, and for the one that's lower on a wide picture.
            boxed(x * aspect, y + 0.05, size * 1.75 + 0.07 + dot, size + 0.05 + dot);
        }
    }
    for (x, y, size, _) in stars(of.0) {
        boxed(x * aspect, *y, size + dot, size + dot);
    }
}

fn stars(drawing: Drawing) -> &'static [(f32, f32, f32, f32)] {
    match drawing {
        Drawing::Planet => &STARS[..7],
        Drawing::Moon | Drawing::City => &STARS[..],
        _ => &[],
    }
}

/// The dots within these edges: left, top, right and bottom.
fn fill(out: &mut [u8], of: (Drawing, Colours), wide: usize, high: usize, dark: f32, life: Life, [left, top, right, bottom]: [usize; 4]) {
    let (drawing, colours) = of;
    let paint = paint(colours);
    let (sky, hills) = (paint.sky.map(hex), paint.hills.map(hex));
    let deep = hills[2].map(|c| c * 0.55);
    let dot = 1.0 / high as f32;
    let aspect = wide as f32 / high as f32;
    // How much of a dot something covers whose edge is this far away.
    let cover = |far: f32| (0.5 - far / dot).clamp(0.0, 1.0);
    let orb = (shifted(ORB.0, aspect) * aspect, ORB.1);
    let moon = shifted(CITY_MOON.0, aspect) * aspect;
    let stars = stars(drawing);
    // The settings have round buttons on the top right of their wide picture. Nothing shines through those.
    let corner = |x: f32, y: f32| aspect > 3.3 && (1.0 - x) * aspect < 1.36 && y < 0.5;
    // Every star twinkles in its own time, the clouds drift, the ring tips and the sun breathes.
    let stars: Vec<(f32, f32, f32, f32)> = stars.iter().enumerate().filter(|(_, (x, y, ..))| !corner(*x, *y)).map(|(at, (x, y, size, bright))| (x * aspect, *y, *size, (bright * (1.0 + 0.75 * life.sway(17.0 + (at % 5) as f32 * 3.0, at as f32 * 2.4))).min(1.0))).collect();
    let clouds = [0, 1].map(|at| (CLOUDS[at].0 * aspect + 0.07 * life.sway(7.0 + at as f32 * 2.0, at as f32 * 2.0), CLOUDS[at].1 + if aspect > 3.3 && CLOUDS[at].0 > 0.8 { 0.1 } else { 0.0 }, CLOUDS[at].2));
    let (sin, cos) = (-0.33 + 0.13 * life.sway(13.0, 0.0)).sin_cos();
    let halo = 0.225 + 0.016 * life.sway(14.0, 0.0);
    // Small pictures would lose their stars between the dots.
    let least = 0.55 * dot;
    // The hills only depend on how far across it is: how high each is there, and how steep.
    let ground: Vec<[(f32, f32); 3]> = (left..right.min(wide)).map(|px| {
        let u = (px as f32 + 0.5) * dot / aspect;
        std::array::from_fn(|layer| {
            let (top, next) = (hill(layer, u), hill(layer, u + 0.002));
            // Across a slope an edge is nearer than straight down.
            let slope = (next - top) / (0.002 * aspect);
            (top, 1.0 / (1.0 + slope * slope).sqrt())
        })
    }).collect();
    // The sea has only the hill in front, and mountains stand where the furthest one would be.
    let bare = match drawing {
        Drawing::Sea | Drawing::City => 2,
        Drawing::Peaks => 1,
        _ => 0,
    };
    let (cream, light, pale) = (hex(0xFFEFC2), hex(if colours == Colours::Dawn { 0xFFF0C4 } else { 0xFFE08A }), hex(0xFFF6D6));
    for py in top..bottom.min(high) {
        let y = (py as f32 + 0.5) * dot;
        for px in left..right.min(wide) {
            let x = (px as f32 + 0.5) * dot;
            let u = x / aspect;
            // The last of the sky's colours is reached where the hills begin.
            let down = y / 0.70;
            let mut c = if down < 0.5 { mix(sky[0], sky[1], down * 2.0) } else { mix(sky[1], sky[2], down * 2.0 - 1.0) };
            for (sx, sy, size, bright) in &stars {
                if (y - sy).abs() > 0.03 + 2.0 * dot {
                    continue;
                }
                let far = (x - sx).hypot(y - sy) - size.max(least);
                if far < dot {
                    c = mix(c, [1.0; 3], cover(far) * bright);
                }
            }
            let (dx, dy) = (x - orb.0, y - orb.1);
            let far = dx.hypot(dy);
            match drawing {
                Drawing::Planet => c = planet(c, dx, dy, (sin, cos), &cover),
                Drawing::Peaks => {
                    let far = (x - PEAK.0 * aspect).hypot(y - PEAK.1);
                    c = mix(c, pale, 0.34 * cover(far - halo));
                    c = mix(c, light, cover(far - 0.155));
                    c = peaks(c, x, y, aspect, (hills[0], sky[2]), &cover);
                }
                Drawing::City => {
                    c = mix(c, cream, 0.16 * (1.0 - (x - moon).hypot(y - CITY_MOON.1) / 0.36).max(0.0).powi(2));
                    c = mix(c, cream, cover((x - moon).hypot(y - CITY_MOON.1) - 0.085));
                    c = city(c, x, y, (&sky, &hills), &cover);
                }
                Drawing::Sea => {
                    c = mix(c, pale, 0.34 * (1.0 - far / 0.5).max(0.0));
                    c = mix(c, pale, 0.34 * cover((x - orb.0).hypot(y - SUNK) - halo));
                    c = mix(c, light, cover((x - orb.0).hypot(y - SUNK) - 0.155));
                    if y > SHORE - dot {
                        c = mix(c, water(x - orb.0, y, light, (&sky, &hills), life, &cover), cover(SHORE - y));
                    }
                }
                Drawing::Moon => {
                    c = mix(c, cream, 0.20 * (1.0 - far / 0.42).max(0.0).powi(2));
                    // A crescent: a circle without another one that lies a bit up and to the right.
                    let moon = (far - 0.17).max(0.152 - (dx - 0.078).hypot(dy + 0.05));
                    c = mix(c, cream, cover(moon));
                }
                Drawing::Clouds | Drawing::Sun => {
                    c = mix(c, pale, 0.34 * (1.0 - far / 0.5).max(0.0));
                    c = mix(c, pale, 0.34 * cover(far - halo));
                    c = mix(c, light, cover(far - 0.155));
                }
            }
            if drawing == Drawing::Clouds {
                for (cx, cy, size) in clouds {
                    let far = cloud((x - cx) / size, (y - cy) / size) * size;
                    c = mix(c, [1.0; 3], 0.92 * cover(far));
                }
            }
            for (layer, colour) in hills.iter().enumerate().skip(bare) {
                let (top, flat) = ground[px - left][layer];
                let far = (top - y) * flat;
                if far >= dot {
                    continue;
                }
                // A little lighter along its top.
                let lit = mix(*colour, [1.0; 3], 0.07 * (1.0 - (y - top) / 0.16).clamp(0.0, 1.0));
                c = mix(c, lit, cover(far));
            }
            // Darker towards the left, gently: it runs out before the planet.
            let shade = (1.0 - u / 0.68).clamp(0.0, 1.0);
            let shade = dark * shade * shade * (3.0 - 2.0 * shade);
            // And at the foot, where the small drawings are.
            let foot = dark * 0.45 * ((y - 0.5) / 0.5).clamp(0.0, 1.0);
            // Towards the darkest hill rather than to black, which would make a bright sky look dirty.
            c = mix(c, deep, 1.0 - (1.0 - shade) * (1.0 - foot));
            // Less than one step of a colour, so that slow changes don't show as stripes.
            let grain = ((px * 7 + py * 13) * 31 % 64) as f32 / 64.0;
            let at = (py * wide + px) * 3;
            out[at..at + 3].copy_from_slice(&c.map(|c| (c * 255.0 + grain).clamp(0.0, 255.0) as u8));
        }
    }
}

/// Where the water begins, and the middle of the sun that's going down behind it.
const SHORE: f32 = 0.60;
const SUNK: f32 = 0.52;
/// The sun behind the mountains, and the moon over the city.
const PEAK: (f32, f32) = (0.655, 0.34);
const CITY_MOON: (f32, f32) = (0.80, 0.21);

/// Darker towards the front, with the sun on it in stripes that get shorter and further apart. `x` is from the middle of the sun.
fn water(x: f32, y: f32, light: Rgb, (sky, hills): (&[Rgb; 3], &[Rgb; 3]), life: Life, cover: &dyn Fn(f32) -> f32) -> Rgb {
    const STRIPES: [(f32, f32, f32, f32); 6] = [(0.625, 0.165, 0.0, 0.008), (0.662, 0.125, 0.02, 0.009), (0.704, 0.135, -0.025, 0.010), (0.752, 0.085, 0.03, 0.011), (0.806, 0.095, -0.012, 0.012), (0.866, 0.05, 0.02, 0.013)];
    let down = (y - SHORE) / (1.0 - SHORE);
    let mut c = mix(mix(sky[1], hills[0], 0.55), hills[1], down * 1.15);
    for (at, (middle, half, off, thick)) in STRIPES.iter().enumerate() {
        let to = off + 0.028 * life.sway(9.0 + (at % 3) as f32 * 2.0, at as f32 * 1.7);
        c = mix(c, light, (0.85 - 0.09 * at as f32) * cover(pill(x - to, y - middle, *half, *thick)));
    }
    // Two small waves on each side.
    for (wx, wy, half) in [(-0.62, 0.70, 0.07), (-0.44, 0.80, 0.05), (0.40, 0.72, 0.05), (-0.95, 0.79, 0.06), (-1.35, 0.69, 0.05)] {
        c = mix(c, [1.0; 3], 0.16 * cover(pill(x - wx, y - wy, half, 0.007)));
    }
    c
}

/// Mountains with snow on them, light on the side of the sun and darker on the other.
fn peaks(under: Rgb, x: f32, y: f32, aspect: f32, (rock, sky): (Rgb, Rgb), cover: &dyn Fn(f32) -> f32) -> Rgb {
    // Where the top is, how high and how steep. The furthest first.
    const TOPS: [(f32, f32, f32); 7] = [(0.30, 0.50, 0.85), (0.60, 0.44, 0.9), (0.97, 0.38, 0.85), (0.10, 0.42, 0.8), (0.46, 0.40, 0.95), (0.86, 0.17, 1.05), (0.72, 0.36, 1.0)];
    let mut c = under;
    for (at, (u, top, steep)) in TOPS.iter().enumerate() {
        let across = x - u * aspect;
        let far = (top + across.abs() * steep - y) / (1.0 + steep * steep).sqrt();
        let there = cover(far);
        if there <= 0.0 {
            continue;
        }
        // Those behind are more like the sky.
        let near = mix(rock, sky, [0.45, 0.4, 0.4, 0.24, 0.18, 0.0, 0.1][at]);
        // The ridge comes down a little crooked, and so does the edge of the snow.
        let bend = 0.010 * ((y - top) * 40.0).sin();
        let shade = cover(-(across - bend));
        let rock = mix(near, mix(near, [0.0; 3], 0.24), shade);
        let zigzag = 0.028 * (1.0 - ((across * 13.0 + at as f32 * 0.37).rem_euclid(1.0) * 2.0 - 1.0).abs() * 2.0);
        let snow = mix(mix([1.0; 3], sky, 0.12), mix(mix([1.0; 3], sky, 0.35), rock, 0.35), shade);
        let snowy = cover(y - (top + 0.15 * steep + zigzag));
        c = mix(c, mix(rock, snow, snowy), there);
    }
    c
}

/// Two rows of houses, some of the windows lit.
fn city(under: Rgb, x: f32, y: f32, (sky, hills): (&[Rgb; 3], &[Rgb; 3]), cover: &dyn Fn(f32) -> f32) -> Rgb {
    let chance = |a: i32, b: i32| ((a.wrapping_mul(7349) ^ b.wrapping_mul(9151)).wrapping_mul(5_678_917).wrapping_add(a * 31 + b * 17) as u32 >> 9) % 1000;
    let mut c = under;
    for (layer, (wide, low, more, colour)) in [(0.135, 0.60, 0.26, mix(hills[0], sky[2], 0.12)), (0.175, 0.76, 0.30, hills[1])].into_iter().enumerate() {
        let layer = layer as i32;
        let which = (x / wide + layer as f32 * 0.4).floor() as i32;
        let left = (which as f32 - layer as f32 * 0.4) * wide;
        let top = low - more * chance(which, layer) as f32 / 1000.0;
        let gap = if layer == 0 { 0.0 } else { 0.005 };
        let edge = (left + gap - x).max(x - (left + wide - gap));
        let mut far = edge.max(top - y);
        // Some have something thin on top.
        if chance(which, layer + 5) < 380 {
            far = far.min(((x - left - wide / 2.0).abs() - 0.006).max(top - 0.075 - y));
        }
        let there = cover(far);
        if there <= 0.0 {
            continue;
        }
        let mut wall = mix(colour, [1.0; 3], 0.07 * (1.0 - (y - top) / 0.2).clamp(0.0, 1.0));
        let (across, down) = if layer == 0 { (0.030, 0.052) } else { (0.036, 0.062) };
        let (column, row) = (((x - left - gap) / across).floor(), ((y - top - 0.03) / down).floor());
        if row >= 0.0 && chance(which * 13 + column as i32, row as i32 + 40 * (layer + 1)) < if layer == 0 { 330 } else { 460 } {
            let (wx, wy) = (left + gap + (column + 0.5) * across, top + 0.03 + (row + 0.5) * down);
            let pane = ((x - wx).abs() - across * 0.25).max((y - wy).abs() - down * 0.27).max(edge + 0.012);
            wall = mix(wall, hex(0xFFDF94), (if layer == 0 { 0.6 } else { 0.95 }) * cover(pane));
        }
        c = mix(c, wall, there);
    }
    c
}

/// With a ring round it, tilted: the back of it goes behind.
fn planet(under: Rgb, dx: f32, dy: f32, (sin, cos): (f32, f32), cover: &dyn Fn(f32) -> f32) -> Rgb {
    const RADIUS: f32 = 0.155;
    let (along, up) = (dx * cos + dy * sin, dy * cos - dx * sin);
    // The ring is a circle seen from the side. How far off its line, measured along the slope of its formula.
    let (a, b) = (0.285f32, 0.082f32);
    let size = (along / a).hypot(up / b);
    let steep = (along / (a * a)).hypot(up / (b * b)) / size.max(0.001);
    let ring = cover((size - 1.0).abs() / steep.max(0.001) - 0.0135);
    let cream = hex(0xFFF0D2);
    let mut c = under;
    if up < 0.0 {
        c = mix(c, cream, ring);
    }
    // The lower half is darker, along the tilt.
    let skin = mix(hex(0xFFC47A), hex(0xFF9D6B), cover(-(up - 0.012)));
    c = mix(c, skin, cover(dx.hypot(dy) - RADIUS));
    if up >= 0.0 {
        c = mix(c, cream, ring);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = (Drawing, Colours)> {
        Drawing::ALL.into_iter().zip(Colours::ALL)
    }

    #[test]
    fn they_move_a_little_and_a_round_ends_where_it_began() {
        for look in all() {
            let at = |much, at| picture(look, 282, 92, 0.62, Life { much, at });
            let still = at(0.0, 0.0);
            assert_eq!(still, at(0.0, 17.3), "{look:?} at rest");
            let other = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 3).count();
            let moved = other(&still, &at(1.0, 1.2));
            assert!(moved > 20 && moved < still.len() / 8, "{look:?} {moved}");
            assert!(other(&at(1.0, 0.0), &at(1.0, ROUND as f32)) == 0, "{look:?} goes round");
            // From one frame to the next there's hardly a difference.
            assert!(other(&at(1.0, 1.2), &at(1.0, 1.2 + 1.0 / 60.0)) < still.len() / 60, "{look:?} is smooth");
        }
    }

    #[test]
    fn only_working_out_what_moves_gives_the_same_picture() {
        for look in all() {
            for (wide, high) in [(282, 92), (676, 190), (564, 184)] {
                let still = picture(look, wide, high, 0.62, Life::default());
                let mut stirred = still.clone();
                for life in [Life { much: 1.0, at: 1.1 }, Life { much: 1.0, at: 26.0 }, Life { much: 0.4, at: 41.7 }, Life::default()] {
                    stir(&mut stirred, look, wide, high, 0.62, life);
                    assert!(stirred == picture(look, wide, high, 0.62, life), "{look:?} {wide} {life:?}");
                }
                assert!(stirred == still);
            }
        }
    }

    #[test]
    fn every_picture_fills_its_size() {
        for look in all() {
            for (wide, high) in [(282, 92), (676, 190), (30, 22), (1, 1)] {
                assert_eq!(picture(look, wide, high, 0.5, Life::default()).len(), wide * high * 3);
            }
        }
    }
}
