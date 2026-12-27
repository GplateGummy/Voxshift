//! Pictures and names stored inside audio files.

use lofty::config::WriteOptions;
use lofty::file::{TaggedFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::Tag;
use std::path::Path;

/// The largest side a stored picture may have. Pads never need more.
const SIDE: u32 = 512;

fn open(p: &Path) -> Option<TaggedFile> { lofty::probe::Probe::open(p).ok()?.guess_file_type().ok()?.read().ok() }

/// The picture inside an audio file, if there is one.
pub fn read(p: &Path) -> Option<Vec<u8>> {
    let f = open(p)?;
    let all = || f.tags().iter().flat_map(|t| t.pictures());
    all().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| all().next()).map(|p| p.data().to_vec())
}
/// The title inside an audio file.
pub fn title(p: &Path) -> Option<String> {
    let f = open(p)?;
    let t = f.tags().iter().find_map(|t| t.title().map(|s| s.trim().to_string())).filter(|t| !t.is_empty());
    t
}

/// Decodes a picture, shrinks it if needed and makes it a square PNG.
pub fn square(data: &[u8]) -> Result<image::RgbaImage, String> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut l = image::Limits::default();
    l.max_image_width = Some(12_000);
    l.max_image_height = Some(12_000);
    l.max_alloc = Some(400 << 20);
    r.limits(l);
    let i = r.decode().map_err(|_| "This picture can't be read. Use PNG, JPG, GIF, WEBP or BMP.".to_string())?;
    let s = i.width().min(i.height()).max(1);
    let i = i.crop_imm((i.width() - s) / 2, (i.height() - s) / 2, s, s);
    Ok(if s > SIDE { i.resize_exact(SIDE, SIDE, image::imageops::FilterType::Triangle) } else { i }.to_rgba8())
}
pub fn png(i: &image::RgbaImage) -> Vec<u8> {
    let mut o = std::io::Cursor::new(vec![]);
    let _ = i.write_to(&mut o, image::ImageFormat::Png);
    o.into_inner()
}

/// Puts a picture inside an audio file. `Err` means this file type can't hold one.
pub fn write(p: &Path, png: &[u8], title: Option<&str>) -> Result<(), String> {
    let mut f = open(p).ok_or("this audio file can't hold a picture")?;
    let kind = f.primary_tag_type();
    if f.primary_tag().is_none() { f.insert_tag(Tag::new(kind)); }
    let t = f.primary_tag_mut().ok_or("this audio file can't hold a picture")?;
    t.remove_picture_type(PictureType::CoverFront);
    t.push_picture(Picture::new_unchecked(PictureType::CoverFront, Some(MimeType::Png), None, png.to_vec()));
    if let Some(n) = title { if t.title().is_none() { t.set_title(n.to_string()); } }
    // Work on a copy, so a failed write never damages the sound.
    let tmp = p.with_extension(format!("tmp.{}", p.extension().unwrap_or_default().to_string_lossy()));
    std::fs::copy(p, &tmp).map_err(|e| e.to_string())?;
    let r = f.save_to_path(&tmp, WriteOptions::default()).map_err(|_| "this audio file can't hold a picture".to_string())
        .and_then(|_| if read(&tmp).is_some_and(|x| x == png) { Ok(()) } else { Err("this audio file can't hold a picture".into()) })
        .and_then(|_| std::fs::rename(&tmp, p).map_err(|e| e.to_string()));
    if r.is_err() { let _ = std::fs::remove_file(&tmp); }
    r
}

/// A round button in one colour, for catalog sounds that have no picture.
pub fn button(rgb: [u8; 3]) -> image::RgbaImage {
    let n = 256u32;
    image::RgbaImage::from_fn(n, n, |x, y| {
        let (dx, dy) = (x as f32 - 127.5, y as f32 - 127.5);
        let d = dx.hypot(dy);
        let shade = |k: f32| image::Rgba([(rgb[0] as f32 * k).min(255.0) as u8, (rgb[1] as f32 * k).min(255.0) as u8, (rgb[2] as f32 * k).min(255.0) as u8, 255]);
        // A dark ring, the cap, and light from the upper left.
        let cap = 1.12 - 0.0022 * (dx + dy);
        let mut c = if d < 88.0 { shade(cap) } else { shade(0.55 - 0.0012 * (dx + dy)) };
        let edge = (112.0 - d).clamp(0.0, 1.0);
        c.0[3] = (edge * 255.0) as u8;
        c
    })
}
