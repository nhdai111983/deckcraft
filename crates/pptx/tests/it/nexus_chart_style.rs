//! NexusOffice: PowerPoint opens a presentation only when each of its newer chart parts (`chartEx`)
//! has a style and a colour part beside it, and paints the chart from them.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use craft_drawingml::xmlx::parse;
use craft_xml::{El, Local};
use deckcraft_geom::Xfrm;
use deckcraft_model::chart::{Chart, ChartType};
use deckcraft_model::{Presentation, Shape, ShapeId, ShapeKind, defaults};

/// The types of the relationships, and the content types of the parts they must reach.
const BESIDE: [(&str, &str); 2] = [
    ("http://schemas.microsoft.com/office/2011/relationships/chartStyle", "application/vnd.ms-office.chartstyle+xml"),
    ("http://schemas.microsoft.com/office/2011/relationships/chartColorStyle", "application/vnd.ms-office.chartcolorstyle+xml"),
];

/// A slide for each list, with its charts.
fn deck(slides: &[&[ChartType]]) -> Presentation {
    let mut p = defaults::new_presentation(None);
    let blank = Arc::clone(&p.slides[0]);
    p.slides.clear();
    for kinds in slides {
        let mut slide = blank.clone();
        for kind in *kinds {
            let id = ShapeId(p.alloc_id().unwrap());
            let kind = ShapeKind::Chart(Box::new(Chart::sample(*kind)));
            Arc::make_mut(&mut slide).shapes.push(Shape { id, xfrm: Some(Xfrm::new(40.0, 40.0, 400.0, 300.0)), kind, ..Default::default() });
        }
        p.slides.push(slide);
    }
    p
}

fn charts(p: &mut Presentation) -> Vec<&mut Chart> {
    let shapes = p.slides.iter_mut().flat_map(|s| &mut Arc::make_mut(s).shapes);
    shapes.filter_map(|s| if let ShapeKind::Chart(c) = &mut s.kind { Some(&mut **c) } else { None }).collect()
}

type Parts = Vec<(String, Vec<u8>)>;

fn parts(pptx: &[u8]) -> Parts {
    let mut zip = zip::ZipArchive::new(Cursor::new(pptx)).unwrap();
    let read = |i| {
        let mut f = zip.by_index(i).unwrap();
        let mut data = vec![];
        f.read_to_end(&mut data).unwrap();
        (f.name().to_owned(), data)
    };
    (0..zip::ZipArchive::new(Cursor::new(pptx)).unwrap().len()).map(read).collect()
}

fn zipped(parts: &Parts) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, d) in parts {
        out.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(d).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn xml(parts: &Parts, name: &str) -> El {
    parse(&parts.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}")).1).unwrap()
}

/// The style and colour part of every chartEx part, held to be there and declared, no part twice.
fn beside(pptx: &[u8]) -> Vec<[Vec<u8>; 2]> {
    let all = parts(pptx);
    let mut names: Vec<_> = all.iter().map(|(n, _)| n.to_lowercase()).collect();
    names.sort();
    assert!(names.windows(2).all(|w| w[0] != w[1]), "a part is there twice");
    let types = xml(&all, "[Content_Types].xml");
    let mut used = vec![];
    let mut out = vec![];
    for (name, _) in all.iter().filter(|(n, _)| n.starts_with("ppt/charts/chartEx")) {
        let rels = xml(&all, &format!("ppt/charts/_rels/{}.rels", name.rsplit('/').next().unwrap()));
        let mut ids: Vec<_> = rels.elements().filter_map(|r| r.attr("Id")).collect();
        ids.sort_unstable();
        assert!(ids.windows(2).all(|w| w[0] != w[1]), "{ids:?}");
        out.push(BESIDE.map(|(rel, content_type)| {
            let found: Vec<_> = rels.elements().filter(|r| r.attr("Type") == Some(rel)).collect();
            assert_eq!(found.len(), 1, "{name}: {rel}");
            let target = format!("ppt/charts/{}", found[0].attr("Target").unwrap());
            let declared = types.elements().find(|t| t.attr("PartName") == Some(&format!("/{target}"))).and_then(|t| t.attr("ContentType"));
            assert_eq!(declared, Some(content_type), "{target}");
            assert!(!used.contains(&target), "{target} belongs to one chart");
            used.push(target.clone());
            all.iter().find(|(n, _)| *n == target).unwrap_or_else(|| panic!("no {target}")).1.clone()
        }));
    }
    out
}

const SEVEN: [ChartType; 7] = [
    ChartType::Waterfall,
    ChartType::Funnel,
    ChartType::BoxWhisker,
    ChartType::Treemap,
    ChartType::Sunburst,
    ChartType::Pareto,
    ChartType::Histogram,
];

#[test]
fn every_newer_chart_has_a_style_that_paints_it_and_colours() {
    for kind in SEVEN {
        let pptx = deckcraft_pptx::export(&deck(&[&[kind]])).unwrap();
        let found = beside(&pptx);
        let [[style, colors]] = found.as_slice() else { panic!("{kind:?}: {} chartEx parts", found.len()) };
        let point = parse(style).unwrap().child(Local("dataPoint")).cloned().unwrap();
        assert!(point.path(&[Local("spPr"), Local("solidFill")]).is_some(), "{kind:?}: the shapes would have no fill");
        assert!(parse(colors).unwrap().children(Local("schemeClr")).count() > 1);
        // Opened and saved, and edited: still there, once.
        let mut p = deckcraft_pptx::import(&pptx).unwrap();
        assert_eq!(beside(&deckcraft_pptx::export(&p).unwrap()), found);
        for c in charts(&mut p) {
            (c.raw, c.title) = (None, Some("Khác".into()));
        }
        assert_eq!(beside(&deckcraft_pptx::export(&p).unwrap()), found, "{kind:?}");
    }
}

#[test]
fn charts_on_one_slide_and_on_two_have_parts_of_their_own() {
    let one: &[&[ChartType]] = &[&[ChartType::Waterfall, ChartType::BoxWhisker, ChartType::Column]];
    let two: &[&[ChartType]] = &[&[ChartType::Treemap], &[ChartType::Funnel, ChartType::Pie]];
    for slides in [one, two] {
        let pptx = deckcraft_pptx::export(&deck(slides)).unwrap();
        assert_eq!(beside(&pptx).len(), 2);
        assert_eq!(beside(&deckcraft_pptx::export(&deckcraft_pptx::import(&pptx).unwrap()).unwrap()).len(), 2);
    }
}

/// The style and colours a file came with stay as they are, whether its chart was edited or not.
#[test]
fn a_file_keeps_the_style_and_colours_it_came_with() {
    let pptx = deckcraft_pptx::export(&deck(&[&[ChartType::Waterfall, ChartType::Funnel]])).unwrap();
    let mut all = parts(&pptx);
    let mut own = vec![];
    for (name, data) in &mut all {
        let Ok(root) = parse(data) else { continue };
        if name.starts_with("ppt/charts/") && matches!(root.name.as_str(), "cs:chartStyle" | "cs:colorStyle") {
            data.extend_from_slice(format!("<!-- {name} -->").as_bytes());
            own.push(data.clone());
        }
    }
    assert_eq!(own.len(), 4);
    let src = zipped(&all);
    let mut p = deckcraft_pptx::import(&src).unwrap();
    let held = |pptx: &[u8]| {
        let found = beside(pptx);
        assert_eq!(found.len(), 2);
        assert!(found.iter().flatten().all(|d| own.contains(d)));
    };
    let saved = deckcraft_pptx::export(&p).unwrap();
    held(&saved);
    held(&deckcraft_pptx::export(&deckcraft_pptx::import(&saved).unwrap()).unwrap());
    for c in charts(&mut p) {
        c.series[0].values[0] = Some(9.5);
        c.raw = None;
    }
    held(&deckcraft_pptx::export(&p).unwrap());
}

/// A file saved before these parts were written, or damaged so that one is missing, is mended.
#[test]
fn a_file_without_them_gets_them_when_saved() {
    let all = parts(&deckcraft_pptx::export(&deck(&[&[ChartType::Sunburst]])).unwrap());
    let root = |d: &[u8]| parse(d).map(|r| r.name).unwrap_or_default();
    for lost in [&["cs:chartStyle", "cs:colorStyle"][..], &["cs:colorStyle"]] {
        // The part goes, its relationship stays and leads nowhere.
        let left: Parts = all.iter().filter(|(_, d)| !lost.contains(&&*root(d))).cloned().collect();
        assert!(left.len() < all.len());
        let p = deckcraft_pptx::import(&zipped(&left)).unwrap();
        assert_eq!(beside(&deckcraft_pptx::export(&p).unwrap()).len(), 1);
    }
}

fn chart_xml(pptx: &[u8], name: &str) -> El {
    xml(&parts(pptx), name)
}

#[test]
fn the_tiles_of_a_treemap_and_a_sunburst_are_named() {
    for kind in [ChartType::Treemap, ChartType::Sunburst] {
        for labels in [false, true] {
            let mut p = deck(&[&[kind]]);
            charts(&mut p)[0].data_labels = labels;
            let pptx = deckcraft_pptx::export(&p).unwrap();
            let root = chart_xml(&pptx, "ppt/charts/chartEx1.xml");
            let show = root.find(Local("dataLabels")).unwrap().child(Local("visibility")).unwrap();
            assert_eq!((show.attr("categoryName"), show.attr("value")), (Some("1"), Some(if labels { "1" } else { "0" })));
            // Read back, the names don't switch the values on.
            let mut back = deckcraft_pptx::import(&pptx).unwrap();
            let c = &*charts(&mut back)[0];
            assert_eq!((c.data_labels, c.series_data_labels(&c.series[0])), (labels, labels));
        }
    }
}

/// The median and the mean of a box are drawn in its line, which must differ from its fill.
#[test]
fn a_box_has_a_line_of_its_own_colour() {
    let red = deckcraft_model::Fill::Solid { color: deckcraft_model::ColorRef::rgb(deckcraft_color::Rgba::rgb(200, 0, 0)) };
    let mut p = deck(&[&[ChartType::BoxWhisker]]);
    charts(&mut p)[0].series[1].fill = Some(red.clone());
    let pptx = deckcraft_pptx::export(&p).unwrap();
    let line = |e: &El| e.path(&[Local("spPr"), Local("ln"), Local("solidFill")]).map(El::to_xml);
    let [[style, _]] = beside(&pptx).try_into().unwrap();
    let by_style = line(parse(&style).unwrap().child(Local("dataPoint")).unwrap()).expect("a line");
    assert!(!by_style.contains("phClr"));
    let root = chart_xml(&pptx, "ppt/charts/chartEx1.xml");
    let painted: Vec<_> = root.descendants().filter(|e| e.name == "cx:series").filter_map(line).collect();
    assert_eq!(painted, [by_style], "a box painted by hand has it too");
    let mut back = deckcraft_pptx::import(&pptx).unwrap();
    assert_eq!(charts(&mut back)[0].series[1].fill, Some(red));
}

/// Gridlines without a colour are drawn black by PowerPoint: ours are light grey, and a file's own
/// look survives an edit.
#[test]
fn gridlines_are_light_unless_the_file_says_otherwise() {
    let color = |pptx: &[u8]| {
        let root = chart_xml(pptx, "ppt/charts/chart1.xml");
        let lines = root.find(Local("majorGridlines")).unwrap();
        lines.find(Local("srgbClr")).map(|c| c.attr("val").unwrap().to_owned())
    };
    for kind in [ChartType::Column, ChartType::Bar, ChartType::Line, ChartType::Scatter, ChartType::Radar, ChartType::Stock] {
        let pptx = deckcraft_pptx::export(&deck(&[&[kind]])).unwrap();
        let grey = color(&pptx).unwrap_or_else(|| panic!("{kind:?}"));
        let mut own = parts(&pptx);
        for (name, d) in &mut own {
            if name == "ppt/charts/chart1.xml" {
                *d = String::from_utf8(d.clone()).unwrap().replace(&grey, "12AB34").into_bytes();
            }
        }
        let mut p = deckcraft_pptx::import(&zipped(&own)).unwrap();
        for c in charts(&mut p) {
            (c.raw, c.title) = (None, Some("Khác".into()));
        }
        assert_eq!(color(&deckcraft_pptx::export(&p).unwrap()).as_deref(), Some("12AB34"), "{kind:?}");
    }
}
