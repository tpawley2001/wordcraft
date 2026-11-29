//! Bar tabs (`w:tab w:val="bar"`, RTF `\tb`) as Word lays them out (Word for Windows 16.0, measured
//! on Courier New 12 RTF probes): a bar tab is not a tab stop, so a tab character goes past it to
//! the next real stop; Word instead draws a thin vertical rule at the bar's position, measured from
//! the text column's left edge like any tab stop (a left indent doesn't move it), one segment per
//! line of the paragraph, covering the paragraph's space before and after too, drawn even where
//! text crosses it.

use super::lay;
use crate::Document;
use crate::display::{self, Draw};
use wordcraft_doc::props::{LineSpacing, TabAlign, TabLeader, TabStop};
use wordcraft_doc::{CharProps, Paragraph, para_block};

fn stop(pos: f32, align: TabAlign) -> TabStop {
    TabStop { pos, align, leader: TabLeader::None }
}

fn para(text: &str, tabs: Vec<TabStop>) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps { font: Some("Courier New".into()), size: Some(12.0), ..Default::default() });
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    p.props.tabs = Some(tabs);
    p
}

fn doc(paras: Vec<Paragraph>) -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    d.settings.default_tab = 36.0;
    d.body = paras.into_iter().map(para_block).collect();
    d
}

fn draws(d: &Document) -> Vec<Draw> {
    let l = lay(d);
    display::page_display(d, &l.pages[0], &display::DisplayOptions::default())
}

/// The x of the first glyph showing the first character of `needle`, in any glyph run.
fn x_of(items: &[Draw], needle: &str) -> f32 {
    for it in items {
        if let Draw::Glyphs { glyphs, text, ranges, .. } = it
            && let Some(at) = text.find(needle)
        {
            if let Some(i) = ranges.iter().position(|r| r.start <= at && at < r.end.max(r.start + 1)) {
                return glyphs[i].1;
            }
            if text.starts_with(needle) {
                return glyphs[0].1;
            }
        }
    }
    panic!("{needle:?} is not drawn: {items:?}")
}

/// The vertical solid lines drawn: `(x, top, bottom, width)`.
fn verticals(items: &[Draw]) -> Vec<(f32, f32, f32, f32)> {
    let mut v: Vec<_> = items
        .iter()
        .filter_map(|it| match it {
            Draw::Line { x0, y0, x1, y1, width, .. } if (x0 - x1).abs() < 0.01 && (y1 - y0).abs() > 1.0 => {
                Some((*x0, y0.min(*y1), y0.max(*y1), *width))
            }
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.1.total_cmp(&b.1));
    v
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

/// The line pitch of single-spaced Courier New 12 in the test fonts (Word's Courier New line is
/// 13.59 pt; the test fonts lay it out in a substitute with its own line height, so the rules are
/// compared with the line the layout actually made).
fn line_height() -> f32 {
    let items = draws(&doc(vec![para("P", Vec::new()), para("Q", Vec::new())]));
    let y = |needle: &str| {
        items
            .iter()
            .find_map(|it| match it {
                Draw::Glyphs { glyphs, text, .. } if text.starts_with(needle) => Some(glyphs[0].2),
                _ => None,
            })
            .unwrap()
    };
    y("Q") - y("P")
}

/// Word: `\tb2880` only, "A<tab>B": B at the 0.5 in default stop (108.02 on the page, A at 72.02),
/// not at the bar's 2 in.
#[test]
fn a_tab_skips_a_bar_tab_to_the_default_stop() {
    let items = draws(&doc(vec![para("A\tB", vec![stop(144.0, TabAlign::Bar)])]));
    let a = x_of(&items, "A");
    let b = x_of(&items, "B");
    assert!(near(b - a, 36.0, 0.1), "B at the default stop 36 pt from A, not the bar at 144: A {a} B {b}");
}

/// Word: left stops at 1 in and 3 in with a bar at 2 in: B at 1 in, C at 3 in (144.02 / 288.05 on
/// the page with A at 72.02).
#[test]
fn a_tab_between_left_stops_skips_the_bar() {
    let tabs = vec![stop(72.0, TabAlign::Left), stop(144.0, TabAlign::Bar), stop(216.0, TabAlign::Left)];
    let items = draws(&doc(vec![para("A\tB\tC", tabs)]));
    let a = x_of(&items, "A");
    assert!(near(x_of(&items, "B") - a, 72.0, 0.1), "B at the 1 in stop");
    assert!(near(x_of(&items, "C") - a, 216.0, 0.1), "C at the 3 in stop, past the bar");
}

/// Word draws the bar as a thin vertical rule at the bar position (2 in from the text column's left
/// edge: page x 216.11 with the margin at 72), as tall as the line (one-line paragraph, Courier New
/// 12 single: 72.08 to 85.52 on the page, the line's own box).
#[test]
fn a_bar_tab_draws_a_vertical_rule_at_its_position() {
    let items = draws(&doc(vec![para("A\tB", vec![stop(144.0, TabAlign::Bar)])]));
    let a = x_of(&items, "A");
    let v = verticals(&items);
    assert_eq!(v.len(), 1, "one rule for a one-line paragraph: {v:?}");
    let (x, top, bottom, w) = v[0];
    assert!(near(x - a, 144.0, 0.25), "rule at the bar's 144 pt from the column edge: x {x}, A {a}");
    assert!(w > 0.0 && w <= 0.75, "a thin rule (Word's PDF: 0.14 pt): {w}");
    let lh = line_height();
    assert!(near(bottom - top, lh, 0.3), "as tall as the line {lh} (Word 13.44..13.56): {top}..{bottom}");
}

/// Word: a bar tab draws even where the text runs over it (12 X's from 72 to 158.4, bar at 0.5 in:
/// rule at 108.08).
#[test]
fn the_rule_is_drawn_over_text_that_crosses_it() {
    let items = draws(&doc(vec![para("XXXXXXXXXXXX", vec![stop(36.0, TabAlign::Bar)])]));
    let a = x_of(&items, "X");
    let v = verticals(&items);
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(near(v[0].0 - a, 36.0, 0.25), "{v:?} from {a}");
}

/// Word: a left indent of 1 in doesn't move the bar (still 216.11 on the page), and a four-line
/// paragraph gets one segment per line (72.08-85.52, 85.64-99.20, 99.32-112.76, 112.88-126.32):
/// together they run from the first line's top to the last line's bottom without a visible gap.
#[test]
fn every_line_gets_its_segment_and_the_indent_does_not_move_it() {
    let mut p = para(&"word ".repeat(40), vec![stop(144.0, TabAlign::Bar)]);
    p.props.indent_left = Some(72.0);
    let plain = para("Z", Vec::new());
    let items = draws(&doc(vec![plain, p]));
    let origin = x_of(&items, "Z");
    let v = verticals(&items);
    assert!(!v.is_empty(), "the bar is drawn");
    assert!(v.iter().all(|s| near(s.0 - origin, 144.0, 0.25)), "measured from the column edge, not the indent: {v:?} origin {origin}");
    let lines = (v.last().unwrap().2 - v[0].1) / line_height();
    assert!(near(lines, 4.0, 0.1), "spans the paragraph's four lines: {v:?}");
    for w in v.windows(2) {
        assert!(w[1].1 - w[0].2 < 0.5, "no gap between segments: {v:?}");
    }
}

/// Word: space before and after are inside the rule. 12 pt after: 72.08 to 97.52 (line + 12);
/// next paragraph with the same bar continues from 97.64; a paragraph without the bar has none.
/// 24 pt before with an exact 24 pt line: one segment 72.08 to 119.96 (24 + 24).
#[test]
fn the_rule_covers_space_before_and_after() {
    let mut one = para("One", vec![stop(144.0, TabAlign::Bar)]);
    one.props.space_after = Some(12.0);
    let mut two = para("Two", vec![stop(144.0, TabAlign::Bar)]);
    two.props.space_after = Some(12.0);
    let items = draws(&doc(vec![one, two, para("Plain", Vec::new())]));
    let v = verticals(&items);
    let total = v.last().unwrap().2 - v[0].1;
    assert!(near(total, 2.0 * (line_height() + 12.0), 0.5), "both paragraphs with their space after: {v:?}");
    let plain_top = items
        .iter()
        .find_map(|it| match it {
            Draw::Glyphs { glyphs, text, .. } if text.starts_with("Plain") => Some(glyphs[0].2),
            _ => None,
        })
        .unwrap();
    assert!(v.iter().all(|s| s.2 < plain_top - 5.0), "nothing beside the paragraph without a bar: {v:?}");

    let mut exact = para("Exact", vec![stop(144.0, TabAlign::Bar)]);
    exact.props.space_before = Some(24.0);
    exact.props.line_spacing = Some(LineSpacing::Exactly(24.0));
    let v = verticals(&draws(&doc(vec![exact])));
    let total = v.last().unwrap().2 - v[0].1;
    assert!(near(total, 48.0, 0.5), "space before + the exact line: {v:?}");
}
