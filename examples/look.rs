//! All drawings on one sheet, each in some colours, to look at: `cargo run --example look -- <file.png> [picture.jpg]`.
use image::{Rgb, RgbImage, imageops};
use scenes::{backdrop::{Colours, Drawing, Frame, Own, photo}, scenery::{Life, picture}};

fn main() {
    let to = std::env::args().nth(1).expect("where to");
    let many = Drawing::ALL.len() as u32 + 1;
    let mut sheet = RgbImage::from_pixel(1960, 20 + many * 204, Rgb([0x16, 0x18, 0x1A]));
    let mut put = |dots: Vec<u8>, wide: usize, high: usize, x: usize, row: usize| imageops::replace(&mut sheet, &RgbImage::from_raw(wide as u32, high as u32, dots).unwrap(), x as i64, 20 + row as i64 * 204);
    for (row, drawing) in Drawing::ALL.into_iter().enumerate() {
        for (at, dark) in [0.0, 0.62].into_iter().enumerate() {
            put(picture((drawing, Colours::ALL[(row * 4 + at * 3) % 9]), 564, 184, dark, Life::default()), 564, 184, 20 + at * 580, row);
        }
        put(picture((drawing, Colours::ALL[(row * 2 + 1) % 9]), 676, 112, 0.62, Life::default()), 676, 112, 1180, row);
        for at in 0..9 {
            put(picture((drawing, Colours::ALL[at]), 66, 46, 0.0, Life::default()), 66, 46, 1180 + at * 72, 0);
        }
    }
    if let Some(own) = std::env::args().nth(2) {
        let own = Own::from_file(own.as_ref()).unwrap().pixels().unwrap();
        put(photo(&own, Frame::default(), 564, 184, false), 564, 184, 20, many as usize - 1);
        put(photo(&own, Frame::default(), 564, 184, true), 564, 184, 600, many as usize - 1);
        put(photo(&own, Frame::default(), 676, 112, true), 676, 112, 1180, many as usize - 1);
    }
    sheet.save(to).unwrap();
}
