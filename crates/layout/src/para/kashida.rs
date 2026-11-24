//! Arabic kashida justification (`w:jc` `lowKashida`, `mediumKashida`, `highKashida`).
//!
//! Word lays such a paragraph out in two steps:
//! - it breaks each line against a width cut by a share kept for kashida, so fewer words go on
//!   a line as the level rises. The RTF specification names the levels by the share of the line
//!   kashida take (`\qk0`, `\qk10`, `\qk20`); measured in Word (12 pt Arial on a 468 pt line),
//!   a line of 20 words at plain justification holds 19 at low, 18 at medium and 16 at high.
//!   The rule here is the simplest that gives those counts: medium keeps 10 % of the line, high
//!   20 % and low a little (4 %), where Word likely keeps a minimum kashida per word;
//! - it justifies the line by lengthening the joins between letters of its Arabic words, the
//!   spaces keeping their width. Each word takes one kashida: after a seen or sad (the letters
//!   with a long tail), else before the word's last joined letter. A line with no such place
//!   (Latin text) is justified on its spaces, as plain justification does.
//!
//! The kashida are drawing only: the cluster after the join is widened and a stretched tatweel
//! (U+0640) fills the gap. The text, carets and hit testing don't see them.

use wordcraft_doc::props::Kashida;

use super::ParaLayout;
use super::model::{ClKind, Cluster};

/// The share of a line kept free for kashida while it is broken.
pub(super) fn reserve(level: Option<Kashida>) -> f32 {
    match level {
        None => 0.0,
        Some(Kashida::Low) => 0.04,
        Some(Kashida::Medium) => 0.10,
        Some(Kashida::High) => 0.20,
    }
}

/// How an Arabic letter joins (Unicode ArabicShaping joining types, the letters of the Arabic
/// block): `Some(true)` joins on both sides, `Some(false)` only to the letter before it (alef,
/// dal, reh, waw, teh marbuta and their forms), `None` not at all or not Arabic.
fn joining(c: char) -> Option<bool> {
    match u32::from(c) {
        0x0622..=0x0625
        | 0x0627
        | 0x0629
        | 0x062F..=0x0632
        | 0x0648
        | 0x0671..=0x0673
        | 0x0675..=0x0677
        | 0x0688..=0x0699
        | 0x06C0
        | 0x06C3..=0x06CB
        | 0x06CD
        | 0x06CF
        | 0x06D2
        | 0x06D3
        | 0x06D5
        | 0x06EE
        | 0x06EF => Some(false),
        0x0626
        | 0x0628
        | 0x062A..=0x062E
        | 0x0633..=0x063F
        | 0x0641..=0x0647
        | 0x0649
        | 0x064A
        | 0x066E
        | 0x066F
        | 0x0678..=0x0687
        | 0x069A..=0x06BF
        | 0x06C1
        | 0x06C2
        | 0x06CC
        | 0x06CE
        | 0x06D0
        | 0x06D1
        | 0x06FA..=0x06FC
        | 0x06FF => Some(true),
        _ => None,
    }
}

fn is_alef(c: char) -> bool {
    matches!(u32::from(c), 0x0622 | 0x0623 | 0x0625 | 0x0627 | 0x0671..=0x0673 | 0x0675)
}

/// Seen, sheen, sad and dad: the letters a kashida goes after first.
fn long_tail(c: char) -> bool {
    matches!(u32::from(c), 0x0633..=0x0636)
}

/// The clusters after which a kashida may go, one per Arabic word (sorted): between two letters
/// of the same word that join (the first joins on both sides, the next joins to it), never after
/// a letter that doesn't join to the next and never inside lam-alef, which is one ligature.
pub(super) fn kashida_points(text: &str, clusters: &[Cluster]) -> Vec<u32> {
    let letter = |k: usize| -> Option<char> {
        let c = clusters.get(k).filter(|c| c.kind == ClKind::Text)?;
        text.get(c.start..c.end)?.chars().next()
    };
    let mut out = Vec::new();
    // The best place in the current word: (cluster, after a long-tailed letter).
    let mut best: Option<(usize, bool)> = None;
    for k in 0..clusters.len() {
        let (a, b) = (letter(k), letter(k + 1));
        let joins = matches!((a.and_then(joining), b.and_then(joining)), (Some(true), Some(_))) && !(a == Some('\u{644}') && b.is_some_and(is_alef));
        if joins {
            let tail = a.is_some_and(long_tail);
            // The first long-tailed letter wins; else the last join (before the final letter).
            if !best.is_some_and(|(_, t)| t) {
                best = Some((k, tail));
            }
        } else if a.and_then(joining).is_none() || b.and_then(joining).is_none() {
            // The word ends (or a letter that joins nothing breaks it): keep its place.
            if b.and_then(joining).is_none()
                && let Some((p, _)) = best.take()
                && let Ok(p) = u32::try_from(p)
            {
                out.push(p);
            }
        }
    }
    if let Some((p, _)) = best
        && let Ok(p) = u32::try_from(p)
    {
        out.push(p);
    }
    out
}

/// Justify line `c0..c1` by `slack` over its kashida places: each widens the cluster after it by
/// an equal share. Returns the widened clusters; empty (and `xs` unchanged) when the line has no
/// place for one.
pub(super) fn justify(pl: &ParaLayout, xs: &mut [f32], (c0, c1): (usize, usize), slack: f32) -> Vec<usize> {
    let lo = u32::try_from(c0).unwrap_or(u32::MAX);
    let from = pl.kashida_after.partition_point(|k| *k < lo);
    let widened: Vec<usize> = pl
        .kashida_after
        .get(from..)
        .unwrap_or(&[])
        .iter()
        .map(|k| *k as usize + 1)
        .take_while(|b| *b < c1)
        .filter(|b| pl.clusters.get(*b).is_some_and(|c| c.kind == ClKind::Text))
        .collect();
    if widened.is_empty() || !slack.is_finite() {
        return Vec::new();
    }
    let per = slack / widened.len() as f32;
    let mut add = 0.0;
    let mut next = widened.iter().peekable();
    for (q, v) in xs.iter_mut().enumerate() {
        *v += add;
        if next.next_if(|b| **b == q + c0).is_some() {
            add += per;
        }
    }
    widened
}

/// The tatweel glyph of `style` and its advance at that style's size, points (with the
/// character scale), for drawing a kashida; `None` when the face has none.
pub(crate) fn tatweel(pl: &ParaLayout, style: u32) -> Option<(u32, f32)> {
    let st = pl.styles.get(style as usize)?;
    let g = wordcraft_fonts::shape(&st.face, "\u{640}", &[], |c| c).into_iter().next()?;
    let k = st.size / st.face.upem.max(1.0) as f32 * st.rc.scale / 100.0;
    let adv = g.x_advance as f32 * k;
    (g.gid != 0 && adv > 0.0).then_some((g.gid, adv))
}
