//! CSS `border*` and `padding*` declarations as Word's paragraph and character borders (#7135):
//! the padding of a side is its border's distance from the text.

use super::builder::decls;
use super::css::em_len as len;
use super::parse_color;
use wordcraft_doc::Rgb;
use wordcraft_doc::props::{Border, BorderStyle, Borders};

/// The line widths Word offers, points (`w:sz` eighths: 2, 4, 6, 8, 12, 18, 24, 36, 48).
const WORD_WIDTHS: [f32; 9] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.25, 3.0, 4.5, 6.0];
/// The largest distance Word keeps between a border and its text, points.
const MAX_SPACE: f32 = 31.0;
/// CSS's initial `border-width`, `medium` (3px), in points.
const MEDIUM: f32 = 2.25;

/// One side as the declarations so far leave it.
#[derive(Clone, Copy)]
struct Side {
    /// `None`: the initial `none`.
    style: Option<BorderStyle>,
    width: f32,
    /// `None`: `currentcolor`, written as automatic.
    color: Option<Rgb>,
    padding: f32,
}

impl Default for Side {
    fn default() -> Self {
        Side { style: None, width: MEDIUM, color: None, padding: 0.0 }
    }
}

/// The nearest of Word's widths to a positive width (a tie goes to the wider one).
fn snap_width(w: f32) -> f32 {
    let mut best = WORD_WIDTHS[0];
    for &cand in &WORD_WIDTHS {
        if (cand - w).abs() <= (best - w).abs() {
            best = cand;
        }
    }
    best
}

/// A border style keyword; `Some(None)` for `none` / `hidden`.
fn style_of(tok: &str) -> Option<Option<BorderStyle>> {
    Some(match tok {
        "none" | "hidden" => None,
        "solid" | "groove" | "ridge" | "inset" | "outset" => Some(BorderStyle::Single),
        "double" => Some(BorderStyle::Double),
        "dotted" => Some(BorderStyle::Dotted),
        "dashed" => Some(BorderStyle::Dashed),
        _ => return None,
    })
}

/// A border width (keyword or length), points; negative widths are no line.
fn width_of(tok: &str, em: f32) -> Option<f32> {
    match tok {
        "thin" => Some(0.75),
        "medium" => Some(MEDIUM),
        "thick" => Some(3.75),
        _ => len(tok, em).map(|w| w.max(0.0)),
    }
}

/// 1 to 4 values in CSS order (top, right, bottom, left) as top, left, bottom, right.
fn four<T: Copy>(vals: &[T]) -> Option<[T; 4]> {
    match *vals {
        [a] => Some([a, a, a, a]),
        [a, b] => Some([a, b, a, b]),
        [a, b, c] => Some([a, b, c, b]),
        [a, b, c, d] => Some([a, d, c, b]),
        _ => None,
    }
}

/// The sides a property names, as indexes into top, left, bottom, right.
fn side_index(name: &str) -> Option<usize> {
    match name {
        "top" => Some(0),
        "left" => Some(1),
        "bottom" => Some(2),
        "right" => Some(3),
        _ => None,
    }
}

/// The border box a CSS `border*` / `padding*` declaration list gives, as top, left, bottom and
/// right borders (each `None` without a visible line). `em`: the element's font size, points.
fn sides(css: &str, em: f32) -> [Option<Border>; 4] {
    let mut s = [Side::default(); 4];
    for (k, v) in decls(css) {
        let v = v.to_ascii_lowercase();
        let toks: Vec<&str> = v.split_whitespace().collect();
        if k == "padding" {
            let vals: Option<Vec<f32>> = toks.iter().map(|t| len(t, em)).collect();
            if let Some(p) = vals.as_deref().and_then(four) {
                for (side, p) in s.iter_mut().zip(p) {
                    side.padding = p;
                }
            }
            continue;
        }
        if let Some(i) = k.strip_prefix("padding-").and_then(side_index) {
            if let (Some(side), [t]) = (s.get_mut(i), toks.as_slice())
                && let Some(p) = len(t, em)
            {
                side.padding = p;
            }
            continue;
        }
        let Some(rest) = k.strip_prefix("border") else { continue };
        // `border`, `border-<side>`: style, width and colour in any order; what's left out is reset.
        let shorthand = |toks: &[&str]| {
            let mut side = Side::default();
            for t in toks {
                if let Some(st) = style_of(t) {
                    side.style = st;
                } else if let Some(w) = width_of(t, em) {
                    side.width = w;
                } else if let Some(c) = parse_color(t) {
                    side.color = Some(c);
                } else if *t != "currentcolor" {
                    return None;
                }
            }
            Some(side)
        };
        match rest {
            "" => {
                if let Some(b) = shorthand(&toks) {
                    for side in &mut s {
                        *side = Side { padding: side.padding, ..b };
                    }
                }
            }
            "-width" => {
                let vals: Option<Vec<f32>> = toks.iter().map(|t| width_of(t, em)).collect();
                if let Some(w) = vals.as_deref().and_then(four) {
                    for (side, w) in s.iter_mut().zip(w) {
                        side.width = w;
                    }
                }
            }
            "-style" => {
                let vals: Option<Vec<Option<BorderStyle>>> = toks.iter().map(|t| style_of(t)).collect();
                if let Some(st) = vals.as_deref().and_then(four) {
                    for (side, st) in s.iter_mut().zip(st) {
                        side.style = st;
                    }
                }
            }
            "-color" => {
                let vals: Option<Vec<Option<Rgb>>> =
                    toks.iter().map(|t| if *t == "currentcolor" { Some(None) } else { parse_color(t).map(Some) }).collect();
                if let Some(c) = vals.as_deref().and_then(four) {
                    for (side, c) in s.iter_mut().zip(c) {
                        side.color = c;
                    }
                }
            }
            _ => {
                let Some(rest) = rest.strip_prefix('-') else { continue };
                let (name, prop) = rest.split_once('-').unwrap_or((rest, ""));
                let Some(side) = side_index(name).and_then(|i| s.get_mut(i)) else { continue };
                match (prop, toks.as_slice()) {
                    ("", _) => {
                        if let Some(b) = shorthand(&toks) {
                            *side = Side { padding: side.padding, ..b };
                        }
                    }
                    ("width", [t]) => side.width = width_of(t, em).unwrap_or(side.width),
                    ("style", [t]) => side.style = style_of(t).unwrap_or(side.style),
                    ("color", [t]) if *t == "currentcolor" => side.color = None,
                    ("color", [t]) => side.color = parse_color(t).or(side.color),
                    _ => {}
                }
            }
        }
    }
    s.map(|side| {
        let style = side.style?;
        if side.width <= 0.0 {
            return None;
        }
        // CSS's double width is the whole double line; Word's is each of its lines.
        let width = snap_width(if style == BorderStyle::Double { side.width / 3.0 } else { side.width });
        let space = if side.padding.is_finite() { side.padding.clamp(0.0, MAX_SPACE) } else { 0.0 };
        Some(Border { style, width, color: side.color, space })
    })
}

/// A paragraph's borders from its CSS; `None` when no side has a visible line.
pub(super) fn para_borders(css: &str, em: f32) -> Option<Borders> {
    let [top, left, bottom, right] = sides(css, em);
    (top.is_some() || left.is_some() || bottom.is_some() || right.is_some()).then_some(Borders {
        top,
        left,
        bottom,
        right,
        between: None,
        inside_v: None,
    })
}

/// A run's border from its CSS: Word's character border is one box, so the first side with a
/// line (top, left, bottom, right) gives it.
pub(super) fn char_border(css: &str, em: f32) -> Option<Border> {
    sides(css, em).into_iter().flatten().next()
}

#[cfg(test)]
mod tests {
    use wordcraft_doc::props::{BorderStyle, CharProps, Rgb};
    use wordcraft_doc::{Document, Paragraph};

    /// The formatting of the first character of `word` (not the run before it).
    fn of<'a>(d: &'a Document, word: &str) -> &'a CharProps {
        let found = d.body.iter().filter_map(|b| b.as_para()).find_map(|p: &Paragraph| p.plain_text().find(word).map(|at| (p, at)));
        let Some((p, at)) = found else { panic!("no {word:?}") };
        p.props_of_char(at)
    }

    #[test]
    fn text_properties_reach_the_words_they_style() {
        let d = crate::html::import(
            r#"<p>A <span style="letter-spacing:2pt">spaced</span> <span style="font-variant:small-caps">smallcaps</span> <span style="vertical-align:3pt">raised</span> <span style="vertical-align:super">sup</span> <span style="font-size:24pt"><span style="letter-spacing:0.5em">wide</span></span></p><p>X <span style="vertical-align:-2pt">lowered</span> <span style="letter-spacing:normal">plain</span> <span style="letter-spacing:1e30pt;vertical-align:NaNpt">huge</span></p>"#,
        );
        assert_eq!(of(&d, "spaced").spacing, Some(2.0));
        assert_eq!(of(&d, "smallcaps").small_caps, Some(true));
        assert_eq!(of(&d, "raised").position, Some(3.0));
        assert_eq!(of(&d, "lowered").position, Some(-2.0));
        let sup = of(&d, "sup");
        assert!(sup.vert_align.is_some() && sup.position.is_none());
        // em is of the text's own size.
        assert!(of(&d, "wide").spacing.is_some_and(|s| s > of(&d, "spaced").spacing.unwrap_or(0.0) * 5.0));
        let plain = of(&d, "plain");
        assert!(plain.spacing.is_none() && plain.small_caps.is_none() && plain.position.is_none());
        let huge = of(&d, "huge");
        assert!(huge.spacing.is_some_and(|s| s.is_finite() && s <= 1584.0) && huge.position.is_none());
        // The words around stay plain.
        assert!(of(&d, "A").spacing.is_none() && of(&d, "X").position.is_none());
    }

    #[test]
    fn a_span_border_takes_its_padding_and_stays_on_the_span() {
        let d = crate::html::import(
            r#"<p>Run <span style="border:2pt dotted #ff0000;padding:3pt">dotted</span> end <span style="border-bottom:1pt solid blue">under</span></p>"#,
        );
        let b = of(&d, "dotted").border.expect("border");
        assert_eq!((b.style, b.color), (BorderStyle::Dotted, Some(Rgb(255, 0, 0))));
        assert!(b.width > 2.0 && b.width <= 6.0 && b.space > 0.0);
        assert!(of(&d, "under").border.is_some());
        assert!(of(&d, "Run").border.is_none() && of(&d, "end").border.is_none());
    }

    #[test]
    fn longhands_and_four_value_lists_set_their_sides() {
        let d = crate::html::import(
            r#"<p style="border-style:solid none;border-width:1pt;border-color:red">sides</p><p style="border:1pt solid;border-left-style:none;padding:1pt 2pt 3pt 4pt">three</p><p style="border:0 solid;border-right:2pt dashed">right</p>"#,
        );
        let ps: Vec<_> = d.body.iter().filter_map(|b| b.as_para()).collect();
        let b = ps[0].props.borders.expect("borders");
        assert!(b.top.is_some() && b.bottom.is_some() && b.left.is_none() && b.right.is_none(), "{b:?}");
        let b = ps[1].props.borders.expect("borders");
        assert!(b.left.is_none(), "{b:?}");
        let (top, right, bottom) = (b.top.expect("top"), b.right.expect("right"), b.bottom.expect("bottom"));
        assert!(top.space < right.space && right.space < bottom.space, "{b:?}");
        let b = ps[2].props.borders.expect("borders");
        assert!(b.top.is_none() && b.right.is_some_and(|r| r.style == BorderStyle::Dashed), "{b:?}");
    }
}
