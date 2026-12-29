//! How long a frame of a moving picture takes to work out.
use scenes::{backdrop::{Colours, Drawing}, scenery::{Life, picture, stir}};
use std::time::Instant;

fn main() {
    for look in Drawing::ALL.into_iter().zip(Colours::ALL) {
        for (wide, high) in [(282, 92), (676, 190)] {
            let from = Instant::now();
            let mut dots = picture(look, wide, high, 0.62, Life::default());
            let whole = from.elapsed();
            let from = Instant::now();
            for i in 0..200 {
                stir(&mut dots, look, wide, high, 0.62, Life { much: 1.0, at: i as f32 / 60.0 });
            }
            println!("{look:?} {wide}x{high}: all of it {whole:?}, moving {:?}", from.elapsed() / 200);
        }
    }
}
