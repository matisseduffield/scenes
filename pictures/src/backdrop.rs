//! What's behind a scene's name: one of the drawings in any of the colours, or a picture of someone's own.
//!
//! Own pictures come from anywhere, so they're read with limits, and what's kept is made anew: nothing of the file itself is. They're in
//! the same file as the scenes, so they're in every backup of it.

use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage, codecs::jpeg::JpegEncoder, imageops};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{io::Cursor, path::Path, sync::Arc};

/// The picture on a scene's card, as versions before 0.5 know it. `Scene::view` has the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Look {
    Play,
    Work,
    Night,
    Dawn,
    Forest,
}

impl Look {
    pub const ALL: [Self; 5] = [Self::Play, Self::Work, Self::Night, Self::Dawn, Self::Forest];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Drawing {
    Planet,
    Clouds,
    Sun,
    Moon,
    Sea,
    Peaks,
    City,
}

impl Drawing {
    pub const ALL: [Self; 7] = [Self::Planet, Self::Clouds, Self::Sun, Self::Moon, Self::Sea, Self::Peaks, Self::City];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Colours {
    Violet,
    Rose,
    Dawn,
    Ember,
    Forest,
    Ice,
    Sky,
    Midnight,
    Ash,
}

impl Colours {
    pub const ALL: [Self; 9] = [Self::Violet, Self::Rose, Self::Dawn, Self::Ember, Self::Forest, Self::Ice, Self::Sky, Self::Midnight, Self::Ash];
}

/// Which part of an own picture is seen. Whole numbers, so that it can be told apart from others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Frame {
    /// From 0 to 1000: how much of what's cut off is cut off at the left, and at the top.
    pub x: u16,
    pub y: u16,
    /// In hundredths, from just filling its place to three times that.
    pub zoom: u16,
}

impl Default for Frame {
    fn default() -> Self {
        Self { x: 500, y: 500, zoom: 100 }
    }
}

impl Frame {
    pub const MOST: u16 = 300;

    pub fn within_reason(self) -> Self {
        Self { x: self.x.min(1000), y: self.y.min(1000), zoom: self.zoom.clamp(100, Self::MOST) }
    }

    /// The part of a picture this large that fills a place with this shape: left, top, width and height.
    pub fn part(self, (wide, high): (f32, f32), aspect: f32) -> [f32; 4] {
        let zoom = f32::from(self.zoom) / 100.0;
        let (w, h) = if wide / high > aspect { (high * aspect, high) } else { (wide, wide / aspect) };
        let (w, h) = (w / zoom, h / zoom);
        [(wide - w) * f32::from(self.x) / 1000.0, (high - h) * f32::from(self.y) / 1000.0, w, h]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Backdrop {
    Drawn(Drawing, Colours),
    /// The id of one in the list of own pictures.
    Own(String, Frame),
}

impl From<Look> for Backdrop {
    fn from(look: Look) -> Self {
        match look {
            Look::Play => Self::Drawn(Drawing::Planet, Colours::Violet),
            Look::Work => Self::Drawn(Drawing::Clouds, Colours::Sky),
            Look::Night => Self::Drawn(Drawing::Moon, Colours::Midnight),
            Look::Dawn => Self::Drawn(Drawing::Sun, Colours::Dawn),
            Look::Forest => Self::Drawn(Drawing::Sun, Colours::Forest),
        }
    }
}

impl Backdrop {
    pub fn within_reason(self) -> Self {
        match self {
            Self::Own(id, frame) => Self::Own(id, frame.within_reason()),
            drawn => drawn,
        }
    }

    /// The nearest one that versions before 0.5 know.
    pub fn nearest(&self) -> Option<Look> {
        match self {
            Self::Own(..) => None,
            Self::Drawn(drawing, colours) => Some(match (drawing, colours) {
                (Drawing::Planet, _) => Look::Play,
                (Drawing::Clouds, _) => Look::Work,
                (Drawing::Moon, _) => Look::Night,
                (_, Colours::Forest | Colours::Ice) => Look::Forest,
                (_, Colours::Violet) => Look::Play,
                (_, Colours::Sky) => Look::Work,
                (_, Colours::Midnight | Colours::Ash) => Look::Night,
                _ => Look::Dawn,
            }),
        }
    }
}

/// As many as fit on two lines of the page where they're picked.
pub const MOST: usize = 13;
/// The kinds of picture there's something here to read with.
pub const KINDS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];
const LARGEST_FILE: u64 = 40 << 20;
const LARGEST_SIDE: u32 = 12_000;
/// As many dots as are kept. Sharp on the largest place there is, also a little closer up.
const DOTS: f32 = 1_500_000.0;

const TOO_LARGE: &str = "That picture is too large";
const UNKNOWN: &str = "That doesn’t work. PNG, JPG, WebP, BMP and GIF do";
const DAMAGED: &str = "That picture is damaged";
const CLOSED: &str = "That picture couldn’t be opened";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Own {
    /// Goes by the picture, so the same one twice is one.
    pub id: String,
    /// A JPEG.
    #[serde(serialize_with = "to_text", deserialize_with = "from_text")]
    picture: Arc<[u8]>,
}

impl std::fmt::Debug for Own {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Own({}, {} bytes)", self.id, self.picture.len())
    }
}

fn to_text<S: Serializer>(bytes: &Arc<[u8]>, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&STANDARD.encode(bytes))
}

fn from_text<'de, D: Deserializer<'de>>(from: D) -> Result<Arc<[u8]>, D::Error> {
    STANDARD.decode(String::deserialize(from)?).map(Into::into).map_err(serde::de::Error::custom)
}

impl Own {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        if std::fs::metadata(path).map_err(|_| CLOSED)?.len() > LARGEST_FILE {
            return Err(TOO_LARGE.into());
        }
        Self::make(&std::fs::read(path).map_err(|_| CLOSED)?)
    }

    pub fn make(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > LARGEST_FILE {
            return Err(TOO_LARGE.into());
        }
        Self::drawn(read(bytes)?)
    }

    /// Smaller if it's large, on dark where it's see-through, and as a JPEG.
    pub fn drawn(picture: DynamicImage) -> Result<Self, String> {
        let (wide, high) = (picture.width(), picture.height());
        if wide < 2 || high < 2 {
            return Err("That picture is too small".into());
        }
        // Something very long and thin only counts with its middle.
        let (w, h) = (wide.min(high.saturating_mul(8)), high.min(wide.saturating_mul(3)));
        let picture = if (w, h) == (wide, high) { picture } else { picture.crop_imm((wide - w) / 2, (high - h) / 2, w, h) };
        let k = (DOTS / (w as f32 * h as f32)).sqrt().min(1.0);
        let small = |side: u32| ((side as f32 * k).round() as u32).max(1);
        let picture = if k < 1.0 { picture.resize_exact(small(w), small(h), imageops::FilterType::Triangle) } else { picture };
        let flat = if picture.color().has_alpha() {
            let from = picture.into_rgba8();
            RgbImage::from_fn(from.width(), from.height(), |x, y| {
                let [r, g, b, a] = from.get_pixel(x, y).0.map(u32::from);
                let over = |c: u32, under: u32| ((c * a + under * (255 - a) + 127) / 255) as u8;
                image::Rgb([over(r, 0x20), over(g, 0x23), over(b, 0x25)])
            })
        } else {
            picture.into_rgb8()
        };
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 84).encode_image(&flat).map_err(|_| DAMAGED)?;
        // FNV-1a. It only tells them apart.
        let id = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |sum, byte| (sum ^ u64::from(*byte)).wrapping_mul(0x100_0000_01B3));
        Ok(Self { id: format!("{id:016x}"), picture: bytes.into() })
    }

    pub fn pixels(&self) -> Option<RgbImage> {
        read(&self.picture).ok().map(DynamicImage::into_rgb8)
    }
}

/// Is it a file with a picture, going by its name?
pub fn is_picture(path: &Path) -> bool {
    path.extension().and_then(|kind| kind.to_str()).is_some_and(|kind| KINDS.iter().any(|known| kind.eq_ignore_ascii_case(known)))
}

fn read(bytes: &[u8]) -> Result<DynamicImage, String> {
    // What reads them has never been seen to panic, but a picture is no reason for all of this to stop.
    std::panic::catch_unwind(|| open(bytes)).unwrap_or_else(|_| Err(DAMAGED.into()))
}

fn open(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| UNKNOWN)?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Bmp | ImageFormat::Gif)) {
        return Err(UNKNOWN.into());
    }
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(LARGEST_SIDE), Some(LARGEST_SIDE), Some(700 << 20));
    reader.limits(limits);
    let failed = |e: image::ImageError| if matches!(e, image::ImageError::Limits(_)) { TOO_LARGE } else { DAMAGED };
    let mut decoder = reader.into_decoder().map_err(failed)?;
    // Not every kind keeps to the limits by itself.
    let (wide, high) = decoder.dimensions();
    if wide > LARGEST_SIDE || high > LARGEST_SIDE || decoder.total_bytes() > 700 << 20 {
        return Err(TOO_LARGE.into());
    }
    let way = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(failed)?;
    picture.apply_orientation(way);
    Ok(picture)
}

/// The part of an own picture that's seen, this large, three bytes for each dot. If something is written on it, it's darker under that,
/// and more so the brighter the picture is there: white has to stand out from all of them.
pub fn photo(picture: &RgbImage, frame: Frame, wide: usize, high: usize, dark: bool) -> Vec<u8> {
    let (wide, high) = (wide.max(1), high.max(1));
    let part = frame.part((picture.width() as f32, picture.height() as f32), wide as f32 / high as f32);
    let [left, top] = [part[0], part[1]].map(|at| at.max(0.0).round() as u32);
    let (left, top) = (left.min(picture.width() - 1), top.min(picture.height() - 1));
    let (w, h) = ((part[2].round() as u32).clamp(1, picture.width() - left), (part[3].round() as u32).clamp(1, picture.height() - top));
    let seen = imageops::crop_imm(picture, left, top, w, h);
    let mut out = imageops::resize(&*seen, wide as u32, high as u32, imageops::FilterType::Triangle).into_raw();
    if !dark {
        return out;
    }
    let light = |dot: &[u8]| (0.299 * f32::from(dot[0]) + 0.587 * f32::from(dot[1]) + 0.114 * f32::from(dot[2])) / 255.0;
    // How bright it is where the name is, and at the foot.
    let (mut name, mut foot) = ((0.0, 0.0f32), (0.0, 0.0f32));
    let mut sum = [0.0f32; 3];
    for (at, dot) in out.chunks_exact(3).enumerate() {
        let (x, y, light) = (at % wide, at / wide, light(dot));
        if x * 2 < wide {
            name = (name.0 + light, name.1 + 1.0);
        }
        if y * 2 >= high {
            foot = (foot.0 + light, foot.1 + 1.0);
        }
        (0..3).for_each(|c| sum[c] += f32::from(dot[c]));
    }
    let (name, foot) = (name.0 / name.1.max(1.0), foot.0 / foot.1.max(1.0));
    // Towards its own colour, only much darker. Black would make it look dirty.
    let many = (wide * high) as f32;
    let deep = sum.map(|c| c / many * 0.16);
    let (strong, reach, low) = (0.42 + 0.48 * name, 0.72 + 0.5 * name, 0.24 + 0.5 * foot);
    for (at, dot) in out.chunks_exact_mut(3).enumerate() {
        let (u, y) = (((at % wide) as f32 + 0.5) / wide as f32, ((at / wide) as f32 + 0.5) / high as f32);
        let side = (1.0 - u / reach).clamp(0.0, 1.0);
        let side = strong * side * side * (3.0 - 2.0 * side);
        let under = low * ((y - 0.35) / 0.65).clamp(0.0, 1.0) * (1.0 - 0.45 * u * u);
        let keep = (1.0 - side) * (1.0 - under) * 0.96;
        let grain = ((at % wide * 7 + at / wide * 13) * 31 % 64) as f32 / 64.0;
        for (c, deep) in dot.iter_mut().zip(deep) {
            *c = (deep + (f32::from(*c) - deep) * keep + grain).clamp(0.0, 255.0) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stripes(wide: u32, high: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(wide, high, |x, y| image::Rgb([(x * 255 / wide) as u8, (y * 255 / high) as u8, 90])))
    }

    fn file(picture: &DynamicImage, kind: ImageFormat) -> Vec<u8> {
        let mut bytes = Vec::new();
        picture.write_to(&mut Cursor::new(&mut bytes), kind).unwrap();
        bytes
    }

    #[test]
    fn a_picture_is_kept_smaller_and_comes_back() {
        for (wide, high) in [(4000, 3000), (300, 200), (2000, 5000), (9000, 400), (2, 2)] {
            let own = Own::make(&file(&stripes(wide, high), ImageFormat::Png)).unwrap();
            let back = own.pixels().unwrap();
            assert!(back.width() * back.height() <= 1_510_000, "{:?}", back.dimensions());
            assert!(own.picture.len() < 900_000);
            assert_eq!(serde_json::from_str::<Own>(&serde_json::to_string(&own).unwrap()).unwrap(), own);
        }
        let small = Own::make(&file(&stripes(300, 200), ImageFormat::Png)).unwrap();
        assert_eq!(small.pixels().unwrap().dimensions(), (300, 200));
        assert_eq!(small, Own::make(&file(&stripes(300, 200), ImageFormat::Bmp)).unwrap(), "the same picture is the same one");
        for kind in [ImageFormat::Jpeg, ImageFormat::Gif, ImageFormat::WebP] {
            assert!(Own::make(&file(&stripes(300, 200), kind)).is_ok(), "{kind:?}");
        }
    }

    #[test]
    fn what_isnt_a_picture_is_refused() {
        for bytes in [&b""[..], b"hello", b"\x89PNG\r\n\x1a\n", &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]] {
            assert!(Own::make(bytes).is_err());
        }
        let whole = file(&stripes(400, 300), ImageFormat::Png);
        assert!(Own::make(&whole[..whole.len() / 2]).is_err());
        // Says it's far larger than it is.
        let mut large = whole;
        large[16..24].copy_from_slice(&[0, 1, 0x86, 0xA0, 0, 1, 0x86, 0xA0]);
        assert!(Own::make(&large).is_err());
        assert!(Own::make(&file(&stripes(1, 1), ImageFormat::Png)).is_err());
    }

    #[test]
    fn see_through_parts_are_dark() {
        let clear = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(50, 50, image::Rgba([255, 255, 255, 0])));
        let dot = Own::drawn(clear).unwrap().pixels().unwrap().get_pixel(20, 20).0;
        assert!(dot.iter().all(|c| (0x1A..0x2B).contains(c)), "{dot:?}");
    }

    #[test]
    fn a_frame_never_leaves_the_picture() {
        for aspect in [0.3, 1.0, 3.07, 6.04] {
            for (x, y, zoom) in [(0, 0, 100), (1000, 1000, 300), (500, 0, 170), (1000, 250, 100)] {
                for (wide, high) in [(1600.0, 900.0), (500.0, 1500.0), (3.0, 2.0)] {
                    let [left, top, w, h] = Frame { x, y, zoom }.part((wide, high), aspect);
                    assert!(left >= 0.0 && top >= 0.0 && left + w <= wide + 0.01 && top + h <= high + 0.01);
                    assert!((w / h / aspect - 1.0).abs() < 0.001);
                }
            }
        }
        let picture = stripes(3, 2).into_rgb8();
        for (wide, high) in [(282, 92), (676, 112), (1, 1), (0, 5)] {
            assert_eq!(photo(&picture, Frame { x: 1000, y: 1000, zoom: 300 }, wide, high, true).len(), wide.max(1) * high.max(1) * 3);
        }
    }

    /// As people see it, from 1 to 21. Large bold letters need 3.
    fn contrast_with_white(dot: &[u8]) -> f32 {
        let part = |c: u8| (f32::from(c) / 255.0).powf(2.2);
        1.05 / (0.2126 * part(dot[0]) + 0.7152 * part(dot[1]) + 0.0722 * part(dot[2]) + 0.05)
    }

    #[test]
    fn words_can_be_read_on_every_picture() {
        for colour in [[255, 255, 255], [255, 240, 120], [140, 220, 255], [128, 128, 128], [0, 0, 0]] {
            let picture = RgbImage::from_pixel(600, 400, image::Rgb(colour));
            for (wide, high) in [(282usize, 92usize), (676, 112)] {
                let dots = photo(&picture, Frame::default(), wide, high, true);
                let at = |x: f32, y: f32| contrast_with_white(&dots[(((y * high as f32) as usize) * wide + (x * wide as f32) as usize) * 3..][..3]);
                assert!(at(0.06, 0.28) > 4.5 && at(0.4, 0.28) > 3.0, "the name on {colour:?}: {} {}", at(0.06, 0.28), at(0.4, 0.28));
                assert!(at(0.06, 0.72) > 4.5 && at(0.5, 0.72) > 3.0, "the foot on {colour:?}: {} {}", at(0.06, 0.72), at(0.5, 0.72));
            }
        }
    }

    #[test]
    fn every_look_has_a_drawing_that_older_versions_know() {
        for look in Look::ALL {
            assert_eq!(Backdrop::from(look).nearest(), Some(look));
        }
        for drawing in Drawing::ALL {
            for colours in Colours::ALL {
                assert!(Backdrop::Drawn(drawing, colours).nearest().is_some());
            }
        }
    }
}
