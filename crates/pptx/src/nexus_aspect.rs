//! NexusOffice: Lock aspect ratio in a `.pptx`, the `noChangeAspect` attribute of a shape's locks
//! (ECMA-376 Part 1, §20.1.2.2: `spLocks`, `picLocks`, `grpSpLocks`, `cxnSpLocks`,
//! `graphicFrameLocks`; without it the ratio is free). `craft-pptx` neither reads it nor lets it be
//! chosen: it writes it on every picture. So a slide's XML is looked through once more for the
//! shapes that differ from that.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use craft_xml::{El, Local};
use deckcraft_model::{Presentation, Shape, ShapeId};

use crate::PptxError;

/// Deepest group looked into.
const MAX_DEPTH: usize = 64;

fn count(xml: &[u8], what: &[u8]) -> usize {
    xml.windows(what.len()).filter(|w| *w == what).count()
}

/// Whether some shape on the slide may have a lock other than its kind's: any at all on
/// something that is no picture, or a picture without it.
fn may_differ(xml: &[u8]) -> bool {
    let pictures = count(xml, b"<p:pic>") + count(xml, b"<p:pic ");
    let usual = count(xml, b"<a:picLocks noChangeAspect=\"1\"");
    pictures != usual || count(xml, b"noChangeAspect") != usual
}

/// The part names of the slides, in order.
fn slide_parts(pkg: &mut craft_opc::LazyPackage<'_>) -> Vec<Option<String>> {
    let root = pkg.rels("").unwrap_or_default();
    let main = root.first("officeDocument").map(|r| r.target.clone()).unwrap_or_else(|| "ppt/presentation.xml".into());
    let Ok(Some(bytes)) = pkg.read_limited(&main, craft_pptx::MAX_XML_PART as u64) else { return vec![] };
    let Ok(el) = craft_drawingml::xmlx::parse(&bytes) else { return vec![] };
    let rels = pkg.rels(&main).unwrap_or_default();
    let Some(list) = el.child(Local("sldIdLst")) else { return vec![] };
    list.children(Local("sldId")).take(crate::MAX_SLIDE_ENTRIES).map(|s| Some(rels.target(s.attr_local("r:id")?)?.to_string())).collect()
}

/// The shapes under `e` whose lock isn't their kind's, by their id in the file; the first shape
/// with an id has it.
fn collect(e: &El, out: &mut HashMap<u32, bool>, seen: &mut HashSet<u32>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for shape in e.elements() {
        let nv = shape.elements().find(|c| c.local().starts_with("nv") && c.local().ends_with("Pr"));
        if let Some(nv) = nv
            && let Some(id) = nv.child(Local("cNvPr")).and_then(|c| c.attr_local("id")).and_then(craft_xml::value::to_u32_lossy)
            && seen.insert(id)
        {
            let locks = nv.elements().filter(|c| c.local() != "cNvPr").flat_map(El::elements).find(|l| l.local().ends_with("Locks"));
            let on = locks.and_then(|l| l.attr_local("noChangeAspect")).and_then(craft_xml::value::to_bool).unwrap_or(false);
            if on != (nv.local() == "nvPicPr") {
                out.insert(id, on);
            }
        }
        if matches!(shape.local(), "grpSp" | "AlternateContent" | "Choice" | "Fallback") {
            collect(shape, out, seen, depth + 1);
        }
    }
}

/// Puts the locks the slides of the file `bytes` have on the shapes of `pres`.
pub(crate) fn read(bytes: &[u8], pres: &mut Presentation) {
    let Ok(mut pkg) = craft_opc::LazyPackage::open(bytes, &craft_pptx::LIMITS) else { return };
    for (i, part) in slide_parts(&mut pkg).into_iter().enumerate() {
        let (Some(part), Some(slide)) = (part, pres.slides.get_mut(i)) else { continue };
        let Ok(Some(xml)) = pkg.read_limited(&part, craft_pptx::MAX_XML_PART as u64) else { continue };
        if !may_differ(&xml) {
            continue;
        }
        let Ok(el) = craft_drawingml::xmlx::parse(&xml) else { continue };
        let Some(tree) = el.child(Local("cSld")).and_then(|c| c.child(Local("spTree"))) else { continue };
        let mut locks = HashMap::new();
        collect(tree, &mut locks, &mut HashSet::new(), 0);
        for (id, on) in locks {
            if deckcraft_model::find_shape(&slide.shapes, ShapeId(id)).is_some_and(|s| s.keeps_aspect() != on)
                && let Some(shape) = deckcraft_model::find_shape_mut(&mut Arc::make_mut(slide).shapes, ShapeId(id))
            {
                shape.lock_aspect = Some(on);
            }
        }
    }
}

/// The shapes of a slide that say themselves whether the ratio is locked, by their id in the file.
fn chosen(shapes: &[Shape]) -> Vec<(u32, bool)> {
    let mut out = vec![];
    crate::assign_spids(shapes, |id, s| out.extend(s.lock_aspect.map(|on| (id, on))));
    out
}

/// Writes the locks of the slides of `p` that have been chosen into the package `bytes`.
pub(crate) fn write(p: &Presentation, bytes: Vec<u8>) -> Result<Vec<u8>, PptxError> {
    let wanted: Vec<Vec<(u32, bool)>> = p.slides.iter().map(|s| chosen(&s.shapes)).collect();
    if wanted.iter().all(Vec::is_empty) {
        return Ok(bytes);
    }
    let failed = |e: craft_opc::Error| PptxError::Write(e.to_string());
    let parts = slide_parts(&mut craft_opc::LazyPackage::open(&bytes, &craft_pptx::LIMITS).map_err(failed)?);
    let pkg = craft_opc::Package::open(&bytes, &craft_pptx::LIMITS).map_err(failed)?;
    let mut patched: HashMap<String, Vec<u8>> = HashMap::new();
    for (part, locks) in parts.into_iter().zip(&wanted) {
        let Some(part) = part.filter(|_| !locks.is_empty()) else { continue };
        let Some(Ok(mut xml)) = pkg.get(&part).map(|b| String::from_utf8(b.to_vec())) else { continue };
        for (id, on) in locks {
            set(&mut xml, *id, *on);
        }
        patched.insert(part, xml.into_bytes());
    }
    let entries: Vec<(String, Vec<u8>)> =
        pkg.names().filter_map(|name| Some((name.to_string(), patched.remove(name).or_else(|| pkg.get(name).map(<[u8]>::to_vec))?))).collect();
    craft_opc::zip_entries(&entries).map_err(failed)
}

/// Sets `noChangeAspect` on the first shape with `id` in a slide `craft-pptx` wrote.
fn set(xml: &mut String, id: u32, on: bool) {
    let Some(at) = xml.find(&format!("<p:cNvPr id=\"{id}\"")) else { return };
    // `<p:cNvSpPr …>`, `<p:cNvPicPr …>`…, right behind the shape's `cNvPr`.
    let Some(start) = xml.get(at + 1..).and_then(|rest| rest.find("<p:cNv")).map(|p| at + 1 + p) else { return };
    let Some(tail) = xml.get(start..) else { return };
    let name_len = tail.find([' ', '/', '>']).unwrap_or(0);
    let Some(locks) = tail.get(6..name_len).and_then(|n| n.strip_suffix("Pr")).and_then(|kind| {
        Some(match kind {
            "Sp" => "a:spLocks",
            "Pic" => "a:picLocks",
            "GrpSp" => "a:grpSpLocks",
            "CxnSp" => "a:cxnSpLocks",
            "GraphicFrame" => "a:graphicFrameLocks",
            _ => return None,
        })
    }) else {
        return;
    };
    let Some(end) = tail.find('>') else { return };
    let value = if on { "1" } else { "0" };
    if tail.get(..end).is_some_and(|tag| tag.ends_with('/')) {
        let name = tail.get(1..name_len).unwrap_or_default().to_owned();
        xml.replace_range(start + end - 1..=start + end, &format!("><{locks} noChangeAspect=\"{value}\"/></{name}>"));
        return;
    }
    let inside = start + end + 1;
    let open = format!("<{locks}");
    if !xml.get(inside..).is_some_and(|rest| rest.starts_with(&open)) {
        xml.insert_str(inside, &format!("{open} noChangeAspect=\"{value}\"/>"));
        return;
    }
    let attrs = inside + open.len();
    let Some(len) = xml.get(attrs..).and_then(|rest| rest.find('>')) else { return };
    let key = "noChangeAspect=\"";
    let old = xml.get(attrs..attrs + len).and_then(|a| a.find(key)).map(|p| attrs + p + key.len());
    match old {
        Some(old) => {
            let until = xml.get(old..).and_then(|rest| rest.find('"')).unwrap_or(0);
            xml.replace_range(old..old + until, value);
        }
        None => xml.insert_str(attrs, &format!(" noChangeAspect=\"{value}\"")),
    }
}

#[cfg(test)]
mod tests {
    use deckcraft_model::style::PictureFill;
    use deckcraft_model::{Geom, ShapeKind, defaults};

    use super::*;

    fn shape(id: u32, kind: ShapeKind, lock_aspect: Option<bool>, locked: bool) -> Shape {
        let xfrm = Some(deckcraft_geom::Xfrm::new(10.0, 10.0, 90.0, 60.0));
        Shape { id: ShapeId(id), name: format!("s{id}"), xfrm, kind, geom: Geom::default(), lock_aspect, locked, ..Default::default() }
    }

    /// Each kind of shape, locked in place or not, comes back with the ratio it was saved with.
    #[test]
    fn the_locks_come_back_from_a_file() {
        let picture = || ShapeKind::Picture { fill: PictureFill::default() };
        let line = || ShapeKind::Connector { start: None, end: None };
        let mut shapes = vec![];
        for (k, make) in [&(|| ShapeKind::Shape) as &dyn Fn() -> ShapeKind, &picture, &line].into_iter().enumerate() {
            for (n, lock) in [None, Some(true), Some(false)].into_iter().enumerate() {
                for locked in [false, true] {
                    shapes.push(shape(100 + shapes.len() as u32, make(), lock, locked));
                    let _ = (k, n);
                }
            }
        }
        let inner = shape(200, ShapeKind::Shape, Some(true), false);
        let group = ShapeKind::Group { children: vec![inner], child: deckcraft_geom::Xfrm::new(0.0, 0.0, 90.0, 60.0) };
        shapes.push(shape(201, group, Some(true), false));
        let mut p = defaults::new_presentation(None);
        p.slides.push(p.slides[0].clone());
        Arc::make_mut(&mut p.slides[1]).shapes = shapes;

        let back = crate::import(&crate::export(&p).unwrap()).unwrap();
        let mut seen = 0;
        deckcraft_model::walk(&p.slides[1].shapes, &mut |s, _| {
            let b = deckcraft_model::find_shape(&back.slides[1].shapes, s.id).unwrap_or_else(|| panic!("{} is gone", s.name));
            assert_eq!((b.keeps_aspect(), b.locked), (s.keeps_aspect(), s.locked), "{} {:?}", s.name, s.kind);
            seen += 1;
        });
        assert_eq!(seen, 20);
    }

    /// The attribute goes where the schema has it, whatever stands there already.
    #[test]
    fn the_attribute_is_put_into_what_is_there() {
        for (before, after) in [
            ("<p:cNvSpPr/>", r#"<p:cNvSpPr><a:spLocks noChangeAspect="1"/></p:cNvSpPr>"#),
            (r#"<p:cNvSpPr txBox="1"/>"#, r#"<p:cNvSpPr txBox="1"><a:spLocks noChangeAspect="1"/></p:cNvSpPr>"#),
            (r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#, r#"<p:cNvSpPr><a:spLocks noChangeAspect="1" noGrp="1"/></p:cNvSpPr>"#),
            (r#"<p:cNvPicPr><a:picLocks noChangeAspect="0"/></p:cNvPicPr>"#, r#"<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>"#),
            (
                r#"<p:cNvCxnSpPr><a:stCxn id="3" idx="0"/></p:cNvCxnSpPr>"#,
                r#"<p:cNvCxnSpPr><a:cxnSpLocks noChangeAspect="1"/><a:stCxn id="3" idx="0"/></p:cNvCxnSpPr>"#,
            ),
        ] {
            let wrap = |inner: &str| {
                format!(r#"<p:cNvPr id="17" name="a"/><p:cNvSpPr/><p:cNvPr id="7" name="b"><a:hlinkClick r:id=""/></p:cNvPr>{inner}<p:nvPr/>"#)
            };
            let mut xml = wrap(before);
            set(&mut xml, 7, true);
            assert_eq!(xml, wrap(after));
        }
    }
}
