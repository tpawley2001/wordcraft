//! What a decimal tab lines up on the stop (#7290). [MS-OI29500] 2.1.556 note b and Word
//! (measured): the first '.' found before the text's first number has ended; otherwise the end
//! of that number (a number is digits and commas); with neither, the text ends at the stop, as
//! after a right tab. The search stops at the next tab.

use crate::{DocLayout, LayoutCache, LayoutOptions, layout};
use wordcraft_doc::props::{CharProps, TabAlign, TabStop};
use wordcraft_doc::{Document, Pos};

/// The tab stop, from the left indent, points.
const STOP: f32 = 200.0;
/// JetBrains Mono's advance is 600/1000 em: 6 pt at 10 pt.
const SIZE: f32 = 10.0;
const ADV: f32 = 6.0;

/// One paragraph per text, each a decimal tab at [`STOP`] then the text, in JetBrains Mono.
fn doc(texts: &[&str]) -> Document {
    crate::test_fonts();
    let mut d = Document::from_text(&texts.iter().map(|t| format!("\t{t}")).collect::<Vec<_>>().join("\n"));
    let last = texts.len().saturating_sub(1);
    let end = Pos::body(last, texts.last().map_or(0, |t| t.chars().count()) + 1);
    d.format_paragraphs(&Pos::body(0, 0), &end, &|p| {
        p.tabs = Some(vec![TabStop { pos: STOP, align: TabAlign::Decimal, leader: Default::default() }])
    })
    .unwrap();
    d.format_range(&Pos::body(0, 0), &end, &|c: &mut CharProps| {
        c.font = Some("JetBrains Mono".to_string());
        c.size = Some(SIZE);
    })
    .unwrap();
    d
}

fn caret_x(l: &DocLayout, p: usize, off: usize) -> f32 {
    l.caret(&Pos::body(p, off)).map_or(f32::NAN, |c| c.x)
}

#[test]
fn the_point_is_the_first_dot_or_the_end_of_the_first_number() {
    // The text, and how many of its characters come before the point on the stop.
    let rows: &[(&str, usize)] = &[
        ("12.3", 2),
        ("4.5678", 1),
        ("42", 2),
        ("12 apples", 2),
        ("abc", 3),
        ("abc 7 xyz", 5),
        ("1,234 kg", 5),
        ("x12y z", 3),
        ("-5 kg", 2),
        ("3,5 m", 3),
        ("$12.50 total", 3),
        ("12.3.4", 2),
        ("(12) ab", 3),
        ("1 2 3 ab", 1),
        ("abc12", 5),
        ("Fig. 12", 3),
        (".5 x", 0),
        ("12, 13", 3),
        ("ab\t12", 2),
        ("12\tab", 2),
        ("12 .5 x", 2),
        ("ab 12a.5", 5),
    ];
    let texts: Vec<&str> = rows.iter().map(|r| r.0).collect();
    let l = layout(&doc(&texts), &mut LayoutCache::new(), &LayoutOptions::default());
    for (p, &(text, before)) in rows.iter().enumerate() {
        let stop = caret_x(&l, p, 0) + STOP;
        let point = caret_x(&l, p, 1 + before);
        assert!((point - stop).abs() < 0.05, "{text:?}: the point is at {point}, the stop at {stop}");
        let first = caret_x(&l, p, 1);
        assert!((first - (stop - before as f32 * ADV)).abs() < 0.05, "{text:?}: the text starts at {first}");
    }
}

/// A line that wraps after the point (here before a character wider than the tab's room, which
/// can't grow into it) keeps its point on the stop when it is closed.
#[test]
fn a_wrapped_line_keeps_its_point_on_the_stop() {
    let text = "12 apples W";
    let mut d = doc(&[text]);
    let n = text.chars().count();
    d.format_range(&Pos::body(0, n), &Pos::body(0, n + 1), &|c: &mut CharProps| c.size = Some(400.0)).unwrap();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let (start, point, last) = (l.caret(&Pos::body(0, 0)), l.caret(&Pos::body(0, 3)), l.caret(&Pos::body(0, n + 1)));
    let (Some(start), Some(point), Some(last)) = (start, point, last) else { panic!("no carets") };
    assert!(last.top > point.top, "the text wraps to another line");
    assert!((point.x - start.x - STOP).abs() < 0.05, "the point is at {} from {}", point.x, start.x);
}
