use super::export::{LINE_WIDTH, TABCOLSEP};
use super::limits::MAX_NEST;
use super::math::{balanced, closers};
use super::{Align, Rgb};
use wordcraft_doc::props::VAlign;

/// Font size declarations (points, for the default 10 pt article).
pub(super) fn size_of(name: &str) -> Option<f32> {
    Some(match name {
        "tiny" => 5.0,
        "scriptsize" => 7.0,
        "footnotesize" => 8.0,
        "small" => 9.0,
        "normalsize" => 0.0,
        "large" => 12.0,
        "Large" => 14.4,
        "LARGE" => 17.28,
        "huge" => 20.74,
        "Huge" => 24.88,
        _ => return None,
    })
}

/// A named colour (`xcolor`'s base names).
fn named_color(name: &str) -> Option<Rgb> {
    Some(match name.trim() {
        "black" => Rgb(0, 0, 0),
        "white" => Rgb(255, 255, 255),
        "red" => Rgb(255, 0, 0),
        "green" => Rgb(0, 255, 0),
        "blue" => Rgb(0, 0, 255),
        "cyan" => Rgb(0, 255, 255),
        "magenta" => Rgb(255, 0, 255),
        "yellow" => Rgb(255, 255, 0),
        "gray" => Rgb(128, 128, 128),
        "darkgray" => Rgb(64, 64, 64),
        "lightgray" => Rgb(191, 191, 191),
        "brown" => Rgb(191, 128, 64),
        "lime" => Rgb(191, 255, 0),
        "olive" => Rgb(128, 128, 0),
        "orange" => Rgb(255, 128, 0),
        "pink" => Rgb(255, 191, 191),
        "purple" => Rgb(191, 0, 64),
        "teal" => Rgb(0, 128, 128),
        "violet" => Rgb(128, 0, 128),
        _ => return None,
    })
}

/// `\textcolor[model]{spec}`: HTML, RGB (0–255) and rgb (0–1) models, or a name.
pub(super) fn parse_color(model: Option<&str>, spec: &str) -> Option<Rgb> {
    let spec = spec.trim();
    match model.map(str::trim) {
        Some("HTML") => crate::model::parse_color(&format!("#{spec}")),
        Some("RGB") => {
            let v: Vec<u8> = spec.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).map(|x| x.clamp(0.0, 255.0) as u8).collect();
            match v.as_slice() {
                [r, g, b] => Some(Rgb(*r, *g, *b)),
                _ => None,
            }
        }
        Some("rgb") => {
            let v: Vec<u8> = spec
                .split(',')
                .filter_map(|x| x.trim().parse::<f32>().ok())
                .filter(|x| x.is_finite())
                .map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8)
                .collect();
            match v.as_slice() {
                [r, g, b] => Some(Rgb(*r, *g, *b)),
                _ => None,
            }
        }
        Some("gray") => spec.parse::<f32>().ok().filter(|x| x.is_finite()).map(|x| {
            let g = (x.clamp(0.0, 1.0) * 255.0).round() as u8;
            Rgb(g, g, g)
        }),
        _ => {
            // `red!50` (a tint) and `red!50!blue` (a mix) keep the first colour.
            named_color(spec.split('!').next().unwrap_or(spec))
        }
    }
}

/// A TeX length in points (`3cm`, `0.4\linewidth`), if it is one.
pub(super) fn length_pt(s: &str) -> Option<f32> {
    let s = s.trim().strip_prefix('+').unwrap_or(s.trim());
    let split = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(s.len());
    let (n, unit) = s.split_at(split);
    let n: f32 = if n.is_empty() { 1.0 } else { n.parse().ok()? };
    let unit = unit.trim();
    // Macro names are case-sensitive (`\TEXTWIDTH` is not `\textwidth`); unit keywords are not.
    let unit = if unit.starts_with('\\') { unit.to_owned() } else { unit.to_ascii_lowercase() };
    let k = match unit.as_str() {
        "pt" => 1.0,
        "bp" => 72.27 / 72.0,
        "in" => 72.27,
        "cm" => 28.45,
        "mm" => 2.845,
        "em" => 10.0,
        "ex" => 4.3,
        "pc" => 12.0,
        "\\linewidth" | "\\textwidth" | "\\columnwidth" | "\\hsize" => LINE_WIDTH,
        _ => return None,
    };
    let v = n * k;
    (v.is_finite() && v > 0.0 && v < 10_000.0).then_some(v)
}

/// How a `tabular` column aligns its cells' paragraphs: `c`, `r`, `>{\centering}p{…}`… (`None`:
/// left, the default), and `m{…}`/`b{…}` cells vertically.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ColAlign {
    pub(super) align: Option<Align>,
    pub(super) valign: Option<VAlign>,
}

/// Column widths of a `tabular` column spec, when every column has one (`p{3cm}`).
#[cfg(test)]
pub(super) fn spec_widths(spec: &str) -> (usize, Vec<f32>) {
    let (cols, widths, _) = spec_columns(spec);
    (cols, widths)
}

/// The column count, the widths (when every column has one, as [`spec_widths`]) and each column's
/// alignment (at most [`wordcraft_doc::table::MAX_COLS`]) of a `tabular` column spec.
pub(super) fn spec_columns(spec: &str) -> (usize, Vec<f32>, Vec<ColAlign>) {
    let (cols, widths, aligns) = spec_widths_at(spec, 0);
    (cols.min(wordcraft_doc::table::MAX_COLS), if widths.len() == cols { widths } else { Vec::new() }, aligns)
}

/// The alignment an array-package `>{…}` prefix gives its column's paragraphs.
fn prefix_align(prefix: &str) -> Option<Option<Align>> {
    if prefix.contains("\\centering") {
        Some(Some(Align::Center))
    } else if prefix.contains("\\raggedleft") {
        Some(Some(Align::Right))
    } else if prefix.contains("\\raggedright") {
        Some(None)
    } else {
        None
    }
}

/// [`spec_columns`] at nesting `depth` of `*{n}{…}` repeats. The column count saturates and the
/// widths and alignments stop growing past [`wordcraft_doc::table::MAX_COLS`], so nested repeats
/// can't overflow or exhaust memory; the returned widths are empty unless every column has one.
fn spec_widths_at(spec: &str, depth: usize) -> (usize, Vec<f32>, Vec<ColAlign>) {
    let max_cols = wordcraft_doc::table::MAX_COLS;
    let chars: Vec<char> = spec.chars().collect();
    let braces = closers(&chars, '{', '}');
    let mut cols = 0usize;
    let mut widths = Vec::new();
    let mut aligns: Vec<ColAlign> = Vec::new();
    let mut all = true;
    // The alignment a `>{…}` prefix gives the next column.
    let mut prefix: Option<Option<Align>> = None;
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let mut col = |align: Option<Align>, valign: Option<VAlign>, prefix: &mut Option<Option<Align>>| {
            if aligns.len() < max_cols {
                aligns.push(ColAlign { align: prefix.take().unwrap_or(align), valign });
            }
            *prefix = None;
        };
        match c {
            'l' | 'c' | 'r' | 'X' | 'S' | 'L' | 'C' | 'R' | 'J' => {
                cols = cols.saturating_add(1);
                all = false;
                let align = match c {
                    'c' => Some(Align::Center),
                    'r' => Some(Align::Right),
                    _ => None,
                };
                col(align, None, &mut prefix);
            }
            'p' | 'm' | 'b' => {
                cols = cols.saturating_add(1);
                let valign = match c {
                    'm' => Some(VAlign::Center),
                    'b' => Some(VAlign::Bottom),
                    _ => None,
                };
                col(None, valign, &mut prefix);
                match balanced(&chars, &braces, i + 1) {
                    Some((w, end)) => {
                        match length_pt(&w) {
                            Some(v) if widths.len() < max_cols => widths.push(v + 2.0 * TABCOLSEP),
                            Some(_) => {}
                            None => all = false,
                        }
                        i = end;
                        continue;
                    }
                    None => all = false,
                }
            }
            '*' => {
                // `*{3}{l}`: repeat. Past the nesting limit the repeat is skipped, unmeasured.
                if let Some((n, end)) = balanced(&chars, &braces, i + 1)
                    && let Some((inner, end2)) = balanced(&chars, &braces, end)
                {
                    if depth < MAX_NEST {
                        let n: usize = n.trim().parse().unwrap_or(1).min(64);
                        let (c2, w2, a2) = spec_widths_at(&inner, depth + 1);
                        cols = cols.saturating_add(c2.saturating_mul(n));
                        if w2.len() == c2 {
                            for _ in 0..n {
                                if widths.len() >= max_cols {
                                    break;
                                }
                                widths.extend(w2.iter().take(max_cols - widths.len()));
                            }
                        } else {
                            all = false;
                        }
                        for _ in 0..n {
                            if aligns.len() >= max_cols {
                                break;
                            }
                            aligns.extend(a2.iter().take(max_cols - aligns.len()));
                        }
                    } else {
                        all = false;
                    }
                    prefix = None;
                    i = end2;
                    continue;
                }
            }
            '@' | '!' | '>' | '<' => {
                // `@{…}`, `>{…}`: skip the argument; a `>{…}` prefix may align the next column.
                if let Some((arg, end)) = balanced(&chars, &braces, i + 1) {
                    if c == '>' {
                        prefix = prefix_align(&arg).or(prefix);
                    }
                    i = end;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    (cols, if all && widths.len() == cols { widths } else { Vec::new() }, aligns)
}
