//! NexusOffice: a new or edited chart is saved with a workbook whose cells hold the numbers it
//! shows, at the places its formulas name.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use craft_drawingml::xmlx::parse;
use craft_xlsx::{CellFormula, CellRef, CellValue, Document, Limits, Range, StringItem, Table, TableColumn, TablePart, Value};
use craft_xml::{El, Local};
use deckcraft_geom::Xfrm;
use deckcraft_model::chart::{Chart, ChartType, Series};
use deckcraft_model::{Presentation, Shape, ShapeId, ShapeKind, defaults};

fn deck(c: Chart) -> Presentation {
    let mut p = defaults::new_presentation(None);
    let id = ShapeId(p.alloc_id().unwrap());
    let kind = ShapeKind::Chart(Box::new(c));
    Arc::make_mut(&mut p.slides[0]).shapes.push(Shape { id, xfrm: Some(Xfrm::new(40.0, 40.0, 400.0, 300.0)), kind, ..Default::default() });
    p
}

fn chart(p: &mut Presentation) -> &mut Chart {
    let shapes = &mut Arc::make_mut(&mut p.slides[0]).shapes;
    shapes.iter_mut().find_map(|s| if let ShapeKind::Chart(c) = &mut s.kind { Some(&mut **c) } else { None }).unwrap()
}

/// Edits the chart as the commands do: its own XML no longer holds.
fn edited(pptx: &[u8], edit: impl FnOnce(&mut Chart)) -> Vec<u8> {
    let mut p = deckcraft_pptx::import(pptx).unwrap();
    let c = chart(&mut p);
    edit(c);
    c.raw = None;
    deckcraft_pptx::export(&p).unwrap()
}

fn part(pptx: &[u8], name: &str) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(Cursor::new(pptx)).unwrap();
    let mut out = vec![];
    zip.by_name(name).unwrap_or_else(|_| panic!("no {name}")).read_to_end(&mut out).unwrap();
    out
}

fn names(pptx: &[u8]) -> Vec<String> {
    zip::ZipArchive::new(Cursor::new(pptx)).unwrap().file_names().map(String::from).collect()
}

/// The chart part (the newer kind where there is one), its XML and the name of its workbook.
fn chart_part(pptx: &[u8]) -> (String, El, String) {
    let all = names(pptx);
    let name = ["ppt/charts/chartEx1.xml", "ppt/charts/chart1.xml"].into_iter().find(|n| all.iter().any(|a| a == n)).unwrap();
    let root = parse(&part(pptx, name)).unwrap();
    let id = root.find(Local("externalData")).expect("the chart names its workbook").attr_local("id").unwrap().to_owned();
    let rels = parse(&part(pptx, &format!("ppt/charts/_rels/{}.rels", name.rsplit('/').next().unwrap()))).unwrap();
    let rel = rels.elements().find(|r| r.attr("Id") == Some(&*id)).unwrap();
    assert!(rel.attr("Type").unwrap().ends_with("/package"));
    let book = rel.attr("Target").unwrap().replace("../", "ppt/");
    (name.to_owned(), root, book)
}

fn workbook(pptx: &[u8]) -> Document {
    Document::read(&part(pptx, &chart_part(pptx).2), &Limits::default()).unwrap()
}

fn cell(d: &Document, sheet: &str, at: CellRef) -> Value {
    let i = d.workbook.sheets.iter().position(|s| s.name == sheet).unwrap_or_else(|| panic!("no sheet {sheet}"));
    let rows = &d.worksheets[i].as_ref().unwrap().rows;
    let c = rows.iter().flat_map(|r| &r.cells).find(|c| c.at == at);
    c.map_or(Value::Empty, |c| c.value.resolve(&d.shared_strings, d.workbook.date_1904))
}

fn at(d: &Document, a1: &str) -> Value {
    cell(d, "Sheet1", CellRef::parse(a1).unwrap())
}

/// The cells `f` names, a list for each level of labels: innermost first.
fn cells(d: &Document, f: &str) -> Vec<Vec<Value>> {
    let (sheet, r) = f.rsplit_once('!').unwrap();
    let r = Range::parse(r).unwrap();
    let sheet = sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')).unwrap_or(sheet).replace("''", "'");
    let get = |row, col| cell(d, &sheet, CellRef::new(row, col));
    if r.first.row == r.last.row && r.first.col != r.last.col {
        return vec![(r.first.col..=r.last.col).map(|c| get(r.first.row, c)).collect()];
    }
    (r.first.col..=r.last.col).rev().map(|c| (r.first.row..=r.last.row).map(|row| get(row, c)).collect()).collect()
}

/// The points a cache holds, by their numbers.
fn points(cache: &El) -> Vec<String> {
    let n = cache.child_attr(Local("ptCount"), "val").or_else(|| cache.attr_local("ptCount")).unwrap().parse().unwrap();
    let mut out = vec![String::new(); n];
    for p in cache.children(Local("pt")) {
        out[p.attr_local("idx").unwrap().parse::<usize>().unwrap()] = p.deep_text();
    }
    out
}

/// Reads the file again and holds every point the chart part has against the cell its formula
/// names. Gives the number of cells compared.
fn check(pptx: &[u8]) -> usize {
    let (_, root, _) = chart_part(pptx);
    let book = workbook(pptx);
    let mut n = 0;
    let mut same = |f: &str, levels: &[Vec<String>]| {
        let found = cells(&book, f);
        assert_eq!(found.len(), levels.len(), "{f}");
        for (found, level) in found.iter().zip(levels) {
            assert_eq!(found.len(), level.len().max(1), "{f} covers the points");
            for (c, p) in found.iter().zip(level) {
                let ok = match c {
                    Value::Empty => p.is_empty(),
                    Value::Text(t) => **t == **p,
                    Value::Number(v) => p.parse() == Ok(*v),
                    _ => false,
                };
                assert!(ok, "{f}: the cell has {c:?}, the chart {p:?}");
                n += 1;
            }
        }
    };
    let refs = root.descendants().filter(|e| matches!(e.local(), "strRef" | "numRef"));
    for r in refs {
        let cache = r.child(Local("strCache")).or_else(|| r.child(Local("numCache"))).unwrap();
        same(&r.child_text(Local("f")).unwrap(), &[points(cache)]);
    }
    for d in root.descendants().filter(|e| matches!(e.local(), "strDim" | "numDim")) {
        same(&d.child_text(Local("f")).unwrap(), &d.children(Local("lvl")).map(points).collect::<Vec<_>>());
    }
    for t in root.descendants().filter(|e| e.name == "cx:txData" && e.child(Local("f")).is_some()) {
        same(&t.child_text(Local("f")).unwrap(), &[vec![t.child_text(Local("v")).unwrap().into_owned()]]);
    }
    n
}

const KINDS: [ChartType; 27] = [
    ChartType::Column,
    ChartType::StackedColumn,
    ChartType::PercentColumn,
    ChartType::Bar,
    ChartType::StackedBar,
    ChartType::PercentBar,
    ChartType::Line,
    ChartType::LineMarkers,
    ChartType::StackedLine,
    ChartType::Area,
    ChartType::StackedArea,
    ChartType::Pie,
    ChartType::Doughnut,
    ChartType::Scatter,
    ChartType::Bubble,
    ChartType::Radar,
    ChartType::FilledRadar,
    ChartType::Stock,
    ChartType::Surface,
    ChartType::Combo,
    ChartType::Histogram,
    ChartType::Pareto,
    ChartType::BoxWhisker,
    ChartType::Waterfall,
    ChartType::Funnel,
    ChartType::Treemap,
    ChartType::Sunburst,
];

/// A chart of each kind with what is hard to place: a gap, Vietnamese text, X values and bubble
/// sizes of its own, a series on the secondary axis.
fn sample(kind: ChartType) -> Chart {
    let mut c = Chart::sample(kind);
    c.lang = Some("vi-VN".into());
    c.series[0].name = "Doanh thu & lãi <tỉ đồng>".into();
    c.series[0].values[1] = None;
    c.series[0].values[2] = Some(-1234.5678);
    if let Some(l) = c.categories.first_mut() {
        *l = " Quý 1 ".into();
    }
    if let Some(s) = c.series.get_mut(1).filter(|_| matches!(kind, ChartType::Scatter | ChartType::Bubble)) {
        s.x_values = vec![Some(0.5), Some(1.5), None, Some(9.0)];
        s.sizes = vec![Some(3.0), Some(1.0), Some(2.0), Some(5.0)];
    }
    if kind == ChartType::Combo {
        c.series[2].secondary_axis = true;
    }
    c
}

#[test]
fn a_new_chart_of_any_kind_carries_its_numbers_in_a_workbook() {
    for kind in KINDS {
        check(&deckcraft_pptx::export(&deck(Chart::sample(kind))).unwrap());
        let c = sample(kind);
        let points: usize = c.series.iter().map(|s| s.values.len()).sum();
        let pptx = deckcraft_pptx::export(&deck(c.clone())).unwrap();
        assert!(check(&pptx) > points, "{kind:?}");
        // Unchanged, it goes back with that workbook.
        let mut back = deckcraft_pptx::import(&pptx).unwrap();
        // (A surface chart is written as an area chart.)
        assert!(chart(&mut back).kind == kind || kind == ChartType::Surface);
        let again = deckcraft_pptx::export(&back).unwrap();
        assert_eq!(part(&again, &chart_part(&again).2), part(&pptx, &chart_part(&pptx).2), "{kind:?}");
        check(&again);
        // Edited: a number, one more point, one more series.
        let more = edited(&pptx, |c| {
            c.series[0].values[1] = Some(77.25);
            if !c.categories.is_empty() {
                c.categories.push("Thêm".into());
            }
            c.category_levels.iter_mut().for_each(|l| l.push("Quý 4".into()));
            for s in &mut c.series {
                s.values.push(Some(6.5));
                if !s.x_values.is_empty() {
                    s.x_values.push(Some(12.0));
                }
                if !s.sizes.is_empty() {
                    s.sizes.push(Some(4.0));
                }
            }
            let n = c.series[0].values.len();
            c.series.push(Series { name: "Mới".into(), values: vec![Some(3.0); n], ..Default::default() });
        });
        assert!(check(&more) > points, "{kind:?}");
        let book = workbook(&more);
        assert_eq!(book.workbook.sheets.len(), 1, "{kind:?}: the same sheet took it");
        assert!(book.worksheets[0].as_ref().unwrap().rows.iter().flat_map(|r| &r.cells).any(|c| c.value == CellValue::Number(77.25)), "{kind:?}");
    }
}

/// The parts of `pptx` with the chart's workbook changed by `f`.
fn with_workbook(pptx: &[u8], f: impl FnOnce(&mut Document)) -> Vec<u8> {
    let (_, _, name) = chart_part(pptx);
    let mut d = workbook(pptx);
    f(&mut d);
    let bytes = d.write().unwrap();
    replaced(pptx, &name, |_| bytes.clone())
}

fn replaced(pptx: &[u8], name: &str, f: impl Fn(Vec<u8>) -> Vec<u8>) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for n in names(pptx) {
        let b = part(pptx, &n);
        out.start_file(&n, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&if n == name { f(b) } else { b }).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn number(d: &mut Document, a1: &str, v: f64, formula: Option<&str>) {
    let at = CellRef::parse(a1).unwrap();
    let ws = d.worksheets[0].as_mut().unwrap();
    let i = ws.rows.iter().position(|r| r.index == at.row).unwrap_or_else(|| {
        ws.rows.push(craft_xlsx::Row { index: at.row, ..Default::default() });
        ws.rows.len() - 1
    });
    ws.rows[i].cells.retain(|c| c.at != at);
    let formula = formula.map(|f| CellFormula { text: f.into(), ..Default::default() });
    ws.rows[i].cells.push(craft_xlsx::Cell { at, style: 0, value: CellValue::Number(v), formula, ..Default::default() });
}

/// A column chart whose workbook has what other software and people put there: a table over the
/// data, a formula beside it, a note below, another sheet.
fn rich() -> Vec<u8> {
    let mut c = Chart::sample(ChartType::Column);
    c.series.truncate(2);
    let pptx = deckcraft_pptx::export(&deck(c)).unwrap();
    with_workbook(&pptx, |d| {
        let columns = [" ", "Series 1", "Series 2"];
        d.shared_strings.push(StringItem::plain(" "));
        let blank = u32::try_from(d.shared_strings.len() - 1).unwrap();
        let ws = d.worksheets[0].as_mut().unwrap();
        let head = craft_xlsx::Cell { at: CellRef::new(0, 0), value: CellValue::Shared(blank), ..Default::default() };
        ws.rows[0].cells.insert(0, head);
        ws.tables.push(TablePart {
            part: String::new(),
            table: Table {
                id: Some(1),
                name: Some("Table1".into()),
                display_name: Some("Table1".into()),
                range: Range::parse("A1:C5").unwrap(),
                auto_filter: Some(El::new("autoFilter").with_attr("ref", "A1:C5")),
                columns: (1..).zip(columns).map(|(i, n)| TableColumn { id: Some(i), name: Some(n.into()), ..Default::default() }).collect(),
                ..Default::default()
            },
        });
        number(d, "H2", 8.4, Some("B2*2"));
        number(d, "H9", 2026.0, None);
        let mut notes = d.workbook.sheets[0].clone();
        (notes.name, notes.sheet_id, notes.rel_id, notes.part) = ("Ghi chú".into(), 2, String::new(), None);
        d.workbook.sheets.push(notes);
        let mut ws = craft_xlsx::Worksheet::default();
        ws.rows
            .push(craft_xlsx::Row { cells: vec![craft_xlsx::Cell { value: CellValue::Number(42.0), ..Default::default() }], ..Default::default() });
        d.worksheets.push(Some(ws));
    })
}

#[test]
fn an_edit_changes_the_cells_of_the_workbook_the_file_came_with() {
    let src = rich();
    assert!(check(&src) > 0);
    let before = workbook(&src);
    // Nothing but the look changed: the very same workbook.
    let titled = edited(&src, |c| c.title = Some("Khác".into()));
    assert_eq!(part(&titled, &chart_part(&titled).2), part(&src, &chart_part(&src).2));
    check(&titled);

    let out = edited(&src, |c| {
        c.series[0].values[0] = Some(99.5);
        c.series[1].name = "Chi phí".into();
        c.categories.push("Quý 5".into());
        c.series.iter_mut().for_each(|s| s.values.push(Some(7.0)));
        c.series.push(Series { name: "Lãi".into(), values: vec![Some(1.0); 5], ..Default::default() });
    });
    check(&out);
    let d = workbook(&out);
    assert_eq!((at(&d, "B2"), at(&d, "C1"), at(&d, "D1")), (Value::Number(99.5), Value::text("Chi phí"), Value::text("Lãi")));
    // The rest is as it was; what is worked out from the numbers is asked for again.
    assert_eq!(d.workbook.sheets.iter().map(|s| &*s.name).collect::<Vec<_>>(), ["Sheet1", "Ghi chú"]);
    assert_eq!(cell(&d, "Ghi chú", CellRef::new(0, 0)), Value::Number(42.0));
    assert_eq!((at(&d, "H9"), at(&d, "A1")), (at(&before, "H9"), Value::text(" ")));
    let formula = |d: &Document| d.worksheets[0].iter().flat_map(|w| &w.rows).flat_map(|r| &r.cells).find_map(|c| c.formula.clone()).map(|f| f.text);
    assert_eq!(formula(&d).as_deref(), Some("B2*2"));
    assert!(d.workbook.root.child("calcPr").is_some_and(|c| c.flag("fullCalcOnLoad", false)));
    // The table covers the data, each column named as its header cell is.
    let t = &d.worksheets[0].as_ref().unwrap().tables[0].table;
    assert_eq!(t.range.a1(), "A1:D6");
    assert_eq!(t.auto_filter.as_ref().unwrap().attr("ref"), Some("A1:D6"));
    assert_eq!(t.columns.iter().filter_map(|c| c.name.as_deref()).collect::<Vec<_>>(), [" ", "Series 1", "Chi phí", "Lãi"]);

    // Fewer points and series: their old numbers don't stay behind.
    let out = edited(&out, |c| {
        c.categories.truncate(2);
        c.series.truncate(1);
        c.series[0].values.truncate(2);
    });
    check(&out);
    let d = workbook(&out);
    for gone in ["A4", "B4", "B6", "C1", "C2", "D1", "D6"] {
        assert_eq!(at(&d, gone), Value::Empty, "{gone}");
    }
    assert_eq!(at(&d, "H9"), Value::Number(2026.0));
}

/// Data that would grow over a cell that isn't the chart's goes on a sheet of its own.
#[test]
fn an_edit_never_writes_over_what_is_not_the_charts() {
    let src = with_workbook(&rich(), |d| number(d, "B6", 500.0, None));
    let out = edited(&src, |c| {
        c.categories.push("Quý 5".into());
        c.series.iter_mut().for_each(|s| s.values.push(Some(7.0)));
    });
    check(&out);
    let d = workbook(&out);
    assert_eq!(at(&d, "B6"), Value::Number(500.0));
    assert_eq!((d.workbook.sheets.len(), d.workbook.active_tab), (3, Some(2)), "the sheet with the data opens");
}

/// A cell worked out by a formula holds the number the chart shows once the numbers change, and a
/// table its formulas name stays whole.
#[test]
fn formulas_in_the_data_do_not_bring_old_numbers_back() {
    let src = with_workbook(&rich(), |d| number(d, "C2", 2.6, Some("B2-1.6")));
    let d = workbook(&edited(&src, |c| c.series[0].values[0] = Some(50.0)));
    assert_eq!((at(&d, "B2"), at(&d, "C2")), (Value::Number(50.0), Value::Number(2.6)));
    let left: Vec<_> =
        d.worksheets[0].iter().flat_map(|w| &w.rows).flat_map(|r| &r.cells).filter(|c| c.formula.is_some()).map(|c| c.at.a1()).collect();
    assert_eq!(left, ["H2"]);

    let src = with_workbook(&rich(), |d| number(d, "H3", 14.9, Some("SUM(Table1[Series 2])")));
    let out = edited(&src, |c| c.series[1].name = "Chi phí".into());
    check(&out);
    let d = workbook(&out);
    assert_eq!(at(&d, "C1"), Value::text("Series 2"), "the table a formula names is left alone");
    assert_eq!(d.workbook.sheets.len(), 3);
}

/// Two series of one name can't head two columns of a table: the table goes, the data stays.
#[test]
fn a_table_that_cannot_hold_the_names_is_taken_away() {
    let out = edited(&rich(), |c| c.series[1].name = "Series 1".into());
    check(&out);
    let d = workbook(&out);
    assert!(d.worksheets[0].as_ref().unwrap().tables.is_empty());
    assert_eq!((d.workbook.sheets.len(), at(&d, "C1")), (2, Value::text("Series 1")));
}

/// A chart made a scatter chart has no X values: its points stand at 1, 2, 3…, and the names of its
/// categories stay in the workbook for when it is made another again.
#[test]
fn a_change_of_type_keeps_the_categories_in_the_workbook() {
    let src = rich();
    let before = workbook(&src);
    let out = edited(&src, |c| c.kind = ChartType::Scatter);
    check(&out);
    let d = workbook(&out);
    assert_eq!((at(&d, "A2"), at(&d, "B2")), (at(&before, "A2"), at(&before, "B2")));
}

/// Points along rows, on a sheet with a quoted name.
#[test]
fn a_workbook_with_the_data_in_rows_keeps_it_there() {
    let mut c = Chart::sample(ChartType::Column);
    c.series.truncate(2);
    let pptx = deckcraft_pptx::export(&deck(c.clone())).unwrap();
    let turned = with_workbook(&pptx, |d| {
        d.workbook.sheets[0].name = "Số liệu 'gốc'".into();
        let ws = d.worksheets[0].as_mut().unwrap();
        let mut all: Vec<_> = ws.rows.drain(..).flat_map(|r| r.cells).collect();
        all.iter_mut().for_each(|c| c.at = CellRef::new(c.at.col, c.at.row));
        all.sort_by_key(|c| c.at);
        for c in all {
            if ws.rows.last().is_none_or(|r| r.index != c.at.row) {
                ws.rows.push(craft_xlsx::Row { index: c.at.row, ..Default::default() });
            }
            ws.rows.last_mut().unwrap().cells.push(c);
        }
    });
    let turned = replaced(&turned, "ppt/charts/chart1.xml", |x| {
        let mut x = String::from_utf8(x).unwrap();
        for (from, to) in [
            ("Sheet1!$A$2:$A$5", "S!$B$1:$E$1"),
            ("Sheet1!$B$1<", "S!$A$2<"),
            ("Sheet1!$B$2:$B$5", "S!$B$2:$E$2"),
            ("Sheet1!$C$1<", "S!$A$3<"),
            ("Sheet1!$C$2:$C$5", "S!$B$3:$E$3"),
        ] {
            x = x.replace(from, &to.replace("S!", "'Số liệu ''gốc'''!"));
        }
        x.into_bytes()
    });
    check(&turned);
    let out = edited(&turned, |c| {
        c.series[1].values[3] = Some(81.0);
        c.categories.push("Quý 5".into());
        c.series.iter_mut().for_each(|s| s.values.push(Some(7.0)));
    });
    check(&out);
    let d = workbook(&out);
    assert_eq!(d.workbook.sheets.len(), 1);
    assert_eq!(cell(&d, "Số liệu 'gốc'", CellRef::parse("E3").unwrap()), Value::Number(81.0));
    assert_eq!(cell(&d, "Số liệu 'gốc'", CellRef::parse("F3").unwrap()), Value::Number(7.0));
}

/// A workbook that can't be read, or formulas that are no ranges, still end in one that matches.
#[test]
fn damaged_workbooks_and_odd_formulas_are_made_again() {
    let src = rich();
    let (name, _, book) = chart_part(&src);
    let grow = |c: &mut Chart| c.series[0].values[0] = Some(99.5);
    let broken = replaced(&src, &book, |_| b"not a workbook".to_vec());
    let out = edited(&broken, grow);
    check(&out);
    assert_eq!(workbook(&out).workbook.sheets.len(), 1);
    for odd in
        ["Sheet1!Doanh_thu", "[1]Sheet1!$B$2:$B$5", "Nope!$B$2:$B$5", "Sheet1!$B$2:$C$5", "(Sheet1!$B$2,Sheet1!$B$4)", "Sheet1!$1:$1048576", "", "!"]
    {
        let src = replaced(&src, &name, |x| String::from_utf8(x).unwrap().replace("Sheet1!$B$2:$B$5", odd).into_bytes());
        let out = edited(&src, grow);
        check(&out);
        assert!(workbook(&out).workbook.sheets.iter().any(|s| s.name == "Ghi chú"), "{odd}: the other sheets stay");
    }
}

/// A shared formula that starts in the chart's data and reaches a cell that isn't the chart's: that
/// cell keeps its formula, and the new numbers go on a sheet of their own.
#[test]
fn a_shared_formula_beyond_the_data_keeps_its_cells() {
    let shared = |text: &str, range: Option<&str>| CellFormula {
        kind: craft_xlsx::FormulaKind::Shared,
        text: text.into(),
        shared_index: Some(0),
        range: range.map(|r| Range::parse(r).unwrap()),
        ..Default::default()
    };
    let src = with_workbook(&rich(), |d| {
        number(d, "B7", 6.0, None);
        let ws = d.worksheets[0].as_mut().unwrap();
        for c in ws.rows.iter_mut().flat_map(|r| &mut r.cells) {
            match c.at.a1().as_str() {
                "B2" => c.formula = Some(shared("B2", Some("B2:B7"))),
                "B7" => c.formula = Some(shared("", None)),
                _ => {}
            }
        }
    });
    let formula =
        |d: &Document, a1: &str| d.worksheets[0].iter().flat_map(|w| &w.rows).flat_map(|r| &r.cells).any(|c| c.at.a1() == a1 && c.formula.is_some());
    assert!(formula(&workbook(&src), "B7"));
    let out = edited(&src, |c| c.series[0].values[2] = Some(50.0));
    check(&out);
    let d = workbook(&out);
    assert!(formula(&d, "B7"), "a cell that isn't the chart's keeps its formula");
    assert!(d.workbook.sheets.len() > workbook(&src).workbook.sheets.len(), "the numbers go on a sheet of their own");
}
