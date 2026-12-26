//! NexusOffice: the style and colour parts beside a newer chart part (`chartEx`; [MS-ODRAWXML]
//! §2.24.4, the `cs:` namespace). PowerPoint refuses a whole presentation when one of its chartEx
//! parts lacks either of them, and paints from them what the chart names no colour for. Those a
//! file came with are kept; a chart without them gets ours.

use std::fmt::Write as _;

use craft_drawingml::chart::{Chart, ChartKept, ChartPart, ChartRel, ChartType};

const REL_STYLE: &str = "http://schemas.microsoft.com/office/2011/relationships/chartStyle";
const REL_COLORS: &str = "http://schemas.microsoft.com/office/2011/relationships/chartColorStyle";
const CT_STYLE: &str = "application/vnd.ms-office.chartstyle+xml";
const CT_COLORS: &str = "application/vnd.ms-office.chartcolorstyle+xml";

/// The namespaces both parts declare.
const ROOT: &str = concat!(
    r#"xmlns:cs="http://schemas.microsoft.com/office/drawing/2012/chartStyle" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#
);
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Gives a chartEx chart, on its way to the writer, its style and colours: those it has, those
/// of `old` (the parts the chart was read with), else ours.
pub(crate) fn complete(c: &mut Chart, old: &ChartKept) {
    let (kind, raw, kept) = (c.kind, c.raw.as_deref().unwrap_or_default(), &mut c.kept);
    let ours = [(REL_STYLE, CT_STYLE, "style", style_xml(kind)), (REL_COLORS, CT_COLORS, "colors", colors_xml())];
    for (rel_type, content_type, stem, xml) in ours {
        if part_of(kept, rel_type).is_some() {
            continue;
        }
        // One that names no part, or an empty one, would stand in the way.
        kept.rels.retain(|r| r.rel_type != rel_type);
        // Our own style is made for the kind of chart it was written with.
        let theirs = part_of(old, rel_type).filter(|p| !made_here(&p.bytes));
        let (content_type, bytes) = match theirs {
            Some(p) => (p.content_type.clone(), p.bytes.clone()),
            None => (content_type.to_owned(), xml.into_bytes()),
        };
        let same = |a: &str, b: &str| craft_opc::normalize(a) == craft_opc::normalize(b);
        let name = |n: usize| format!("ppt/charts/{stem}{n}.xml");
        let id = |n: usize| format!("rId{n}");
        let Some(name) = (1..).map(name).find(|n| !kept.parts.iter().any(|p| same(&p.name, n))) else { continue };
        // Nor one the chart names for a part it lost: it would get the style in its place.
        let Some(id) = (1..).map(id).find(|i| !kept.rels.iter().any(|r| r.id == *i) && !raw.contains(&format!("\"{i}\""))) else { continue };
        let target = name.rsplit('/').next().unwrap_or(&name).to_owned();
        kept.rels.push(ChartRel { id, rel_type: rel_type.into(), target, part: name.clone(), external: false });
        kept.parts.push(ChartPart { name, content_type, bytes, native_entry: None });
    }
}

fn part_of<'a>(kept: &'a ChartKept, rel_type: &str) -> Option<&'a ChartPart> {
    let mut rels = kept.rels.iter().filter(|r| !r.external && r.rel_type == rel_type);
    rels.find_map(|r| {
        let name = craft_opc::normalize(&r.part);
        kept.parts.iter().find(|p| !p.bytes.is_empty() && craft_opc::normalize(&p.name) == name)
    })
}

fn made_here(bytes: &[u8]) -> bool {
    [ChartType::Funnel, ChartType::BoxWhisker].into_iter().any(|k| style_xml(k).as_bytes() == bytes)
}

/// The colours of the series and points in turn: the theme's accents.
fn colors_xml() -> String {
    let accents: String = (1..=6).map(|i| format!(r#"<a:schemeClr val="accent{i}"/>"#)).collect();
    format!(r#"{HEAD}<cs:colorStyle {ROOT} meth="cycle" id="10">{accents}<cs:variation/></cs:colorStyle>"#)
}

/// The elements of a chart, in the order of the schema (`CT_ChartStyle`).
const ELEMENTS: [&str; 31] = [
    "axisTitle",
    "categoryAxis",
    "chartArea",
    "dataLabel",
    "dataLabelCallout",
    "dataPoint",
    "dataPoint3D",
    "dataPointLine",
    "dataPointMarker",
    "dataPointMarkerLayout",
    "dataPointWireframe",
    "dataTable",
    "downBar",
    "dropLine",
    "errorBar",
    "floor",
    "gridlineMajor",
    "gridlineMinor",
    "hiLoLine",
    "leaderLine",
    "legend",
    "plotArea",
    "plotArea3D",
    "seriesAxis",
    "seriesLine",
    "title",
    "trendline",
    "trendlineLabel",
    "upBar",
    "valueAxis",
    "wall",
];

/// How each element of a chart looks where the chart itself doesn't say.
fn style_xml(kind: ChartType) -> String {
    const AUTO: &str = r#"<cs:styleClr val="auto"/>"#;
    const FILL: &str = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let grey = |c: &str| format!(r#"<a:ln w="9525"><a:solidFill><a:srgbClr val="{c}"/></a:solidFill></a:ln>"#);
    let mut s = format!(r#"{HEAD}<cs:chartStyle {ROOT} id="395">"#);
    for e in ELEMENTS {
        if e == "dataPointMarkerLayout" {
            s.push_str(r#"<cs:dataPointMarkerLayout symbol="circle" size="5"/>"#);
            continue;
        }
        let filled = matches!(e, "dataPoint" | "dataPoint3D" | "dataPointMarker");
        let drawn = matches!(e, "dataPointLine" | "dataPointWireframe" | "trendline");
        let look = match e {
            // The line of a box is its median and its mean too: in the box's colour they vanish.
            "dataPoint" if kind == ChartType::BoxWhisker => format!("{FILL}{BOX_LINE}"),
            _ if filled => FILL.to_owned(),
            _ if drawn => format!(r#"<a:ln w="28575" cap="rnd">{FILL}<a:round/></a:ln>"#),
            "gridlineMajor" | "gridlineMinor" => grey("D9D9D9"),
            "categoryAxis" | "seriesLine" | "errorBar" | "leaderLine" => grey("A6A6A6"),
            _ => String::new(),
        };
        let line = if drawn || e == "dataPoint" { AUTO } else { "" };
        let fill = if filled { AUTO } else { "" };
        let _ = write!(
            s,
            r#"<cs:{e}><cs:lnRef idx="0">{line}</cs:lnRef><cs:fillRef idx="{}">{fill}</cs:fillRef><cs:effectRef idx="0"/><cs:fontRef idx="minor"><a:schemeClr val="tx1"/></cs:fontRef>"#,
            u8::from(filled)
        );
        if !look.is_empty() {
            let _ = write!(s, "<cs:spPr>{look}</cs:spPr>");
        }
        match e {
            "title" => s.push_str(r#"<cs:defRPr sz="1800"/>"#),
            "axisTitle" | "categoryAxis" | "dataLabel" | "legend" | "valueAxis" => s.push_str(r#"<cs:defRPr sz="1200"/>"#),
            _ => {}
        }
        let _ = write!(s, "</cs:{e}>");
    }
    s.push_str("</cs:chartStyle>");
    s
}

/// The dark line a box is drawn with here.
pub(crate) const BOX_LINE: &str = r#"<a:ln w="15875"><a:solidFill><a:srgbClr val="404040"/></a:solidFill></a:ln>"#;
