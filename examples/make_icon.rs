//! Draws the app's icon: three stacked rounded squares on a dark tile. Writes assets/icon.png and assets/icon.ico.
use image::{ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;

/// How far outside a rounded square around the middle.
fn outside(x: f32, y: f32, half: f32, round: f32) -> f32 {
    let (dx, dy) = (x.abs() - half + round, y.abs() - half + round);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round
}

fn draw(size: usize) -> RgbaImage {
    // The furthest first. Small ones get a bit more room.
    let half = if size <= 24 { 0.235 } else { 0.215 };
    let step = if size <= 24 { 0.155 } else { 0.125 };
    let three = [([0x6B, 0x4F, 0xE0], step), ([0x4C, 0x9B, 0xFF], 0.0), ([0xFF, 0xC7, 0x5C], -step)];
    RgbaImage::from_fn(size as u32, size as u32, |px, py| {
        let mut sum = [0f32; 4];
        for i in 0..64 {
            let (x, y) = ((px as f32 + (i % 8) as f32 / 8.0 + 0.0625) / size as f32 - 0.5, (py as f32 + (i / 8) as f32 / 8.0 + 0.0625) / size as f32 - 0.5);
            if outside(x, y, 0.5, 0.235) > 0.0 {
                continue;
            }
            let mut colour = [0, 1, 2].map(|c| [43.0, 47.0, 51.0][c] * (0.5 - y) + [23.0, 25.0, 27.0][c] * (0.5 + y));
            for (n, (ink, off)) in three.iter().enumerate() {
                // Up and to the right for the one at the back.
                let far = outside(x - off, y + off, half, 0.085);
                if n > 0 && far <= 0.028 {
                    colour = [30.0, 33.0, 36.0];
                }
                if far <= 0.0 {
                    colour = ink.map(|c| c as f32);
                }
            }
            (0..3).for_each(|c| sum[c] += colour[c]);
            sum[3] += 1.0;
        }
        let whole = |c: usize| if sum[3] > 0.0 { (sum[c] / sum[3]).round() as u8 } else { 0 };
        Rgba([whole(0), whole(1), whole(2), (sum[3] * 255.0 / 64.0) as u8])
    })
}

fn main() {
    draw(256).save("assets/icon.png").unwrap();
    let sizes = [16usize, 24, 32, 48, 64, 128, 256];
    let pictures: Vec<Vec<u8>> = sizes.iter().map(|s| { let mut to = Cursor::new(Vec::new()); draw(*s).write_to(&mut to, ImageFormat::Png).unwrap(); to.into_inner() }).collect();
    let mut file = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * sizes.len();
    for (size, data) in sizes.iter().zip(&pictures) {
        file.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((data.len() as u32).to_le_bytes());
        file.extend((at as u32).to_le_bytes());
        at += data.len();
    }
    pictures.iter().for_each(|p| file.extend(p));
    std::fs::write("assets/icon.ico", file).unwrap();
}
