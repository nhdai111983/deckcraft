//! NexusOffice: what gives way in the top row when the window is too narrow for all of it. The
//! tabs are what people look for, so everything beside them gives way first: the search box
//! narrows, then becomes a button; Comments drops its word; the save state takes its short form; the
//! tabs stand closer together.
//! Only then do tabs move into the » menu, those of the selection before the main ones, never the
//! current one. A window narrower still (a small one at a large interface size) folds the other
//! buttons into the "⋯" menu, one after another.
//!
//! This is arithmetic alone; the row itself is drawn by [`crate::nexus_wps`]. Nexus Docs, Sheet
//! and Slide have the same copy.

/// The search box at its widest and narrowest, and as a button.
pub const SEARCH_WIDE: f32 = 220.0;
pub const SEARCH_NARROW: f32 = 140.0;
pub const SEARCH_BUTTON: f32 = 32.0;
/// Between the items on the right of the row.
pub const GAP: f32 = 6.0;
/// How much narrower a tab is where they stand close.
pub const CLOSER: f32 = 8.0;
/// The room a row needs beyond what a fuller form takes before it goes back to that form, so an
/// edge dragged to and fro by a pixel doesn't make it flicker.
const SLACK: f32 = 12.0;

/// One tab of the row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    pub width: f32,
    /// There for what is selected only (a table, a picture).
    pub contextual: bool,
    pub active: bool,
}

/// What the row holds, by width. The pairs are an item whole and in its short form; an item of no
/// width isn't there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub tabs: Vec<Tab>,
    /// What never gives way: File, the "⋯" button, the space between the parts.
    pub fixed: f32,
    /// The Quick Access buttons.
    pub quick: f32,
    pub save: [f32; 2],
    pub comments: [f32; 2],
    pub share: [f32; 2],
    /// Slide's button that starts the show.
    pub play: f32,
}

/// How far the row has given way: each step includes the ones before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// The search box is a box, as wide as there is room for.
    #[default]
    Whole,
    SearchButton,
    CommentsIcon,
    SaveShort,
    TabsClose,
    /// Tabs in the » menu.
    Tabs,
    ShareIcon,
    NoPlay,
    NoComments,
    NoSearch,
    NoQuick,
}

const STEPS: [Step; 11] = [
    Step::Whole,
    Step::SearchButton,
    Step::CommentsIcon,
    Step::SaveShort,
    Step::TabsClose,
    Step::Tabs,
    Step::ShareIcon,
    Step::NoPlay,
    Step::NoComments,
    Step::NoSearch,
    Step::NoQuick,
];

/// The row as it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub step: Step,
    /// The width of the search box or button.
    pub search: f32,
    /// Which tabs are in the row; the others are in the » menu.
    pub tabs: Vec<bool>,
}

impl Plan {
    /// Whether the row has given way as far as `step`.
    pub fn at(&self, step: Step) -> bool {
        self.step >= step
    }

    /// How wide `tab` is drawn.
    pub fn tab_width(&self, tab: &Tab) -> f32 {
        tab.at(self.step)
    }

    /// Whether the » menu holds a tab that is there for what is selected.
    pub fn hides_contextual(&self, row: &Row) -> bool {
        row.tabs.iter().zip(&self.tabs).any(|(t, shown)| t.contextual && !shown)
    }

    /// The less it shows, the greater.
    fn given(&self) -> (Step, usize) {
        (self.step, self.tabs.iter().filter(|t| !**t).count())
    }
}

fn width(w: f32) -> f32 {
    if w.is_finite() { w.max(0.0) } else { 0.0 }
}

impl Tab {
    fn at(&self, step: Step) -> f32 {
        width(self.width - if step >= Step::TabsClose { CLOSER } else { 0.0 })
    }
}

impl Row {
    /// What everything but the tabs takes at `step`, the search box at its narrowest.
    fn beside(&self, step: Step) -> f32 {
        let item = |w: f32| if width(w) > 0.0 { width(w) + GAP } else { 0.0 };
        let short = |pair: [f32; 2], from: Step| if step >= from { pair[1] } else { pair[0] };
        let unless = |gone: Step, w: f32| if step >= gone { 0.0 } else { w };
        let search = if step >= Step::SearchButton { SEARCH_BUTTON } else { SEARCH_NARROW };
        width(self.fixed)
            + unless(Step::NoQuick, width(self.quick))
            + item(short(self.save, Step::SaveShort))
            + item(unless(Step::NoSearch, search))
            + item(unless(Step::NoComments, short(self.comments, Step::CommentsIcon)))
            + item(unless(Step::NoPlay, self.play))
            + item(short(self.share, Step::ShareIcon))
    }

    fn fit(&self, room: f32, more: f32) -> Plan {
        for step in STEPS {
            let all: f32 = self.tabs.iter().map(|t| t.at(step)).sum();
            let left = room - self.beside(step);
            if step < Step::Tabs {
                if all <= left {
                    let search = if step == Step::Whole { (SEARCH_NARROW + left - all).min(SEARCH_WIDE) } else { SEARCH_BUTTON };
                    return Plan { step, search, tabs: vec![true; self.tabs.len()] };
                }
                continue;
            }
            let active: f32 = self.tabs.iter().filter(|t| t.active).map(|t| t.at(step)).sum();
            if active + more <= left || step == Step::NoQuick {
                return Plan { step, search: SEARCH_BUTTON, tabs: self.fit_in(left, more) };
            }
        }
        Plan::default()
    }

    /// The tabs `left` has room for: the main ones by their order, then those of the selection.
    fn fit_in(&self, left: f32, more: f32) -> Vec<bool> {
        let mut order: Vec<usize> = (0..self.tabs.len()).collect();
        order.sort_by_key(|i| self.tabs.get(*i).is_some_and(|t| t.contextual));
        let widths: Vec<(f32, bool)> = order.iter().filter_map(|i| self.tabs.get(*i)).map(|t| (t.at(Step::Tabs), t.active)).collect();
        let mut shown = vec![false; self.tabs.len()];
        for (i, fits) in order.into_iter().zip(fit_tabs(&widths, left, more)) {
            if let Some(s) = shown.get_mut(i) {
                *s = fits;
            }
        }
        shown
    }

    /// The row in `room`, with a » button `more` wide when tabs don't fit. `last` is the same row a
    /// frame ago: it stays as it is until there is room to spare for a fuller one.
    pub fn plan(&self, room: f32, more: f32, last: Option<&Plan>) -> Plan {
        let new = self.fit(room, more);
        let Some(last) = last.filter(|l| l.tabs.len() == self.tabs.len() && l.given() > new.given()) else { return new };
        let spare = self.fit(room - SLACK, more);
        if spare.given() <= new.given() {
            return new;
        }
        // The current tab may be another than it was.
        let current = self.tabs.iter().zip(&last.tabs).all(|(t, shown)| !t.active || *shown);
        if current && last.given() <= spare.given() { Plan { search: SEARCH_BUTTON, ..last.clone() } } else { spare }
    }
}

/// Which tabs fit `room`, given each tab's width and whether it must stay: all when they do, else
/// as many as fit in order with `more` kept for the » button, after those that must stay.
pub fn fit_tabs(widths: &[(f32, bool)], room: f32, more: f32) -> Vec<bool> {
    if widths.iter().map(|(x, _)| width(*x)).sum::<f32>() <= room + 0.5 {
        return vec![true; widths.len()];
    }
    let mut left = room - more - widths.iter().filter(|(_, stays)| *stays).map(|(x, _)| width(*x)).sum::<f32>();
    widths
        .iter()
        .map(|(x, stays)| {
            if *stays {
                return true;
            }
            if width(*x) <= left + 0.5 {
                left -= width(*x);
                true
            } else {
                left = f32::NEG_INFINITY;
                false
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MORE: f32 = 26.0;

    /// Nine main tabs and two of a table, `active` the current one.
    fn row(active: usize) -> Row {
        let widths = [84.0, 52.0, 38.0, 70.0, 53.0, 88.0, 70.0, 68.0, 46.0, 105.0, 88.0];
        let tabs = widths.iter().enumerate().map(|(i, w)| Tab { width: *w, contextual: i >= 9, active: i == active }).collect();
        Row { tabs, fixed: 160.0, quick: 130.0, save: [90.0, 60.0], comments: [90.0, 32.0], share: [87.0, 38.0], play: 28.0 }
    }

    fn used(r: &Row, p: &Plan) -> f32 {
        let hidden = p.tabs.iter().any(|t| !t);
        let tabs: f32 = r.tabs.iter().zip(&p.tabs).filter(|(_, s)| **s).map(|(t, _)| p.tab_width(t)).sum();
        let search = if p.at(Step::SearchButton) { 0.0 } else { p.search - SEARCH_NARROW };
        r.beside(p.step) + search + tabs + if hidden { MORE } else { 0.0 }
    }

    /// At every width: what is shown fits, nothing gives way while something before it hasn't, and
    /// the current tab is there.
    #[test]
    fn the_row_gives_way_in_order() {
        for active in [0, 8, 9, 10] {
            let r = row(active);
            let mut before: Option<Plan> = None;
            for room in (460..2560).rev() {
                let p = r.plan(room as f32, MORE, None);
                assert!(used(&r, &p) <= room as f32 + 0.5, "{room}: {p:?}");
                assert!(p.tabs[active], "{room}: the current tab");
                assert_eq!(p.tabs.iter().any(|t| !t), p.at(Step::Tabs), "{room}: tabs give way last");
                let main_hidden = r.tabs.iter().zip(&p.tabs).any(|(t, s)| !t.contextual && !s);
                let other_shown = r.tabs.iter().zip(&p.tabs).any(|(t, s)| t.contextual && !t.active && *s);
                assert!(!(main_hidden && other_shown), "{room}: a table's tab pushed a main one out");
                if let Some(b) = &before {
                    assert!(p.search <= b.search && p.step >= b.step, "{room}: {b:?} then {p:?}");
                }
                before = Some(p);
            }
        }
    }

    /// An edge that goes to and fro by a pixel changes the row once at most.
    #[test]
    fn a_pixel_does_not_make_the_row_flicker() {
        let r = row(0);
        for room in 460..1600 {
            let mut last = r.plan(room as f32, MORE, None);
            let mut changes = 0;
            for i in 0..10 {
                let next = r.plan((room + i % 2) as f32, MORE, Some(&last));
                assert!(used(&r, &next) <= (room + i % 2) as f32 + 0.5, "{room}");
                changes += usize::from(next.given() != last.given());
                last = next;
            }
            assert!(changes <= 1, "{room}: {changes} changes");
        }
    }

    /// Dragged wide again, the row is what it would have been there.
    #[test]
    fn a_wide_row_forgets_that_it_was_narrow() {
        let r = row(9);
        let narrow = r.plan(700.0, MORE, None);
        assert_eq!(r.plan(2000.0, MORE, Some(&narrow)), r.plan(2000.0, MORE, None));
        let junk = Row { tabs: vec![Tab { width: f32::NAN, contextual: false, active: true }], fixed: f32::INFINITY, ..row(0) };
        assert_eq!(junk.plan(f32::NAN, MORE, Some(&narrow)).tabs, [true]);
    }
}
