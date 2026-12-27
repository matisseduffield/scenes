//! The pictures on the cards. Every shape is a formula, worked out for each dot of the screen at the size it's shown, so they are
//! sharp at any size. Measured in heights: a point is `(across, down)` with down from 0 to 1.

use crate::scene::Look;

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

fn paint(look: Look) -> Paint {
    match look {
        Look::Play => Paint { sky: [0x3B1C7A, 0xA83E9E, 0xFF8A6B], hills: [0x7A2F8F, 0x4B2077, 0x2A1453] },
        Look::Work => Paint { sky: [0x2F6FDB, 0x6FB1F5, 0xD8EEFF], hills: [0x5C97DE, 0x3272C4, 0x1D4F9A] },
        Look::Night => Paint { sky: [0x0B1030, 0x1B2559, 0x3A4A8C], hills: [0x27336F, 0x182250, 0x0E1535] },
        Look::Dawn => Paint { sky: [0xB4476B, 0xF28C6A, 0xFFDDA3], hills: [0xC65D6B, 0x8E3B5E, 0x54234A] },
        Look::Forest => Paint { sky: [0x0F5B5A, 0x3FA183, 0xCDEBB0], hills: [0x2F8A6C, 0x1C6353, 0x0F3F3B] },
    }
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
    fn sway(self, times: f32, from: f32) -> f32 {
        if self.much > 0.0 { self.much * (self.at / ROUND as f32 * times * std::f32::consts::TAU + from).sin() } else { 0.0 }
    }
}

/// The dots from the top left, three bytes each. `dark` is how much the left side is dimmed for what's written there.
pub fn picture(look: Look, wide: usize, high: usize, dark: f32, life: Life) -> Vec<u8> {
    let mut out = vec![0; wide * high * 3];
    fill(&mut out, look, wide, high, dark, life, [0, 0, wide, high]);
    out
}

/// Moves on a picture that was made with the same look, size and darkness. Only the parts that can move are worked out again.
pub fn stir(out: &mut [u8], look: Look, wide: usize, high: usize, dark: f32, life: Life) {
    let aspect = wide as f32 / high as f32;
    let mut boxed = |x: f32, y: f32, half: f32, tall: f32| {
        let dots = |at: f32, most: usize| (at * high as f32).clamp(0.0, most as f32) as usize;
        fill(out, look, wide, high, dark, life, [dots(x - half, wide), dots(y - tall, high), dots(x + half, wide) + 1, dots(y + tall, high) + 1]);
    };
    let dot = 2.0 / high as f32;
    let orb = ORB.0 * aspect;
    match look {
        Look::Play => boxed(orb, ORB.1, 0.31 + dot, 0.17 + dot),
        Look::Night => {}
        _ => boxed(orb, ORB.1, 0.245 + dot, 0.245 + dot),
    }
    if look == Look::Work {
        for (x, y, size) in CLOUDS {
            // With room for how far they drift, and for the one that's lower on a wide picture.
            boxed(x * aspect, y + 0.05, size * 1.75 + 0.07 + dot, size + 0.05 + dot);
        }
    }
    for (x, y, size, _) in stars(look) {
        boxed(x * aspect, *y, size + dot, size + dot);
    }
}

fn stars(look: Look) -> &'static [(f32, f32, f32, f32)] {
    match look {
        Look::Play => &STARS[..7],
        Look::Night => &STARS[..],
        _ => &[],
    }
}

/// The dots within these edges: left, top, right and bottom.
fn fill(out: &mut [u8], look: Look, wide: usize, high: usize, dark: f32, life: Life, [left, top, right, bottom]: [usize; 4]) {
    let paint = paint(look);
    let (sky, hills) = (paint.sky.map(hex), paint.hills.map(hex));
    let deep = hills[2].map(|c| c * 0.55);
    let dot = 1.0 / high as f32;
    let aspect = wide as f32 / high as f32;
    // How much of a dot something covers whose edge is this far away.
    let cover = |far: f32| (0.5 - far / dot).clamp(0.0, 1.0);
    let orb = (ORB.0 * aspect, ORB.1);
    let stars = stars(look);
    // The settings have round buttons on the top right of their wide picture. Nothing shines through those.
    let corner = |x: f32, y: f32| aspect > 3.3 && (1.0 - x) * aspect < 0.64 && y < 0.25;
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
    let (cream, light, pale) = (hex(0xFFEFC2), hex(if look == Look::Dawn { 0xFFF0C4 } else { 0xFFE08A }), hex(0xFFF6D6));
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
            match look {
                Look::Play => c = planet(c, dx, dy, (sin, cos), &cover),
                Look::Night => {
                    c = mix(c, cream, 0.20 * (1.0 - far / 0.42).max(0.0).powi(2));
                    // A crescent: a circle without another one that lies a bit up and to the right.
                    let moon = (far - 0.17).max(0.152 - (dx - 0.078).hypot(dy + 0.05));
                    c = mix(c, cream, cover(moon));
                }
                _ => {
                    c = mix(c, pale, 0.34 * (1.0 - far / 0.5).max(0.0));
                    c = mix(c, pale, 0.34 * cover(far - halo));
                    c = mix(c, light, cover(far - 0.155));
                }
            }
            if look == Look::Work {
                for (cx, cy, size) in clouds {
                    let far = cloud((x - cx) / size, (y - cy) / size) * size;
                    c = mix(c, [1.0; 3], 0.92 * cover(far));
                }
            }
            for (layer, colour) in hills.iter().enumerate() {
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

    #[test]
    fn they_move_a_little_and_a_round_ends_where_it_began() {
        for look in Look::ALL {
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
        for look in Look::ALL {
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
        for look in Look::ALL {
            for (wide, high) in [(282, 92), (676, 190), (30, 22), (1, 1)] {
                assert_eq!(picture(look, wide, high, 0.5, Life::default()).len(), wide * high * 3);
            }
        }
    }
}
