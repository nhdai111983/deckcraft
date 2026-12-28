//! NexusOffice: the workbook embedded beside a chart, which other software opens to edit the
//! chart's numbers (ECMA-376 Part 1, §21.2: `c:externalData`, `c:f`). A chart that
//! is new or was edited is saved with one whose cells hold what the chart shows, and formulas that
//! point at them.
//!
//! The workbook a file came with is brought up to date in place: only the cells the chart's
//! formulas point at change, and the rest of it stays. Where the new data doesn't fit there (it
//! would land on something else, or a formula isn't a plain range), it goes on a sheet added to
//! that workbook; a workbook that can't be read is made again.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use craft_drawingml::chart as cd;
use craft_xlsx::{
    Cell, CellRef, CellValue, Document, FormulaKind, Limits, MAX_COLS, MAX_ROWS, Range, Row, SheetEntry, SheetKind, StringItem, TableColumn, Value,
    Visibility, Worksheet, quote_sheet,
};
use craft_xml::El;
use deckcraft_model::chart::{Chart, ChartType, DataRefs, Series};

const REL_PACKAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";
const CT_XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
/// The relationship the chart part points at its workbook with.
pub(crate) const REL_ID: &str = "rId1";
/// Most cells a chart's old ranges may cover.
const MAX_CELLS: u64 = 4_000_000;
/// The longest text a cell holds, in UTF-16 units (Excel's limit, which other software follows).
const MAX_TEXT: usize = 32_767;

/// A chart's workbook, and the formulas of its series.
pub(crate) struct Made {
    pub refs: Vec<cd::SeriesRefs>,
    /// The points run along a row, not down a column.
    pub across: bool,
    pub kept: cd::ChartKept,
}

/// The workbook for `c` as it now is. `None` when it doesn't fit in one.
pub(crate) fn make(c: &Chart) -> Option<Made> {
    let wanted = Wanted::of(c);
    let old = kept_workbook(c);
    let doc = old.and_then(|p| Document::read(&p.bytes, &limits()).ok());
    let (doc, plan, changed) = match doc {
        Some(doc) => match in_place(&doc, &c.data_refs, &wanted) {
            Some(done) => done,
            None => new_sheet(doc, &wanted)?,
        },
        None => new_sheet(Document::default(), &wanted)?,
    };
    let refs = plan.columns.iter().map(|s| s.refs(&doc, plan.across)).collect::<Option<Vec<_>>>()?;
    let part = match old {
        Some(p) => {
            let bytes = if changed { doc.write().ok()? } else { p.bytes.clone() };
            // A workbook made again is a plain one, whatever the old one was.
            let plain = doc.workbook.root.name.is_empty();
            let (name, content_type) =
                if plain { ("ppt/embeddings/chart.xlsx".into(), CT_XLSX.into()) } else { (p.name.clone(), p.content_type.clone()) };
            cd::ChartPart { name, content_type, bytes, native_entry: None }
        }
        None => {
            cd::ChartPart { name: "ppt/embeddings/chart.xlsx".into(), content_type: CT_XLSX.into(), bytes: doc.write().ok()?, native_entry: None }
        }
    };
    let rel = cd::ChartRel {
        id: REL_ID.into(),
        rel_type: REL_PACKAGE.into(),
        target: format!("../embeddings/{}", part.name.rsplit('/').next().unwrap_or("chart.xlsx")),
        part: part.name.clone(),
        external: false,
    };
    Some(Made { refs, across: plan.across, kept: cd::ChartKept { rels: vec![rel], parts: vec![part] } })
}

/// An embedded workbook is small; one that unpacks to more than this is made again.
fn limits() -> Limits {
    Limits { package: craft_opc::Limits::new(20_000, 128 << 20, 256 << 20), ..Limits::default() }
}

fn kept_workbook(c: &Chart) -> Option<&deckcraft_model::chart::ChartPart> {
    let rel = c.kept.rels.iter().find(|r| !r.external && r.rel_type.rsplit('/').next() == Some("package"))?;
    let name = craft_opc::normalize(&rel.part);
    c.kept.parts.iter().find(|p| craft_opc::normalize(&p.name).eq_ignore_ascii_case(&name))
}

// ---------------------------------------------------------------------------
// What the cells must hold
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Val {
    /// A text; an empty one is an empty cell.
    Text(String),
    /// A number, or a gap: a cell without a number.
    Num(Option<f64>),
}

impl Val {
    const EMPTY: Val = Val::Text(String::new());

    fn text(s: &str) -> Val {
        Val::Text(clipped(s))
    }

    fn is_blank(&self) -> bool {
        matches!(self, Val::Num(None)) || *self == Val::EMPTY
    }
}

fn clipped(s: &str) -> String {
    let mut units = 0;
    s.chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= MAX_TEXT
        })
        .collect()
}

/// The labels of a series' points: one column a level, the outermost first.
type Levels = Vec<Vec<Val>>;

struct Column {
    name: Val,
    /// Which of [`Wanted::labels`].
    labels: Option<usize>,
    values: Vec<Val>,
    sizes: Option<Vec<Val>>,
}

struct Wanted {
    labels: Vec<Levels>,
    series: Vec<Column>,
    /// The X values are made up for a chart that was of another type: they get a column of their
    /// own, and the names of its categories stay for when it is made another again.
    made_up: bool,
}

fn numbers(v: &[Option<f64>]) -> Vec<Val> {
    v.iter().map(|v| Val::Num(v.filter(|v| v.is_finite()))).collect()
}

fn texts(v: &[String]) -> Vec<Val> {
    v.iter().map(|s| Val::text(s)).collect()
}

impl Wanted {
    fn of(c: &Chart) -> Wanted {
        let mut out = Wanted {
            labels: vec![],
            series: vec![],
            made_up: matches!(c.kind, ChartType::Scatter | ChartType::Bubble) && c.series.iter().all(|s| s.x_values.is_empty()),
        };
        for s in &c.series {
            let labels = labels(c, s).map(|l| {
                out.labels.iter().position(|o| *o == l).unwrap_or_else(|| {
                    out.labels.push(l);
                    out.labels.len() - 1
                })
            });
            // A bubble without a size of its own is drawn, and written, with size 1.
            let sizes =
                (c.kind == ChartType::Bubble).then(|| if s.sizes.is_empty() { vec![Val::Num(Some(1.0)); s.values.len()] } else { numbers(&s.sizes) });
            out.series.push(Column { name: Val::text(&s.name), labels, values: numbers(&s.values), sizes });
        }
        out
    }
}

fn labels(c: &Chart, s: &Series) -> Option<Levels> {
    if matches!(c.kind, ChartType::Scatter | ChartType::Bubble) {
        // Points without an X stand at 1, 2, 3….
        let made = || (1..=s.values.len()).map(|i| Val::Num(Some(i as f64))).collect();
        return Some(vec![if s.x_values.is_empty() { made() } else { numbers(&s.x_values) }]);
    }
    if !c.kind.is_chartex() {
        return Some(vec![if c.categories.is_empty() { vec![Val::EMPTY; s.values.len()] } else { texts(&c.categories) }]);
    }
    if c.categories.is_empty() {
        return None;
    }
    Some(c.category_levels.iter().rev().chain([&c.categories]).map(|l| texts(l)).collect())
}

// ---------------------------------------------------------------------------
// Where they stand
// ---------------------------------------------------------------------------

/// A run of points: `lines` side by side from `line` on, each from `pos` on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    sheet: usize,
    line: u32,
    lines: u32,
    pos: u32,
    len: u32,
    /// The cell a new one takes its look from.
    like: Option<CellRef>,
}

fn at(across: bool, line: u32, pos: u32) -> CellRef {
    if across { CellRef::new(line, pos) } else { CellRef::new(pos, line) }
}

impl Span {
    fn new(sheet: usize, line: u32, pos: u32) -> Span {
        Span { sheet, line, lines: 1, pos, len: 1, like: None }
    }

    fn of(sheet: usize, r: Range, across: bool) -> Span {
        let (a, b) = (r.first, r.last);
        let (rows, cols) = (b.row - a.row + 1, b.col - a.col + 1);
        let like = Some(b);
        if across {
            Span { sheet, line: a.row, lines: rows, pos: a.col, len: cols, like }
        } else {
            Span { sheet, line: a.col, lines: cols, pos: a.row, len: rows, like }
        }
    }

    fn sized(self, lines: usize, len: usize) -> Option<Span> {
        Some(Span { lines: u32::try_from(lines).ok()?.max(1), len: u32::try_from(len).ok()?.max(1), ..self })
    }

    fn range(&self, across: bool) -> Option<Range> {
        let last = at(across, self.line.checked_add(self.lines - 1)?, self.pos.checked_add(self.len - 1)?);
        (last.row < MAX_ROWS && last.col < MAX_COLS).then(|| Range::new(at(across, self.line, self.pos), last))
    }

    fn cells(self, across: bool) -> impl Iterator<Item = CellRef> {
        (0..self.lines).flat_map(move |l| (0..self.len).map(move |p| at(across, self.line.saturating_add(l), self.pos.saturating_add(p))))
    }

    /// `Sheet1!$B$2:$B$5`.
    fn formula(&self, doc: &Document, across: bool) -> Option<String> {
        let r = self.range(across)?;
        let name = quote_sheet(&doc.workbook.sheets.get(self.sheet)?.name);
        let cell = |c: CellRef| format!("${}${}", c.a1().trim_end_matches(|x: char| x.is_ascii_digit()), c.row + 1);
        Some(if r.is_single() { format!("{name}!{}", cell(r.first)) } else { format!("{name}!{}:{}", cell(r.first), cell(r.last)) })
    }
}

struct Spans {
    name: Span,
    labels: Option<Span>,
    values: Span,
    sizes: Option<Span>,
}

impl Spans {
    fn refs(&self, doc: &Document, across: bool) -> Option<cd::SeriesRefs> {
        let or = |s: &Option<Span>| match s {
            Some(s) => s.formula(doc, across).map(Some),
            None => Some(None),
        };
        Some(cd::SeriesRefs {
            name: Some(self.name.formula(doc, across)?),
            categories: or(&self.labels)?,
            values: Some(self.values.formula(doc, across)?),
            sizes: or(&self.sizes)?,
        })
    }
}

struct Plan {
    across: bool,
    columns: Vec<Spans>,
}

/// A cell of a sheet, by the sheet's place in the workbook.
type Place = (usize, CellRef);
/// What cells must hold, and the cell each takes its look from when it is new.
type Targets = BTreeMap<Place, (Val, Option<CellRef>)>;

impl Plan {
    /// What each cell must hold. `None` when two series want different things of one cell, or it
    /// is off the grid.
    fn targets(&self, w: &Wanted) -> Option<Targets> {
        let mut out = Targets::new();
        for (s, c) in self.columns.iter().zip(&w.series) {
            let levels = c.labels.and_then(|l| w.labels.get(l));
            let runs = [(Some(s.name), Some(std::slice::from_ref(&c.name))), (Some(s.values), Some(&*c.values)), (s.sizes, c.sizes.as_deref())];
            let labels = s.labels.into_iter().flat_map(|span| {
                levels
                    .into_iter()
                    .flatten()
                    .zip(0..)
                    .map(move |(l, i)| (Some(Span { line: span.line.saturating_add(i), lines: 1, ..span }), Some(&**l)))
            });
            for (span, vals) in runs.into_iter().chain(labels) {
                let (Some(span), Some(vals)) = (span, vals) else { continue };
                span.range(self.across)?;
                for (cell, i) in span.cells(self.across).zip(0..) {
                    let v = vals.get(i).cloned().unwrap_or(Val::EMPTY);
                    if let Some((old, _)) = out.get(&(span.sheet, cell))
                        && *old != v
                    {
                        return None;
                    }
                    out.insert((span.sheet, cell), (v, span.like));
                }
            }
        }
        Some(out)
    }
}

// ---------------------------------------------------------------------------
// A sheet of its own
// ---------------------------------------------------------------------------

/// Adds a sheet with the chart's data: the names in the first row, the labels in the first
/// columns, a column a series.
fn new_sheet(mut doc: Document, w: &Wanted) -> Option<(Document, Plan, bool)> {
    let sheet = doc.workbook.sheets.len();
    let taken = |n: &str| doc.workbook.sheets.iter().any(|s| s.name.eq_ignore_ascii_case(n));
    let name = (1..).map(|i| format!("Sheet{i}")).find(|n| !taken(n))?;
    let id = doc.workbook.sheets.iter().map(|s| s.sheet_id).max().unwrap_or(0).checked_add(1)?;
    doc.workbook.sheets.push(SheetEntry {
        name,
        sheet_id: id,
        visibility: Visibility::Visible,
        rel_id: String::new(),
        kind: SheetKind::Worksheet,
        part: None,
    });
    // It is the sheet that opens. Two selected sheets would be edited together.
    for v in doc.worksheets.iter_mut().flatten().flat_map(|s| &mut s.part.features.views) {
        v.tab_selected = None;
    }
    doc.workbook.active_tab = u32::try_from(sheet).ok().filter(|i| *i > 0);
    doc.worksheets.push(Some(Worksheet::default()));

    let mut line = 0;
    let mut placed: HashMap<usize, Span> = HashMap::new();
    let mut columns = vec![];
    for c in &w.series {
        if let Some(l) = c.labels
            && !placed.contains_key(&l)
        {
            let levels = w.labels.get(l)?;
            let span = Span::new(sheet, line, 1).sized(levels.len(), levels.iter().map(Vec::len).max().unwrap_or(0))?;
            line = span.line.checked_add(span.lines)?;
            placed.insert(l, span);
        }
        let values = Span::new(sheet, line, 1).sized(1, c.values.len())?;
        let name = Span::new(sheet, line, 0);
        line += 1;
        let sizes = match &c.sizes {
            Some(s) => {
                line += 1;
                Some(Span::new(sheet, line - 1, 1).sized(1, s.len())?)
            }
            None => None,
        };
        columns.push(Spans { name, labels: c.labels.and_then(|l| placed.get(&l).copied()), values, sizes });
    }
    let plan = Plan { across: false, columns };
    write_cells(&mut doc, &plan.targets(w)?)?;
    Some((doc, plan, true))
}

// ---------------------------------------------------------------------------
// The workbook the chart came with
// ---------------------------------------------------------------------------

/// A plain range (`Sheet1!$B$2:$B$5`) of a worksheet that was read.
fn resolve(doc: &Document, formula: &str) -> Option<(usize, Range)> {
    let f = formula.trim();
    let f = f.strip_prefix('=').unwrap_or(f);
    let f = f.strip_prefix('(').and_then(|f| f.strip_suffix(')')).unwrap_or(f);
    let (sheet, cells) = f.rsplit_once('!')?;
    let sheet = match sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        Some(quoted) => quoted.replace("''", "'"),
        None => sheet.to_owned(),
    };
    let lower = sheet.to_lowercase();
    let i = doc.workbook.sheets.iter().position(|s| s.name.to_lowercase() == lower)?;
    doc.worksheets.get(i)?.as_ref()?;
    Range::parse(cells).filter(|r| r.count() <= MAX_CELLS).map(|r| (i, r))
}

/// Where a series' data stood.
struct Was {
    name: Option<Span>,
    labels: Option<Span>,
    values: Option<Span>,
    sizes: Option<Span>,
}

/// The ranges the formulas name. `None` when one isn't a plain range.
fn stood(doc: &Document, refs: &[DataRefs]) -> Option<(bool, Vec<Was>)> {
    let find = |f: &Option<String>| match f {
        Some(f) => resolve(doc, f).map(Some),
        None => Some(None),
    };
    let ranges = refs.iter().map(|r| Some([find(&r.name)?, find(&r.categories)?, find(&r.values)?, find(&r.sizes)?])).collect::<Option<Vec<_>>>()?;
    let several = |i: usize| ranges.iter().filter_map(move |r| r.get(i).copied().flatten()).map(|(_, r)| r).find(|r| !r.is_single());
    let row = |r: Range| r.first.row == r.last.row;
    let across = match (several(2).or_else(|| several(1)), ranges.first()) {
        (Some(r), _) => row(r),
        // One point: the name stands beside it or above it.
        (None, Some([Some((_, n)), _, Some((_, v)), _])) => n.first.row == v.first.row,
        _ => false,
    };
    let cells: u64 = ranges.iter().flatten().flatten().map(|(_, r)| r.count()).sum();
    if cells > MAX_CELLS {
        return None;
    }
    let all = ranges
        .into_iter()
        .map(|r| {
            let [name, labels, values, sizes] = r.map(|r| r.map(|(i, r)| Span::of(i, r, across)));
            Was { name, labels, values, sizes }
        })
        .collect::<Vec<_>>();
    let one = |s: &Option<Span>| s.is_none_or(|s| s.lines == 1);
    let plain = all.iter().all(|w| one(&w.values) && one(&w.sizes) && w.name.is_none_or(|n| n.lines == 1 && n.len == 1));
    plain.then_some((across, all))
}

/// Places the series where they stood, and new ones on the lines behind.
fn place(was: &[Was], w: &Wanted) -> Option<Vec<Spans>> {
    let first = was.first()?;
    let base = first.values?;
    let head = |v: Span| Some(Span { lines: 1, len: 1, pos: v.pos.checked_sub(1)?, like: None, ..v });
    let base_name = first.name.or_else(|| head(base))?;
    let all = was.iter().flat_map(|w| [w.name, w.labels, w.values, w.sizes]).flatten().filter(|s| s.sheet == base.sheet);
    let mut free = all.map(|s| s.line.saturating_add(s.lines)).max()?;
    let mut next = |lines: u32| {
        let line = free;
        free = free.saturating_add(lines);
        line
    };
    let mut out: Vec<Spans> = vec![];
    for (i, c) in w.series.iter().enumerate() {
        let old = was.get(i);
        let labels = match c.labels.and_then(|l| w.labels.get(l)) {
            None => None,
            Some(levels) => {
                let same = || w.series.first().filter(|f| f.labels == c.labels).and(out.first()).and_then(|s| s.labels);
                let span = match old.and_then(|o| o.labels).filter(|_| !w.made_up).or_else(same) {
                    Some(s) if s.lines as usize == levels.len() => s,
                    // The chart holds the innermost level only.
                    Some(s) if levels.len() == 1 => Span { line: s.line + s.lines - 1, ..s },
                    Some(_) => return None,
                    None => Span { line: next(u32::try_from(levels.len()).ok()?), ..base },
                };
                Some(span.sized(levels.len(), levels.iter().map(Vec::len).max().unwrap_or(0))?)
            }
        };
        let values = match old {
            Some(o) => o.values?,
            None => Span { line: next(1), ..base },
        };
        let name = match old {
            Some(o) => o.name.or_else(|| head(values))?,
            None => Span { line: values.line, ..base_name },
        };
        let sizes = match &c.sizes {
            Some(s) => Some(old.and_then(|o| o.sizes).unwrap_or_else(|| Span { line: next(1), ..base }).sized(1, s.len())?),
            None => None,
        };
        out.push(Spans { name, labels, values: values.sized(1, c.values.len())?, sizes });
    }
    Some(out)
}

/// Every cell that held the chart's data. What a column that is no longer drawn held (the sizes of
/// a chart that has none now, outer categories) isn't among them: it stays.
fn owned(was: &[Was], now: &[Spans], across: bool) -> BTreeSet<Place> {
    let mut spans: Vec<Span> = vec![];
    for (i, w) in was.iter().enumerate() {
        spans.extend(w.name.into_iter().chain(w.values));
        match now.get(i) {
            Some(s) => {
                spans.extend(w.sizes.filter(|_| s.sizes.is_some()));
                let within = |(old, new): &(Span, Span)| old.sheet == new.sheet && (old.line..old.line.saturating_add(old.lines)).contains(&new.line);
                spans.extend(w.labels.zip(s.labels).filter(within).map(|(old, new)| Span { line: new.line, lines: new.lines, ..old }));
            }
            None => {
                spans.extend(w.sizes);
                let shared = was.iter().take(now.len()).any(|o| o.labels.map(|l| (l.sheet, l.line)) == w.labels.map(|l| (l.sheet, l.line)));
                spans.extend(w.labels.filter(|_| !shared));
            }
        }
    }
    spans.into_iter().flat_map(|s| s.cells(across).map(move |c| (s.sheet, c))).collect()
}

/// The workbook with its cells brought up to date, and whether any had to change.
fn in_place(doc: &Document, refs: &[DataRefs], w: &Wanted) -> Option<(Document, Plan, bool)> {
    let (across, was) = stood(doc, refs)?;
    let plan = Plan { across, columns: place(&was, w)? };
    let mut targets = plan.targets(w)?;
    let own = owned(&was, &plan.columns, across);
    let mut doc = doc.clone();
    for ws in doc.worksheets.iter_mut().flatten() {
        ws.rows.sort_by_key(|r| r.index);
        ws.rows.iter_mut().for_each(|r| r.cells.sort_by_key(|c| c.at));
    }
    // Cells the data grows over must be free.
    for (place, (v, _)) in targets.iter().filter(|(p, _)| !own.contains(*p)) {
        let free = shown(&doc, place) == Value::Empty && find(&doc, place).is_none_or(|c| c.formula.is_none());
        if !free && !(shows(&doc, place, v) && !v.is_blank()) {
            return None;
        }
    }
    let merged = |(sheet, cell): &Place| {
        let ws = doc.worksheets.get(*sheet).and_then(Option::as_ref);
        ws.is_some_and(|ws| ws.part.merges.iter().any(|m| m.contains(*cell) && m.first != *cell))
    };
    if targets.keys().any(merged) {
        return None;
    }
    for place in own {
        targets.entry(place).or_insert((Val::EMPTY, None));
    }
    if targets.iter().all(|(p, (v, _))| shows(&doc, p, v)) {
        return Some((doc, plan, false));
    }
    if shared_reaches_out(&doc, &targets) {
        return None;
    }
    fix_values(&mut doc, &targets);
    let stale: Targets = targets.iter().filter(|(p, (v, _))| !shows(&doc, p, v)).map(|(p, v)| (*p, v.clone())).collect();
    write_cells(&mut doc, &stale)?;
    tables(&mut doc, &targets)?;
    recalculate(&mut doc);
    Some((doc, plan, true))
}

fn find<'a>(doc: &'a Document, (sheet, at): &Place) -> Option<&'a Cell> {
    let ws = doc.worksheets.get(*sheet)?.as_ref()?;
    let row = ws.rows.get(ws.rows.binary_search_by_key(&at.row, |r| r.index).ok()?)?;
    row.cells.get(row.cells.binary_search_by_key(at, |c| c.at).ok()?)
}

fn shown(doc: &Document, place: &Place) -> Value {
    find(doc, place).map_or(Value::Empty, |c| c.value.resolve(&doc.shared_strings, doc.workbook.date_1904))
}

/// Whether a cell already gives the chart `v`.
fn shows(doc: &Document, place: &Place, v: &Val) -> bool {
    match (shown(doc, place), v) {
        (Value::Empty, v) => v.is_blank(),
        (Value::Text(t), Val::Text(v)) => *t == **v,
        // A chart reads a number cell as the text of the number, and a text cell as no number.
        (Value::Number(n), Val::Text(v)) => v.trim().parse() == Ok(n),
        (Value::Number(n), Val::Num(v)) => *v == Some(n),
        (Value::Text(_) | Value::Error(_), Val::Num(None)) => true,
        _ => false,
    }
}

/// Turns the formulas of the chart's cells into the values they gave: worked out again from
/// numbers that changed, they would no longer give what the chart shows.
/// A shared formula whose first cell holds the chart's data and that reaches cells that aren't:
/// those cells have no text of their own, so making the first one a number would take their
/// formulas too.
fn shared_reaches_out(doc: &Document, targets: &Targets) -> bool {
    let groups: BTreeSet<(usize, u32)> = targets
        .keys()
        .filter_map(|place| {
            let f = find(doc, place)?.formula.as_ref()?;
            (f.kind == FormulaKind::Shared && f.range.is_some()).then_some((place.0, f.shared_index?))
        })
        .collect();
    groups.iter().any(|&(sheet, group)| {
        let Some(ws) = doc.worksheets.get(sheet).and_then(Option::as_ref) else { return false };
        ws.rows.iter().flat_map(|r| &r.cells).any(|c| {
            c.formula.as_ref().is_some_and(|f| f.kind == FormulaKind::Shared && f.shared_index == Some(group))
                && !targets.contains_key(&(sheet, c.at))
        })
    })
}

fn fix_values(doc: &mut Document, targets: &Targets) {
    let mut groups: BTreeSet<(usize, u32)> = BTreeSet::new();
    for place in targets.keys() {
        let Some(cell) = find_mut(doc, place) else { continue };
        let Some(f) = cell.formula.take() else { continue };
        cell.cell_metadata = None;
        if f.kind == FormulaKind::Shared && f.range.is_some() {
            groups.extend(f.shared_index.map(|i| (place.0, i)));
        }
    }
    // The other cells of a shared formula have no text of their own without its first one.
    for (sheet, group) in groups {
        let Some(ws) = doc.worksheets.get_mut(sheet).and_then(Option::as_mut) else { continue };
        for c in ws.rows.iter_mut().flat_map(|r| &mut r.cells) {
            if c.formula.as_ref().is_some_and(|f| f.kind == FormulaKind::Shared && f.shared_index == Some(group)) {
                c.formula = None;
            }
        }
    }
}

fn find_mut<'a>(doc: &'a mut Document, (sheet, at): &Place) -> Option<&'a mut Cell> {
    let ws = doc.worksheets.get_mut(*sheet)?.as_mut()?;
    let i = ws.rows.binary_search_by_key(&at.row, |r| r.index).ok()?;
    let row = ws.rows.get_mut(i)?;
    let i = row.cells.binary_search_by_key(at, |c| c.at).ok()?;
    row.cells.get_mut(i)
}

/// The cell, made when there is none. The rows and their cells are in order.
fn slot(ws: &mut Worksheet, at: CellRef, style: u32) -> Option<&mut Cell> {
    let i = match ws.rows.binary_search_by_key(&at.row, |r| r.index) {
        Ok(i) => i,
        Err(i) => {
            ws.rows.insert(i, Row { index: at.row, ..Row::default() });
            i
        }
    };
    let row = ws.rows.get_mut(i)?;
    let i = match row.cells.binary_search_by_key(&at, |c| c.at) {
        Ok(i) => i,
        Err(i) => {
            row.cells.insert(i, Cell { at, style, ..Cell::default() });
            i
        }
    };
    row.cells.get_mut(i)
}

fn write_cells(doc: &mut Document, targets: &Targets) -> Option<()> {
    let mut strings: HashMap<String, u32> = HashMap::new();
    for (place, (v, like)) in targets {
        if v.is_blank() && find(doc, place).is_none() {
            continue;
        }
        let style = like.and_then(|c| find(doc, &(place.0, c))).map_or(0, |c| c.style);
        let value = match v {
            Val::Num(v) => v.map_or(CellValue::Empty, CellValue::Number),
            Val::Text(t) if t.is_empty() => CellValue::Empty,
            Val::Text(t) => {
                let i = match strings.get(t) {
                    Some(i) => *i,
                    None => {
                        let i = u32::try_from(doc.shared_strings.len()).ok()?;
                        doc.shared_strings.push(StringItem::plain(t));
                        strings.insert(t.clone(), i);
                        i
                    }
                };
                CellValue::Shared(i)
            }
        };
        let cell = slot(doc.worksheets.get_mut(place.0)?.as_mut()?, place.1, style)?;
        cell.value = value;
        cell.value_metadata = None;
        cell.phonetic = false;
    }
    Some(())
}

/// Asks for the other formulas to be worked out again when the workbook opens.
fn recalculate(doc: &mut Document) {
    let mut cells = doc.worksheets.iter().flatten().flat_map(|w| &w.rows).flat_map(|r| &r.cells);
    if !cells.any(|c| c.formula.is_some()) {
        return;
    }
    let root = &mut doc.workbook.root;
    if root.child("calcPr").is_none() {
        // The schema's order: what may stand before it, else the sheets.
        const BEFORE: [&str; 4] = ["definedNames", "externalReferences", "functionGroups", "sheets"];
        let at = BEFORE.iter().find_map(|n| root.children.iter().position(|c| matches!(c, craft_xml::Node::El(e) if e.name == *n)));
        root.children.insert(at.map_or(root.children.len(), |i| i + 1), El::new("calcPr").into());
    }
    if let Some(c) = root.child_mut("calcPr") {
        c.set_attr("fullCalcOnLoad", 1);
    }
}

// ---------------------------------------------------------------------------
// Tables over the data
// ---------------------------------------------------------------------------

/// Keeps the tables of the sheets true to their cells: one the data has outgrown grows with it,
/// and its columns are named as its header cells are (software repairs a file where they differ).
/// `None` when a formula names what would change.
fn tables(doc: &mut Document, targets: &Targets) -> Option<()> {
    let sheets: BTreeSet<usize> = targets.keys().map(|p| p.0).collect();
    for sheet in sheets {
        let mut list = std::mem::take(&mut doc.worksheets.get_mut(sheet)?.as_mut()?.tables);
        let ranges: Vec<Range> = list.iter().map(|t| t.table.range).collect();
        let mut drop = vec![];
        for (i, t) in list.iter_mut().enumerate() {
            let touched = targets.keys().any(|p| p.0 == sheet && t.table.range.contains(p.1));
            if !touched {
                continue;
            }
            let before = t.table.clone();
            let others = ranges.iter().enumerate().filter(|(o, _)| *o != i).map(|(_, r)| *r).collect::<Vec<_>>();
            grow(doc, sheet, targets, &others, &mut t.table);
            let named = rename(doc, sheet, targets, &mut t.table);
            let kept = before.columns.iter().zip(&t.table.columns).all(|(a, b)| a.name == b.name);
            if (!named || !kept) && named_by_formula(doc, &before) {
                return None;
            }
            if !named {
                drop.push(i);
            }
        }
        let mut i = 0;
        list.retain(|_| {
            i += 1;
            !drop.contains(&(i - 1))
        });
        doc.worksheets.get_mut(sheet)?.as_mut()?.tables = list;
    }
    Some(())
}

fn named_by_formula(doc: &Document, t: &craft_xlsx::Table) -> bool {
    let Some(name) = t.display_name.as_ref().or(t.name.as_ref()) else { return false };
    let key = format!("{}[", name.to_lowercase());
    let cells = doc.worksheets.iter().flatten().flat_map(|w| &w.rows).flat_map(|r| &r.cells);
    let cells = cells.filter_map(|c| c.formula.as_ref()).map(|f| f.text.as_str());
    let names = doc.workbook.defined_names.iter().map(|n| n.formula.as_str());
    let own = t.columns.iter().flat_map(|c| [&c.calculated_formula, &c.totals_row_formula]).flatten().map(|f| f.0.as_str());
    cells.chain(names).chain(own).any(|f| f.to_lowercase().contains(&key))
}

fn headed(t: &craft_xlsx::Table) -> bool {
    t.header_row_count != Some(0)
}

fn grow(doc: &Document, sheet: usize, targets: &Targets, others: &[Range], t: &mut craft_xlsx::Table) {
    let r = t.range;
    let filled = targets.iter().filter(|(p, (v, _))| p.0 == sheet && !v.is_blank()).map(|(p, _)| p.1);
    let mut last = filled.fold(r.last, |l, c| CellRef::new(l.row.max(c.row), l.col.max(c.col)));
    if t.totals_row_count.unwrap_or(0) > 0 {
        last.row = r.last.row;
    }
    let to = Range::new(r.first, last);
    if to == r
        || others.iter().any(|o| o.first.row <= to.last.row && o.last.row >= to.first.row && o.first.col <= to.last.col && o.last.col >= to.first.col)
    {
        return;
    }
    let Some(ws) = doc.worksheets.get(sheet).and_then(Option::as_ref) else { return };
    let foreign = |c: &Cell| to.contains(c.at) && !r.contains(c.at) && !targets.contains_key(&(sheet, c.at)) && c.value != CellValue::Empty;
    if ws.rows.iter().flat_map(|r| &r.cells).any(foreign) {
        return;
    }
    let mut columns = t.columns.clone();
    let mut id = columns.iter().filter_map(|c| c.id).max().unwrap_or(0);
    for col in r.last.col + 1..=to.last.col {
        id = id.saturating_add(1);
        let name = match shown(doc, &(sheet, CellRef::new(r.first.row, col))) {
            Value::Text(name) if headed(t) => name.to_string(),
            _ => return,
        };
        columns.push(TableColumn { id: Some(id), name: Some(name), ..TableColumn::default() });
    }
    t.columns = columns;
    t.range = to;
    if let Some(f) = t.auto_filter.as_mut() {
        let end = CellRef::new(to.last.row - t.totals_row_count.unwrap_or(0).min(to.last.row - to.first.row), to.last.col);
        f.set_attr("ref", Range::new(to.first, end).a1());
    }
}

/// Names the columns as their header cells are. `false` when those can't name columns: one is
/// empty, or two are the same.
fn rename(doc: &Document, sheet: usize, targets: &Targets, t: &mut craft_xlsx::Table) -> bool {
    let first = t.range.first;
    if headed(t) {
        for (c, i) in t.columns.iter_mut().zip(0..) {
            let place = (sheet, CellRef::new(first.row, first.col.saturating_add(i)));
            if !targets.contains_key(&place) {
                continue;
            }
            match shown(doc, &place) {
                Value::Text(t) if !t.trim().is_empty() && !t.chars().any(char::is_control) && t.chars().count() <= 255 => {
                    c.name = Some(t.to_string())
                }
                _ => return false,
            }
        }
    }
    // The cells hold values now, not the column's formula.
    for (c, i) in t.columns.iter_mut().zip(0..) {
        let col = first.col.saturating_add(i);
        if targets.keys().any(|p| p.0 == sheet && p.1.col == col) {
            c.calculated_formula = None;
        }
    }
    let names: BTreeSet<String> = t.columns.iter().filter_map(|c| c.name.as_ref()).map(|n| n.to_lowercase()).collect();
    names.len() == t.columns.len()
}
