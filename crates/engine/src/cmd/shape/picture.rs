use super::{NO_ID_SPACE, Result, Session, Value, bad, bool_or, bool_param, edit_geometry, edit_shapes, f64_param, json};

/// NexusOffice: crop mode on the one selected picture (`Session::tool.crop`), or off.
pub(super) fn crop_mode(s: &mut Session, p: &Value) -> Result<Value> {
    let on = p.get("on").and_then(Value::as_bool).unwrap_or(s.tool.crop.is_none());
    if !on {
        s.tool.crop = None;
        return Ok(json!({"cropping": Value::Null}));
    }
    let st = s.doc()?;
    let id = match p.get("id").and_then(Value::as_u64) {
        Some(n) => deckcraft_model::ShapeId(u32::try_from(n).map_err(|_| bad("picture.cropMode", "no such picture"))?),
        None => match st.selection.shapes.as_slice() {
            [one] => *one,
            _ => return Err(bad("picture.cropMode", "select one picture")),
        },
    };
    let sh = st.shape(id).ok_or_else(|| bad("picture.cropMode", "no such picture"))?;
    if !matches!(sh.kind, deckcraft_model::ShapeKind::Picture { .. }) {
        return Err(bad("picture.cropMode", "select one picture"));
    }
    // The handles drag the shape's own frame: a grouped picture's frame is the group's, scaled.
    if sh.xfrm != Some(crate::cmd::xfrm_of(&st.doc, &st.selection, sh)) {
        return Err(bad("picture.cropMode", "a picture inside a group is cropped from the Crop menu"));
    }
    s.tool.crop = Some(id);
    Ok(json!({"cropping": id.0}))
}

pub(super) fn crop(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(a) = p.get("aspect") {
        let ratio = aspect_ratio(a).ok_or_else(|| bad("picture.crop", "`aspect` is \"w:h\" with two positive numbers, e.g. \"16:9\""))?;
        return crop_to_aspect(s, p, ratio);
    }
    let c = [f64_param(p, "left"), f64_param(p, "top"), f64_param(p, "right"), f64_param(p, "bottom")];
    edit_geometry(s, p, "picture.crop", |sh| {
        if let deckcraft_model::ShapeKind::Picture { fill } = &mut sh.kind {
            for (i, v) in c.iter().enumerate() {
                if let (Some(v), Some(slot)) = (v, fill.crop.get_mut(i)) {
                    *slot = v.clamp(-10.0, 0.95);
                }
            }
        }
        Ok(())
    })
}

/// `"16:9"`, `"4:3"`, `"1:1"`… as width over height.
fn aspect_ratio(v: &Value) -> Option<f64> {
    let (w, h) = v.as_str()?.split_once(':')?;
    let (w, h) = (w.trim().parse::<f64>().ok()?, h.trim().parse::<f64>().ok()?);
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some(w / h).filter(|r| (0.01..=100.0).contains(r))
}

/// The picture's size in pixels, read from its header only.
fn picture_px(bytes: &[u8]) -> Option<(f64, f64)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
        .map(|(w, h)| (f64::from(w), f64::from(h)))
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
}

/// Crop to an aspect ratio: the largest centred part of the picture with that shape, and the
/// frame keeps its width and takes that ratio, so the picture is not stretched.
fn crop_to_aspect(s: &mut Session, p: &Value, ratio: f64) -> Result<Value> {
    let sizes: std::collections::HashMap<_, _> = {
        let doc = &s.doc()?.doc;
        doc.media.iter().filter_map(|m| picture_px(&m.data).map(|px| (m.id, px))).collect()
    };
    edit_geometry(s, p, "picture.crop", |sh| {
        let deckcraft_model::ShapeKind::Picture { fill } = &mut sh.kind else { return Ok(()) };
        let Some(&(w, h)) = sizes.get(&fill.media) else { return Ok(()) };
        let (side, vertical) = if w / h > ratio { ((1.0 - h * ratio / w) / 2.0, 0.0) } else { (0.0, (1.0 - w / (ratio * h)) / 2.0) };
        fill.crop = [side, vertical, side, vertical];
        if let Some(x) = sh.xfrm.as_mut() {
            let cy = x.y + x.h / 2.0;
            x.h = x.w / ratio;
            x.y = cy - x.h / 2.0;
        }
        Ok(())
    })
}

pub(super) fn picture_adjust(s: &mut Session, p: &Value) -> Result<Value> {
    edit_shapes(s, p, "picture.adjust", |sh| {
        if let deckcraft_model::ShapeKind::Picture { fill } = &mut sh.kind {
            let a = &mut fill.adjust;
            if bool_or(p, "reset", false) {
                *a = Default::default();
            }
            if let Some(v) = f64_param(p, "brightness") {
                a.brightness = v.clamp(-1.0, 1.0);
            }
            if let Some(v) = f64_param(p, "contrast") {
                a.contrast = v.clamp(-1.0, 1.0);
            }
            if let Some(v) = f64_param(p, "saturation") {
                a.saturation = Some(v.clamp(0.0, 4.0));
            }
            if let Some(v) = bool_param(p, "grayscale") {
                a.grayscale = v;
            }
            if let Some(v) = f64_param(p, "transparency") {
                fill.alpha = Some((1.0 - v).clamp(0.0, 1.0));
            }
        }
        Ok(())
    })
}

pub(super) fn picture_reset(s: &mut Session, p: &Value) -> Result<Value> {
    edit_shapes(s, p, "picture.reset", |sh| {
        if let deckcraft_model::ShapeKind::Picture { fill } = &mut sh.kind {
            fill.adjust = Default::default();
            fill.crop = [0.0; 4];
            fill.alpha = None;
            if let Some(a) = fill.artistic.take() {
                fill.media = a.original;
            }
        }
        sh.effects = None;
        sh.line = None;
        Ok(())
    })
}

pub(super) fn picture_change(s: &mut Session, p: &Value) -> Result<Value> {
    let (name, bytes) = crate::cmd::insert::media_bytes(p, "picture.change")?;
    let ct = crate::cmd::insert::content_type(&name, &bytes);
    let media = s.edit(|doc, _| doc.add_media(&name, ct, bytes).ok_or_else(|| bad("picture.change", NO_ID_SPACE)))?;
    edit_shapes(s, p, "picture.change", |sh| {
        if let deckcraft_model::ShapeKind::Picture { fill } = &mut sh.kind {
            fill.media = media;
            fill.crop = [0.0; 4];
            fill.artistic = None;
        }
        Ok(())
    })
}

pub(super) fn media_options(s: &mut Session, p: &Value) -> Result<Value> {
    edit_shapes(s, p, "media.options", |sh| {
        if let deckcraft_model::ShapeKind::Media(m) = &mut sh.kind {
            if let Some(v) = bool_param(p, "autoplay") {
                m.autoplay = v;
            }
            if let Some(v) = bool_param(p, "loop") {
                m.loop_play = v;
            }
            if let Some(v) = bool_param(p, "rewind") {
                m.rewind = v;
            }
            if let Some(v) = bool_param(p, "acrossSlides") {
                m.play_across_slides = v;
            }
            if let Some(v) = bool_param(p, "hide") {
                m.hide_while_not_playing = v;
            }
            if let Some(v) = bool_param(p, "fullScreen") {
                m.full_screen = v;
            }
            if let Some(v) = f64_param(p, "volume") {
                m.volume = v.clamp(0.0, 1.0);
            }
            let ms = |k: &str| p.get(k).and_then(Value::as_u64).map(|v| v.min(u32::MAX as u64) as u32);
            if let Some(v) = ms("trimStart") {
                m.trim_start_ms = v;
            }
            if let Some(v) = ms("trimEnd") {
                m.trim_end_ms = v;
            }
            if let Some(v) = ms("fadeIn") {
                m.fade_in_ms = v;
            }
            if let Some(v) = ms("fadeOut") {
                m.fade_out_ms = v;
            }
        }
        Ok(())
    })?;
    Ok(json!({}))
}
