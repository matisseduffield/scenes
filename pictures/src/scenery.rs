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
    long((x.abs() - half).max(0.0), y) - radius
}

fn cloud(x: f32, y: f32) -> f32 {
    // Everything in sizes of the cloud.
    let round = |cx: f32, cy: f32, r: f32| long(x - cx, y - cy) - r;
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

/// How far it is to a point that's this far across and down.
fn long(across: f32, down: f32) -> f32 {
    (across * across + down * down).sqrt()
}

/// The dots from the top left, three bytes each. `dark` is how much the left side is dimmed for what's written there.
pub fn picture(of: (Drawing, Colours), wide: usize, high: usize, dark: f32, life: Life) -> Vec<u8> {
    Moving::new(of, wide, high, dark, life).dots
}

/// What only depends on how far across it is.
struct Column {
    x: f32,
    /// How high each hill is there, and how steep.
    hills: [(f32, f32); 3],
    shade: f32,
}

/// A picture and what it takes to move it on.
pub struct Moving {
    of: (Drawing, Colours),
    wide: usize,
    high: usize,
    dark: f32,
    /// Three bytes for each.
    pub dots: Vec<u8>,
    columns: Vec<Column>,
}

/// A part of a picture, in dots: left, top, right and bottom.
pub type Part = [usize; 4];

/// Everything that's the same for a whole picture at one moment.
struct Moment {
    sky: [Rgb; 3],
    hills: [Rgb; 3],
    deep: Rgb,
    orb: (f32, f32),
    moon: f32,
    stars: Vec<(f32, f32, f32, f32)>,
    clouds: [(f32, f32, f32); 2],
    tilt: (f32, f32),
    halo: f32,
    light: Rgb,
    life: Life,
}

impl Moving {
    pub fn new(of: (Drawing, Colours), wide: usize, high: usize, dark: f32, life: Life) -> Self {
        let (dot, aspect) = (1.0 / high as f32, wide as f32 / high as f32);
        let columns = (0..wide).map(|px| {
            let x = (px as f32 + 0.5) * dot;
            let u = x / aspect;
            let hills = std::array::from_fn(|layer| {
                let (top, next) = (hill(layer, u), hill(layer, u + 0.002));
                // Across a slope an edge is nearer than straight down.
                let slope = (next - top) / (0.002 * aspect);
                (top, 1.0 / (1.0 + slope * slope).sqrt())
            });
            // Darker towards the left, gently: it runs out before the planet.
            let shade = (1.0 - u / 0.68).clamp(0.0, 1.0);
            Column { x, hills, shade: dark * shade * shade * (3.0 - 2.0 * shade) }
        });
        let mut made = Self { of, wide, high, dark, dots: vec![0; wide * high * 3], columns: columns.collect() };
        let now = made.moment(life);
        made.fill(&now, [0, 0, wide, high]);
        made
    }

    /// Moves it on. Only the parts that can move are worked out again. Gives back what they all lie in.
    pub fn stir(&mut self, life: Life) -> Part {
        let (wide, high) = (self.wide, self.high);
        let aspect = wide as f32 / high as f32;
        let now = self.moment(life);
        let mut all = [wide, high, 0, 0];
        let dots = |at: f32, most: usize| (at * high as f32).clamp(0.0, most as f32) as usize;
        let mut boxed = |this: &mut Self, x: f32, y: f32, half: f32, tall: f32| {
            let part = [dots(x - half, wide), dots(y - tall, high), (dots(x + half, wide) + 1).min(wide), (dots(y + tall, high) + 1).min(high)];
            this.fill(&now, part);
            all = [all[0].min(part[0]), all[1].min(part[1]), all[2].max(part[2]), all[3].max(part[3])];
        };
        let dot = 2.0 / high as f32;
        let orb = shifted(ORB.0, aspect) * aspect;
        // The light round a sun gets a little wider and narrower. Within that and outside of it nothing changes.
        let mut ring = |this: &mut Self, x: f32, y: f32| {
            let (inner, outer) = (0.205 - dot, 0.245 + dot);
            for at in dots(y - outer, high)..(dots(y + outer, high) + 1).min(high) {
                let down = (at as f32 + 0.5) / high as f32 - y;
                let reach = |far: f32| (far * far - down * down).max(0.0).sqrt();
                let (gap, half) = (reach(inner), reach(outer));
                let middle = (at as f32 + 0.5) / high as f32;
                if gap > dot {
                    let side = (half - gap) / 2.0 + dot;
                    boxed(this, x - (half + gap) / 2.0, middle, side, 0.0);
                    boxed(this, x + (half + gap) / 2.0, middle, side, 0.0);
                } else {
                    boxed(this, x, middle, half + dot, 0.0);
                }
            }
        };
        match self.of.0 {
            Drawing::Planet => boxed(self, orb, ORB.1, 0.31 + dot, 0.17 + dot),
            Drawing::Moon | Drawing::City => {}
            Drawing::Clouds | Drawing::Sun => ring(self, orb, ORB.1),
            Drawing::Sea => {
                ring(self, orb, SUNK);
                // Its light on the water.
                for (middle, half, off, thick) in STRIPES {
                    boxed(self, orb + off, middle, half + 0.028 + thick + dot, thick + dot);
                }
            }
            Drawing::Peaks => ring(self, PEAK.0 * aspect, PEAK.1),
        }
        if self.of.0 == Drawing::Clouds {
            for (x, y, size) in CLOUDS {
                // With room for how far they drift, and for the one that's lower on a wide picture.
                boxed(self, x * aspect, y + 0.05, size * 1.75 + 0.07 + dot, size + 0.05 + dot);
            }
        }
        for (x, y, size, _) in stars(self.of.0) {
            boxed(self, x * aspect, *y, size + dot, size + dot);
        }
        all
    }

    fn moment(&self, life: Life) -> Moment {
        let (drawing, colours) = self.of;
        let paint = paint(colours);
        let aspect = self.wide as f32 / self.high as f32;
        // The settings have round buttons on the top right of their wide picture. Nothing shines through those.
        let corner = |x: f32, y: f32| aspect > 3.3 && (1.0 - x) * aspect < 1.36 && y < 0.5;
        // Every star twinkles in its own time, the clouds drift, the ring tips and the sun breathes.
        let stars = stars(drawing).iter().enumerate().filter(|(_, (x, y, ..))| !corner(*x, *y)).map(|(at, (x, y, size, bright))| (x * aspect, *y, *size, (bright * (1.0 + 0.75 * life.sway(17.0 + (at % 5) as f32 * 3.0, at as f32 * 2.4))).min(1.0)));
        let clouds = [0, 1].map(|at| (CLOUDS[at].0 * aspect + 0.07 * life.sway(7.0 + at as f32 * 2.0, at as f32 * 2.0), CLOUDS[at].1 + if aspect > 3.3 && CLOUDS[at].0 > 0.8 { 0.1 } else { 0.0 }, CLOUDS[at].2));
        let hills = paint.hills.map(hex);
        Moment {
            sky: paint.sky.map(hex),
            hills,
            deep: hills[2].map(|c| c * 0.55),
            orb: (shifted(ORB.0, aspect) * aspect, ORB.1),
            moon: shifted(CITY_MOON.0, aspect) * aspect,
            stars: stars.collect(),
            clouds,
            tilt: (-0.33 + 0.13 * life.sway(13.0, 0.0)).sin_cos(),
            halo: 0.225 + 0.016 * life.sway(14.0, 0.0),
            light: hex(if colours == Colours::Dawn { 0xFFF0C4 } else { 0xFFE08A }),
            life,
        }
    }

    fn fill(&mut self, now: &Moment, [left, top, right, bottom]: Part) {
        let Self { of: (drawing, _), wide, high, dark, ref mut dots, ref columns } = *self;
        let Moment { sky, hills, deep, orb, moon, ref stars, clouds, tilt, halo, light, life } = *now;
        let (dot, per) = (1.0 / high as f32, high as f32);
        let aspect = wide as f32 / high as f32;
        // How much of a dot something covers whose edge is this far away.
        let cover = |far: f32| (0.5 - far * per).clamp(0.0, 1.0);
        // Small pictures would lose their stars between the dots.
        let least = 0.55 * dot;
        // The sea has only the hill in front, and mountains stand where the furthest one would be.
        let bare = match drawing {
            Drawing::Sea | Drawing::City => 2,
            Drawing::Peaks => 1,
            _ => 0,
        };
        let (cream, pale) = (hex(0xFFEFC2), hex(0xFFF6D6));
        for py in top..bottom {
            let y = (py as f32 + 0.5) * dot;
            // The last of the sky's colours is reached where the hills begin.
            let down = y / 0.70;
            let above = if down < 0.5 { mix(sky[0], sky[1], down * 2.0) } else { mix(sky[1], sky[2], down * 2.0 - 1.0) };
            // At the foot it's darker, where the small drawings are.
            let foot = dark * 0.45 * ((y - 0.5) / 0.5).clamp(0.0, 1.0);
            let starry = stars.iter().any(|(_, sy, size, _)| (y - sy).abs() <= size.max(least) + dot);
            let row = &mut dots[(py * wide + left) * 3..(py * wide + right) * 3];
            for ((px, column), out) in (left..right).zip(&columns[left..right]).zip(row.chunks_exact_mut(3)) {
                let x = column.x;
                // What's behind a hill isn't seen, so it starts with the first one that hides everything.
                let hidden = (bare..3).rev().find(|layer| {
                    let (top, flat) = column.hills[*layer];
                    (top - y) * flat * per <= -0.5
                });
                let mut c = above;
                if hidden.is_none() {
                    if starry {
                        for (sx, sy, size, bright) in stars {
                            let edge = size.max(least);
                            if (x - sx).abs() < edge + dot && (y - sy).abs() < edge + dot {
                                c = mix(c, [1.0; 3], cover(long(x - sx, y - sy) - edge) * bright);
                            }
                        }
                    }
                    let (dx, dy) = (x - orb.0, y - orb.1);
                    match drawing {
                        Drawing::Planet => {
                            // No further than its ring.
                            if dx.abs() < 0.32 && dy.abs() < 0.32 {
                                c = planet(c, dx, dy, tilt, &cover);
                            }
                        }
                        Drawing::Peaks => {
                            let far = long(x - PEAK.0 * aspect, y - PEAK.1);
                            c = mix(c, pale, 0.34 * cover(far - halo));
                            c = mix(c, light, cover(far - 0.155));
                            c = peaks(c, x, y, aspect, (hills[0], sky[2]), &cover);
                        }
                        Drawing::City => {
                            let far = long(x - moon, y - CITY_MOON.1);
                            c = mix(c, cream, 0.16 * (1.0 - far / 0.36).max(0.0).powi(2));
                            c = mix(c, cream, cover(far - 0.085));
                            c = city(c, x, y, (&sky, &hills), &cover);
                        }
                        Drawing::Sea => {
                            let sunk = long(dx, y - SUNK);
                            c = mix(c, pale, 0.34 * (1.0 - long(dx, dy) / 0.5).max(0.0));
                            c = mix(c, pale, 0.34 * cover(sunk - halo));
                            c = mix(c, light, cover(sunk - 0.155));
                            if y > SHORE - dot {
                                c = mix(c, water(dx, y, light, (&sky, &hills), life, dot, &cover), cover(SHORE - y));
                            }
                        }
                        Drawing::Moon => {
                            let far = long(dx, dy);
                            c = mix(c, cream, 0.20 * (1.0 - far / 0.42).max(0.0).powi(2));
                            // A crescent: a circle without another one that lies a bit up and to the right.
                            let moon = (far - 0.17).max(0.152 - long(dx - 0.078, dy + 0.05));
                            c = mix(c, cream, cover(moon));
                        }
                        Drawing::Clouds | Drawing::Sun => {
                            let far = long(dx, dy);
                            c = mix(c, pale, 0.34 * (1.0 - far / 0.5).max(0.0));
                            c = mix(c, pale, 0.34 * cover(far - halo));
                            c = mix(c, light, cover(far - 0.155));
                        }
                    }
                    if drawing == Drawing::Clouds {
                        for (cx, cy, size) in clouds {
                            // It's two of its sizes wide at most, and less than one high.
                            if (x - cx).abs() < 2.0 * size && (y - cy).abs() < 1.2 * size {
                                let far = cloud((x - cx) / size, (y - cy) / size) * size;
                                c = mix(c, [1.0; 3], 0.92 * cover(far));
                            }
                        }
                    }
                }
                for layer in hidden.unwrap_or(bare)..3 {
                    let (top, flat) = column.hills[layer];
                    let far = (top - y) * flat;
                    if far >= dot {
                        continue;
                    }
                    // A little lighter along its top.
                    let lit = mix(hills[layer], [1.0; 3], 0.07 * (1.0 - (y - top) / 0.16).clamp(0.0, 1.0));
                    c = mix(c, lit, cover(far));
                }
                // Towards the darkest hill rather than to black, which would make a bright sky look dirty.
                c = mix(c, deep, 1.0 - (1.0 - column.shade) * (1.0 - foot));
                // Less than one step of a colour, so that slow changes don't show as stripes.
                let grain = ((px * 7 + py * 13) * 31 % 64) as f32 / 64.0;
                out.copy_from_slice(&c.map(|c| (c * 255.0 + grain).clamp(0.0, 255.0) as u8));
            }
        }
    }
}

fn stars(drawing: Drawing) -> &'static [(f32, f32, f32, f32)] {
    match drawing {
        Drawing::Planet => &STARS[..7],
        Drawing::Moon | Drawing::City => &STARS[..],
        _ => &[],
    }
}

/// The sun's light on the water: how far down, how long, how far aside and how thick each stripe is.
const STRIPES: [(f32, f32, f32, f32); 6] = [(0.625, 0.165, 0.0, 0.008), (0.662, 0.125, 0.02, 0.009), (0.704, 0.135, -0.025, 0.010), (0.752, 0.085, 0.03, 0.011), (0.806, 0.095, -0.012, 0.012), (0.866, 0.05, 0.02, 0.013)];

/// Where the water begins, and the middle of the sun that's going down behind it.
const SHORE: f32 = 0.60;
const SUNK: f32 = 0.52;
/// The sun behind the mountains, and the moon over the city.
const PEAK: (f32, f32) = (0.655, 0.34);
const CITY_MOON: (f32, f32) = (0.80, 0.21);

/// Darker towards the front, with the sun on it in stripes that get shorter and further apart. `x` is from the middle of the sun.
fn water(x: f32, y: f32, light: Rgb, (sky, hills): (&[Rgb; 3], &[Rgb; 3]), life: Life, dot: f32, cover: &impl Fn(f32) -> f32) -> Rgb {
    let down = (y - SHORE) / (1.0 - SHORE);
    let mut c = mix(mix(sky[1], hills[0], 0.55), hills[1], down * 1.15);
    for (at, (middle, half, off, thick)) in STRIPES.iter().enumerate() {
        if (y - middle).abs() > thick + dot {
            continue;
        }
        let to = off + 0.028 * life.sway(9.0 + (at % 3) as f32 * 2.0, at as f32 * 1.7);
        c = mix(c, light, (0.85 - 0.09 * at as f32) * cover(pill(x - to, y - middle, *half, *thick)));
    }
    // Two small waves on each side.
    for (wx, wy, half) in [(-0.62, 0.70, 0.07), (-0.44, 0.80, 0.05), (0.40, 0.72, 0.05), (-0.95, 0.79, 0.06), (-1.35, 0.69, 0.05)] {
        if (y - wy).abs() > 0.007 + dot {
            continue;
        }
        c = mix(c, [1.0; 3], 0.16 * cover(pill(x - wx, y - wy, half, 0.007)));
    }
    c
}

/// Mountains with snow on them, light on the side of the sun and darker on the other.
fn peaks(under: Rgb, x: f32, y: f32, aspect: f32, (rock, sky): (Rgb, Rgb), cover: &impl Fn(f32) -> f32) -> Rgb {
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
fn city(under: Rgb, x: f32, y: f32, (sky, hills): (&[Rgb; 3], &[Rgb; 3]), cover: &impl Fn(f32) -> f32) -> Rgb {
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
fn planet(under: Rgb, dx: f32, dy: f32, (sin, cos): (f32, f32), cover: &impl Fn(f32) -> f32) -> Rgb {
    const RADIUS: f32 = 0.155;
    let (along, up) = (dx * cos + dy * sin, dy * cos - dx * sin);
    // The ring is a circle seen from the side. How far off its line, measured along the slope of its formula.
    let (a, b) = (0.285f32, 0.082f32);
    let size = long(along / a, up / b);
    let steep = long(along / (a * a), up / (b * b)) / size.max(0.001);
    let ring = cover((size - 1.0).abs() / steep.max(0.001) - 0.0135);
    let cream = hex(0xFFF0D2);
    let mut c = under;
    if up < 0.0 {
        c = mix(c, cream, ring);
    }
    // The lower half is darker, along the tilt.
    let skin = mix(hex(0xFFC47A), hex(0xFF9D6B), cover(-(up - 0.012)));
    c = mix(c, skin, cover(long(dx, dy) - RADIUS));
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
                let mut stirred = Moving::new(look, wide, high, 0.62, Life::default());
                for life in [Life { much: 1.0, at: 1.1 }, Life { much: 1.0, at: 26.0 }, Life { much: 0.4, at: 41.7 }, Life::default()] {
                    let was = stirred.dots.clone();
                    let [left, top, right, bottom] = stirred.stir(life);
                    assert!(stirred.dots == picture(look, wide, high, 0.62, life), "{look:?} {wide} {life:?}");
                    // Only that part goes to the graphics card.
                    let outside = |at: usize| !(left..right).contains(&(at / 3 % wide)) || !(top..bottom).contains(&(at / 3 / wide));
                    assert!((0..was.len()).all(|at| was[at] == stirred.dots[at] || !outside(at)), "{look:?} {wide} {life:?}");
                }
                assert!(stirred.dots == still);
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
