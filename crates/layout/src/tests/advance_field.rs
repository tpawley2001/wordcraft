//! ADVANCE fields (ECMA-376 Part 1 §17.16.5.3) move the text after them, as Microsoft 365 Word lays
//! them out (16.0.20625, 2026-11-21; synthetic .docx, Arial 12 pt, 1-inch margins, positions from
//! Word's PDF): `\r`/`\l` shift the following text right/left, `\x` puts it at a distance from the
//! column's left edge, `\u`/`\d` raise/lower it and grow the line on that side, `\y` puts the whole
//! line at a distance from the page top (never above where it would be), and an advance past the
//! right margin wraps the text to the next line.
use crate::display::{Draw, page_display};
use crate::*;
use wordcraft_doc::{Run, para_block};

const FONT: &str = "Source Serif 4";
const TOL: f32 = 0.25;

fn props() -> CharProps {
    CharProps { font: Some(FONT.into()), size: Some(12.0), ..CharProps::default() }
}

fn field(instr: &str) -> InlineObject {
    InlineObject::Field {
        instr: instr.into(),
        result: String::new(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    }
}

/// A document of paragraphs, each its text and the ADVANCE field codes to insert at byte offsets of
/// that text. Returns the display list of page 1 and the section's top margin.
fn draws(paras: &[(&str, &[(usize, &str)])]) -> (Vec<Draw>, f32) {
    crate::test_fonts();
    let mut d = Document::new();
    d.body = paras
        .iter()
        .map(|(text, fields)| {
            let mut p = Paragraph::new();
            p.text.push_str(text);
            p.runs.push(Run { len: text.len(), props: props() });
            let mut fields = fields.to_vec();
            fields.sort_by_key(|f| std::cmp::Reverse(f.0));
            for (at, instr) in fields {
                p.insert_object(at, field(&format!("ADVANCE {instr}")), &props()).unwrap();
            }
            para_block(p)
        })
        .collect();
    let top = d.last_section.margin_top;
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let page = l.pages.first().expect("one page");
    (page_display(&d, page, &Default::default()), top)
}

/// (x, baseline y) of the glyph that shows the first letter of `word`.
fn at(draws: &[Draw], word: &str) -> (f32, f32) {
    draws
        .iter()
        .find_map(|d| match d {
            Draw::Glyphs { glyphs, text, ranges, .. } => {
                let start = text.find(word)?;
                let i = ranges.iter().position(|r| r.start == start)?;
                glyphs.get(i).map(|g| (g.1, g.2))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{word} is drawn"))
}

fn near(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() <= TOL, "{what}: got {got}, want {want}");
}

const PROBE: &str = "Alpha Bravo Charlie";
/// Byte offsets in PROBE: before "Bravo" and before "Charlie".
const B: usize = 6;
const C: usize = 12;

/// The three-paragraph probe ("Top", PROBE with `fields`, "Next").
fn probe(fields: &[(usize, &str)]) -> (Vec<Draw>, f32) {
    draws(&[("Top", &[]), (PROBE, fields), ("Next", &[])])
}

#[test]
fn right_left_and_x_move_the_text_after_the_field() {
    let (plain, _) = probe(&[]);
    let (ax, _) = at(&plain, "Alpha");
    let (bx, _) = at(&plain, "Bravo");
    for (instr, want) in [
        (r"\r 72", bx + 72.0),
        (r"\l 20", bx - 20.0),
        (r"\r 0", bx),
        (r"\x 216", ax + 216.0),
        (r"\x 10", ax + 10.0),
        (r"\x 144 \r 36", ax + 180.0),
        (r"\r -20", bx - 20.0),
    ] {
        let (d, _) = probe(&[(B, instr)]);
        near(at(&d, "Bravo").0, want, instr);
        near(at(&d, "Alpha").0, ax, &format!("{instr}: Alpha stays"));
    }
}

#[test]
fn an_advance_past_the_right_margin_wraps_the_text_to_the_next_line() {
    let (plain, _) = probe(&[]);
    let (ax, ay) = at(&plain, "Alpha");
    let pitch = at(&plain, "Next").1 - ay;
    for instr in [r"\r 500", r"\x 600"] {
        let (d, _) = probe(&[(B, instr)]);
        let (x, y) = at(&d, "Bravo");
        near(x, ax, &format!("{instr}: Bravo starts the next line"));
        assert!(y > ay + 1.0, "{instr}: Bravo moved to a later line ({y} vs {ay})");
        // The paragraph is now two lines: Next is one line further down.
        assert!(at(&d, "Next").1 > ay + pitch + 1.0, "{instr}: Next follows the second line");
    }
}

#[test]
fn up_raises_the_text_and_grows_the_line_at_its_top() {
    let (plain, _) = probe(&[]);
    let (_, ay) = at(&plain, "Alpha");
    let (_, ny) = at(&plain, "Next");
    let (d, _) = probe(&[(B, r"\u 6")]);
    let (_, a) = at(&d, "Alpha");
    near(a, ay + 6.0, "the line's baseline drops by 6");
    near(at(&d, "Bravo").1, a - 6.0, "Bravo 6 above Alpha");
    near(at(&d, "Charlie").1, a - 6.0, "the text after stays raised");
    near(at(&d, "Next").1, ny + 6.0, "Next keeps the normal pitch below the line");
    near(at(&d, "Top").1, at(&plain, "Top").1, "Top stays");
}

#[test]
fn down_lowers_the_text_and_grows_the_line_at_its_bottom() {
    let (plain, _) = probe(&[]);
    let (_, ay) = at(&plain, "Alpha");
    let (_, ny) = at(&plain, "Next");
    let (d, _) = probe(&[(B, r"\d 6")]);
    near(at(&d, "Alpha").1, ay, "Alpha stays");
    near(at(&d, "Bravo").1, ay + 6.0, "Bravo 6 below");
    near(at(&d, "Next").1, ny + 6.0, "Next 6 further down");
}

#[test]
fn up_then_down_returns_to_the_baseline() {
    let (plain, _) = probe(&[]);
    let (_, ay) = at(&plain, "Alpha");
    let (_, ny) = at(&plain, "Next");
    let (d, _) = probe(&[(B, r"\u 6"), (C, r"\d 6")]);
    let (_, a) = at(&d, "Alpha");
    near(a, ay + 6.0, "the line grows 6 at its top");
    near(at(&d, "Bravo").1, a - 6.0, "Bravo raised");
    near(at(&d, "Charlie").1, a, "Charlie back on the baseline");
    near(at(&d, "Next").1, ny + 6.0, "Next follows the taller line");
}

#[test]
fn y_puts_the_whole_line_at_a_distance_from_the_page_top() {
    let (plain, top) = probe(&[]);
    let (_, ty) = at(&plain, "Top");
    let (_, ay) = at(&plain, "Alpha");
    let (_, ny) = at(&plain, "Next");
    // The baseline's offset below a line's top: the first line on the page starts at the margin.
    let ascent = ty - top;
    let (d, _) = probe(&[(B, r"\y 360")]);
    let (_, a) = at(&d, "Alpha");
    near(a, 360.0 + ascent, "Alpha's line has its top at 360");
    near(at(&d, "Bravo").1, a, "Bravo on the same line");
    near(at(&d, "Next").1, a + (ny - ay), "Next follows at the normal pitch");
    // A position above where the line already is changes nothing.
    let (d, _) = probe(&[(B, r"\y 36")]);
    for w in ["Top", "Alpha", "Bravo", "Next"] {
        near(at(&d, w).1, at(&plain, w).1, &format!(r"\y 36: {w}"));
    }
}

/// A 60-word paragraph of distinct words w00..w59, then "Next".
fn long_text() -> String {
    (0..60).map(|i| format!("w{i:02}")).collect::<Vec<_>>().join(" ")
}

/// The words of the plain long paragraph grouped by line (by baseline).
fn lines_of(d: &[Draw]) -> Vec<Vec<usize>> {
    let mut lines: Vec<(f32, Vec<usize>)> = Vec::new();
    for i in 0..60 {
        let y = at(d, &format!("w{i:02}")).1;
        match lines.iter_mut().find(|(ly, _)| (ly - y).abs() < 0.5) {
            Some((_, ws)) => ws.push(i),
            None => lines.push((y, vec![i])),
        }
    }
    lines.into_iter().map(|(_, ws)| ws).collect()
}

fn word_at(i: usize) -> usize {
    i * 4 // "wNN " is 4 bytes
}

#[test]
fn down_in_a_later_line_lowers_the_rest_of_the_paragraph() {
    let text = long_text();
    let (plain, _) = draws(&[(&text, &[]), ("Next", &[])]);
    let lines = lines_of(&plain);
    assert!(lines.len() >= 3, "the probe needs three lines: {lines:?}");
    let l2 = &lines[1];
    let mid = l2[l2.len() / 2];
    let (d, _) = draws(&[(&text, &[(word_at(mid), r"\d 6")]), ("Next", &[])]);
    let w = |i: usize| format!("w{i:02}");
    near(at(&d, &w(l2[0])).1, at(&plain, &w(l2[0])).1, "line 2 before the field stays");
    near(at(&d, &w(mid)).1, at(&plain, &w(mid)).1 + 6.0, "the word after the field is 6 lower");
    near(at(&d, &w(lines[2][0])).1, at(&plain, &w(lines[2][0])).1 + 6.0, "line 3 is 6 lower");
    near(at(&d, &w(lines[0][0])).1, at(&plain, &w(lines[0][0])).1, "line 1 stays");
}

#[test]
fn y_in_a_later_line_moves_that_whole_line() {
    let text = long_text();
    let (plain, top) = draws(&[(&text, &[]), ("Next", &[])]);
    let lines = lines_of(&plain);
    assert!(lines.len() >= 3, "the probe needs three lines: {lines:?}");
    let w = |i: usize| format!("w{i:02}");
    let ascent = at(&plain, &w(0)).1 - top;
    let l2 = &lines[1];
    let mid = l2[l2.len() / 2];
    let (d, _) = draws(&[(&text, &[(word_at(mid), r"\y 500")]), ("Next", &[])]);
    near(at(&d, &w(lines[0][0])).1, at(&plain, &w(lines[0][0])).1, "line 1 stays");
    near(at(&d, &w(l2[0])).1, 500.0 + ascent, "line 2's first word (before the field) moves too");
    near(at(&d, &w(mid)).1, 500.0 + ascent, "the word after the field");
    let pitch = at(&plain, &w(lines[2][0])).1 - at(&plain, &w(l2[0])).1;
    near(at(&d, &w(lines[2][0])).1, 500.0 + ascent + pitch, "line 3 follows at the normal pitch");
}

/// Huge or odd values are clamped to Word's 1584 pt page limit: a \y past the page bottom lets
/// the line go on to the next page and no further, and nothing loops or makes a giant line.
#[test]
fn hostile_values_are_clamped_and_lay_out() {
    for instr in [r"\y 1e30", r"\d 1e30", r"\u 1e30 \r -1e30", r"\x NaN \y inf", r"\r", r"\y 700 \y 700"] {
        let (d, _) = probe(&[(B, instr), (C, instr)]);
        let (_, y) = at(&d, "Top");
        assert!(y.is_finite(), "{instr}: Top at {y}");
        // Every glyph drawn on the page stays within Word's largest page.
        for g in d.iter().filter_map(|d| if let Draw::Glyphs { glyphs, .. } = d { Some(glyphs) } else { None }).flatten() {
            assert!(g.1.abs() < 4000.0 && g.2.abs() < 4000.0, "{instr}: glyph at {:?}", (g.1, g.2));
        }
    }
    assert_eq!(
        crate::fields::advance_moves(r"ADVANCE \r 1e9 \u7.5 \x"),
        Some(vec![crate::fields::AdvanceMove::Right(1584.0), crate::fields::AdvanceMove::Down(-7.5)])
    );
    assert_eq!(crate::fields::advance_moves("PAGE"), None);
}
