//! A program's own icon, for when there's no logo.

use image::RgbaImage;
use windows::{
    Win32::{
        Graphics::Gdi::*,
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    },
    core::PCWSTR,
};

/// The icon the Start menu shows for it.
pub fn of_app(id: &str) -> Option<RgbaImage> {
    shown(&format!("shell:AppsFolder\\{id}"))
}

/// What's in a file with an icon.
pub fn of_file(path: &str) -> Option<RgbaImage> {
    shown(path)
}

fn shown(name: &str) -> Option<RgbaImage> {
    const SIZE: i32 = 72;
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None).ok()?;
        let bitmap = item.GetImage(windows::Win32::Foundation::SIZE { cx: SIZE, cy: SIZE }, SIIGBF_ICONONLY).ok()?;
        let mut dots = vec![0u8; (SIZE * SIZE * 4) as usize];
        let mut about = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: SIZE, biHeight: -SIZE, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let screen = GetDC(None);
        let lines = GetDIBits(screen, bitmap, 0, SIZE as u32, Some(dots.as_mut_ptr().cast()), &mut about, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        let _ = DeleteObject(bitmap.into());
        if lines != SIZE {
            return None;
        }
        // Windows gives colours that are already dimmed by how solid they are.
        dots.chunks_exact_mut(4).for_each(|dot| {
            dot.swap(0, 2);
            let solid = u32::from(dot[3]);
            if solid > 0 {
                (0..3).for_each(|c| dot[c] = (u32::from(dot[c]) * 255 / solid).min(255) as u8);
            }
        });
        trimmed(&RgbaImage::from_raw(SIZE as u32, SIZE as u32, dots)?)
    }
}

/// Without the empty edges, so that every icon is as big as the next. `None` if there's nothing on it.
fn trimmed(picture: &RgbaImage) -> Option<RgbaImage> {
    let solid = || picture.enumerate_pixels().filter(|(.., dot)| dot[3] > 20);
    let (left, right) = (solid().map(|(x, ..)| x).min()?, solid().map(|(x, ..)| x).max()?);
    let (top, bottom) = (solid().map(|(_, y, _)| y).min()?, solid().map(|(_, y, _)| y).max()?);
    let (w, h) = (right - left + 1, bottom - top + 1);
    let size = w.max(h);
    let mut out = RgbaImage::new(size, size);
    image::imageops::replace(&mut out, &image::imageops::crop_imm(picture, left, top, w, h).to_image(), i64::from((size - w) / 2), i64::from((size - h) / 2));
    Some(out)
}
