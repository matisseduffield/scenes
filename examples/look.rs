//! All pictures on one sheet, to look at: `cargo run --example look -- <file.png>`.
use image::{Rgb, RgbImage, imageops};
use scenes::{scene::Look, scenery::{Life, picture}};

fn main() {
    let to = std::env::args().nth(1).expect("where to");
    let mut sheet = RgbImage::from_pixel(1400, 1240, Rgb([0x16, 0x18, 0x1A]));
    for (n, look) in Look::ALL.into_iter().enumerate() {
        let mut put = |wide: usize, high: usize, x: i64, dark: f32| imageops::replace(&mut sheet, &RgbImage::from_raw(wide as u32, high as u32, picture(look, wide, high, dark, Life::default())).unwrap(), x, 20 + n as i64 * 240);
        put(564, 184, 20, 0.5);
        put(676, 190, 610, 0.4);
        put(60, 44, 1310, 0.0);
    }
    sheet.save(to).unwrap();
}
