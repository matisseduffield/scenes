//! The small line drawings, as lines on a square of 20 around the middle, for the popup, the taskbar and the app's own icon.

use std::f32::consts::TAU;

pub struct Line {
    pub points: Vec<(f32, f32)>,
    pub closed: bool,
}

fn open(points: Vec<(f32, f32)>) -> Line {
    Line { points, closed: false }
}

/// Points along part of a circle, clockwise from the top, a whole turn being 1.
fn arc((x, y): (f32, f32), radius: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let steps = (((to - from).abs() * 60.0).ceil() as usize).max(2);
    (0..=steps)
        .map(|i| {
            let turn = (from + (to - from) * i as f32 / steps as f32) * TAU;
            (x + radius * turn.sin(), y - radius * turn.cos())
        })
        .collect()
}

/// A closed line around these corners, each rounded off a little.
fn soft(corners: &[(f32, f32)], round: f32) -> Line {
    let many = corners.len();
    let mut points = Vec::new();
    for i in 0..many {
        let (before, here, after) = (corners[(i + many - 1) % many], corners[i], corners[(i + 1) % many]);
        let toward = |to: (f32, f32)| {
            let (dx, dy) = (to.0 - here.0, to.1 - here.1);
            let long = dx.hypot(dy);
            let part = round.min(long / 2.0) / long;
            (here.0 + dx * part, here.1 + dy * part)
        };
        let (a, b) = (toward(before), toward(after));
        points.extend((0..=5).map(|step| {
            let t = step as f32 / 5.0;
            let mix = |a: f32, c: f32, b: f32| (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * c + t * t * b;
            (mix(a.0, here.0, b.0), mix(a.1, here.1, b.1))
        }));
    }
    Line { points, closed: true }
}

fn boxed((x, y): (f32, f32), (w, h): (f32, f32), round: f32) -> Line {
    let (w, h) = (w / 2.0, h / 2.0);
    soft(&[(x - w, y - h), (x + w, y - h), (x + w, y + h), (x - w, y + h)], round)
}

pub fn headset() -> Vec<Line> {
    // The band stops where the cups begin, so that nothing is drawn twice.
    let mut band = vec![(-9.0, 1.0)];
    band.extend(arc((0.0, -0.25), 9.0, -0.25, 0.25));
    band.push((9.0, 1.0));
    vec![open(band), boxed((-7.25, 5.0), (5.5, 7.5), 3.0), boxed((7.25, 5.0), (5.5, 7.5), 3.0)]
}

pub fn speaker() -> Vec<Line> {
    vec![
        soft(&[(-0.6, -6.6), (-5.0, -2.8), (-8.8, -2.8), (-8.8, 2.8), (-5.0, 2.8), (-0.6, 6.6)], 1.4),
        open(arc((-0.4, 0.0), 4.4, 0.13, 0.37)),
        open(arc((-0.4, 0.0), 8.6, 0.13, 0.37)),
    ]
}

/// One screen on its foot, `wide` across.
pub fn screen(wide: f32) -> Vec<Line> {
    vec![boxed((0.0, -1.8), (wide, 12.4), 2.6), open(vec![(-wide * 0.2, 8.4), (wide * 0.2, 8.4)])]
}
