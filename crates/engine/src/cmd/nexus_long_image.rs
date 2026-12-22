//! NexusOffice (W1.7): every slide, top to bottom, as one tall picture, to send in a chat app or
//! post where a presentation or a PDF doesn't open.

use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, f64_or, has_doc, str_param};
use crate::{Result, Session};

pub const ID: &str = "file.exportLongImage";

/// The space between two slides, in points, and its colour.
const GAP: f64 = 12.0;
const GAP_RGBA: [u8; 4] = [0xE6, 0xE6, 0xE6, 0xFF];
/// The most pixels the picture may hold (as a page raster's budget elsewhere).
const MAX_PIXELS: f64 = 95_000_000.0;
/// A JPEG writes each side in 16 bits, so a taller picture can't be encoded.
const JPEG_MAX_SIDE: f64 = u16::MAX as f64;

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        noundo "file.exportLongImage",
        "Export as One Long Picture",
        ["File", "Export"],
        None,
        "{path (.png | .jpg), scale?: px per pt (default 1.5; lowered to keep the picture within the pixel budget)} → {path, slides, width, height, scale}: every slide, top to bottom, as one picture (hidden slides left out)",
        has_doc,
        export
    )]
}

fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_param(p, "path").ok_or_else(|| bad(ID, "missing `path`"))?.to_string();
    let lower = path.to_ascii_lowercase();
    let jpeg = lower.ends_with(".jpg") || lower.ends_with(".jpeg");
    if !jpeg && !lower.ends_with(".png") {
        return Err(bad(ID, "the path must end in .png or .jpg"));
    }
    let doc = &s.doc()?.doc;
    let shown: Vec<usize> = (0..doc.slides.len()).filter(|i| !doc.slides[*i].hidden).collect();
    if shown.is_empty() {
        return Err(bad(ID, "no slides to show"));
    }
    let (w1, h1) = (doc.slide_size.width.max(1.0), doc.slide_size.height.max(1.0));
    let total = w1 * (h1 * shown.len() as f64 + GAP * (shown.len() - 1) as f64);
    let wanted = f64_or(p, "scale", 1.5).clamp(0.1, 4.0);
    let mut fit = (MAX_PIXELS / total).sqrt();
    if jpeg {
        // Each slide and gap may round up by a pixel.
        let tall = h1 * shown.len() as f64 + GAP * (shown.len() - 1) as f64;
        fit = fit.min((JPEG_MAX_SIDE - 2.0 * shown.len() as f64) / tall).min(JPEG_MAX_SIDE / w1);
    }
    let scale = super::file::image_scale(doc, wanted.min(fit));
    if !(scale.is_finite() && scale >= 0.05) {
        return Err(bad(ID, "too many slides for one picture; export a PDF instead"));
    }
    let opts = deckcraft_render::RenderOpts { scale, ..Default::default() };
    let images: Vec<deckcraft_render::Image> = shown.iter().map(|i| deckcraft_render::render_slide(doc, *i, &opts)).collect();
    let width = images.iter().map(|m| m.width).max().unwrap_or(1);
    let gap = (GAP * scale).round() as u32;
    let height = images.iter().map(|m| m.height).sum::<u32>() + gap * (images.len() as u32 - 1);
    let mut pixels: Vec<u8> = GAP_RGBA.iter().copied().cycle().take(width as usize * height as usize * 4).collect();
    let mut top = 0u32;
    for m in &images {
        let left = (width - m.width) / 2;
        let row = m.width as usize * 4;
        for y in 0..m.height {
            let from = y as usize * row;
            let to = ((top + y) as usize * width as usize + left as usize) * 4;
            if let (Some(src), Some(dst)) = (m.pixels.get(from..from + row), pixels.get_mut(to..to + row)) {
                dst.copy_from_slice(src);
            }
        }
        top += m.height + gap;
    }
    let picture = deckcraft_render::Image { width, height, pixels };
    let dpi = deckcraft_render::dpi_for_scale(scale);
    let bytes = if jpeg { picture.to_jpeg_at(92, Some(dpi)) } else { picture.to_png_at(dpi) };
    if bytes.is_empty() {
        return Err(bad(ID, "the picture could not be encoded"));
    }
    crate::io::write_file(&path, &bytes).map_err(crate::EngineError::Other)?;
    Ok(json!({"path": path, "slides": images.len(), "width": width, "height": height, "scale": scale}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slides stack into one picture, as wide as a slide and taller than all of them; a
    /// hidden slide is left out; a bad path is refused.
    #[test]
    fn slides_stack_into_one_picture() {
        let mut s = Session::with_new();
        s.execute("file.new", &json!({"template": "vi.daotao"})).unwrap();
        let n = s.active().unwrap().doc.slides.len();
        let dir = std::env::temp_dir().join(format!("dc-long-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("long.png");
        let r = s.execute(ID, &json!({"path": out.to_string_lossy(), "scale": 0.5})).unwrap();
        assert_eq!(r["slides"], json!(n), "{r}");
        let one = s.execute("file.render", &json!({"slide": 0, "scale": 0.5})).unwrap();
        assert_eq!(r["width"], one["width"], "as wide as a slide");
        assert!(r["height"].as_u64().unwrap() > n as u64 * one["height"].as_u64().unwrap(), "every slide and the gaps: {r}");
        assert!(std::fs::read(&out).unwrap().starts_with(b"\x89PNG"));
        let mut d = (*s.active().unwrap().doc).clone();
        std::sync::Arc::make_mut(&mut d.slides[0]).hidden = true;
        s.active_mut().unwrap().doc = std::sync::Arc::new(d);
        let r = s.execute(ID, &json!({"path": out.to_string_lossy(), "scale": 0.5})).unwrap();
        assert_eq!(r["slides"], json!(n - 1), "a hidden slide is left out");
        assert!(s.execute(ID, &json!({"path": dir.join("x.gif").to_string_lossy()})).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// A long deck still makes a JPEG: the picture keeps within JPEG's 65,535-pixel side,
    /// which a PNG of the same slides would pass.
    #[test]
    fn a_long_deck_fits_a_jpeg() {
        let mut s = Session::with_new();
        s.execute("file.new", &json!({"template": "vi.daotao"})).unwrap();
        let mut d = (*s.active().unwrap().doc).clone();
        d.slide_size.width = 50.0;
        d.slide_size.height = 2000.0;
        let first = d.slides[0].clone();
        d.slides = vec![first; 10];
        s.active_mut().unwrap().doc = std::sync::Arc::new(d);
        let dir = std::env::temp_dir().join(format!("dc-long-jpg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("long.jpg");
        let r = s.execute(ID, &json!({"path": out.to_string_lossy(), "scale": 4.0}));
        let _ = std::fs::remove_dir_all(&dir);
        let r = r.unwrap();
        assert_eq!(r["slides"], json!(10), "{r}");
        assert!(r["height"].as_u64().unwrap() <= u64::from(u16::MAX), "{r}");
    }
}
