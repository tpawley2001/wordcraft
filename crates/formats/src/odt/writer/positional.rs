//! What OpenDocument has no element for, said with what it has: a positional tab (`w:ptab`,
//! ECMA-376 Part 1 §17.3.3.23) as a tab with an ordinary tab stop where it lands (ODF 1.3 §17.8),
//! and a display equation's justification (`m:oMathParaPr/m:jc`, §22.1.2.52) as the alignment of
//! the paragraph it stands alone in (#7293, #7233).
use std::sync::Arc;

use wordcraft_doc::math::MathJc;
use wordcraft_doc::para::{InlineObject, OBJ, PTabAlign, PTabBase};
use wordcraft_doc::props::{Align, TAB_POS_EPS, TabAlign, TabStop};
use wordcraft_doc::{Block, Document, Paragraph, PartKind, SectionProps, StyleSheet};

/// Most tab stops a paragraph is given for its positional tabs.
const MAX_STOPS: usize = 64;

/// `doc` as the ODT writer should see it: positional tabs with a tab stop each, display equations
/// alone in their paragraph aligned as justified; `None` when nothing needs it.
pub(in crate::odt) fn prepared(doc: &Document) -> Option<Document> {
    let blocks = doc.body.iter().chain(doc.parts.values().flat_map(|p| p.blocks.iter()));
    let wanted = |p: &Paragraph| p.objects.iter().any(|o| matches!(o, InlineObject::PositionalTab { .. })) || lone_display_jc(p).is_some();
    if !blocks.filter_map(|b| b.as_para()).any(wanted) {
        return None;
    }
    let mut out = doc.clone();
    let sections = doc.sections();
    for (i, b) in out.body.iter_mut().enumerate() {
        let sec = sections.iter().find(|(end, _)| *end >= i).map_or(&doc.last_section, |(_, s)| *s);
        prepare_block(&doc.styles, b, sec.text_width());
    }
    for (id, part) in &mut out.parts {
        if !matches!(part.kind, PartKind::Header | PartKind::Footer) {
            continue;
        }
        let uses = |s: &SectionProps| {
            let sets = [&s.headers, &s.footers];
            sets.iter().any(|h| [h.default, h.first, h.even].contains(&Some(*id)))
        };
        let sec = sections.iter().map(|(_, s)| *s).find(|s| uses(s)).unwrap_or(&doc.last_section);
        for b in &mut part.blocks {
            prepare_block(&doc.styles, b, sec.text_width());
        }
    }
    Some(out)
}

fn prepare_block(styles: &StyleSheet, b: &mut Arc<Block>, width: f32) {
    let Some(p) = b.as_para() else { return };
    let Some(props) = change(styles, p, width) else { return };
    if let Block::Para(p) = Arc::make_mut(b) {
        p.props = props;
    }
}

/// The paragraph formatting `p` (in a text column `width` points wide) is written with, when it
/// differs from its own.
fn change(styles: &StyleSheet, p: &Paragraph, width: f32) -> Option<wordcraft_doc::props::ParaProps> {
    let r = styles.resolve_para(&p.props);
    let mut props = p.props.clone();
    let mut changed = false;
    if let Some(jc) = lone_display_jc(p) {
        let align = match jc {
            MathJc::Left => Align::Left,
            MathJc::Right => Align::Right,
            MathJc::Center | MathJc::CenterGroup => Align::Center,
        };
        // Said even where it is the default (left): a reader takes no alignment as its own.
        if props.align != Some(align) {
            props.align = Some(align);
            changed = true;
        }
    }
    let mut tabs = props.tabs.clone().unwrap_or_default();
    for o in &p.objects {
        let InlineObject::PositionalTab { align, relative_to, leader } = *o else { continue };
        if tabs.len() >= MAX_STOPS {
            break;
        }
        // From the margin, as tab stops are measured: the edges of the text column or of the
        // indents between them.
        let (left, right) = match relative_to {
            PTabBase::Margin => (0.0, width),
            PTabBase::Indent => (r.indent_left, width - r.indent_right),
        };
        let (pos, kind) = match align {
            PTabAlign::Left => (left, TabAlign::Left),
            PTabAlign::Center => ((left + right) / 2.0, TabAlign::Center),
            PTabAlign::Right => (right, TabAlign::Right),
        };
        if !pos.is_finite() {
            continue;
        }
        let pos = pos.clamp(-1584.0, 1584.0);
        let near = |t: &TabStop| (t.pos - pos).abs() <= TAB_POS_EPS;
        if tabs.iter().chain(r.tabs.iter()).any(|t| near(t) && t.align != TabAlign::Clear) {
            continue;
        }
        tabs.push(TabStop { pos, align: kind, leader });
        changed = true;
    }
    if changed && !tabs.is_empty() {
        tabs.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        props.tabs = Some(tabs);
    }
    changed.then_some(props)
}

/// The justification of the display equation `p` holds as its only visible content.
fn lone_display_jc(p: &Paragraph) -> Option<MathJc> {
    if !p.text.chars().all(|c| c == OBJ || c.is_whitespace()) {
        return None;
    }
    let mut jc = None;
    for o in &p.objects {
        match o {
            InlineObject::Equation { display: true, math, .. } if jc.is_none() => jc = Some(math.jc),
            InlineObject::BookmarkStart { .. }
            | InlineObject::BookmarkEnd { .. }
            | InlineObject::CommentStart { .. }
            | InlineObject::CommentEnd { .. }
            | InlineObject::PermStart { .. }
            | InlineObject::PermEnd { .. } => {}
            _ => return None,
        }
    }
    jc
}

/// After reading: a display equation alone in its paragraph takes its justification from the
/// paragraph's alignment (start or left: left, end or right: right, centre: centred).
pub(in crate::odt) fn equations_from_alignment(doc: &mut Document) {
    let parts = doc.parts.values_mut().flat_map(|p| p.blocks.iter_mut());
    for b in doc.body.iter_mut().chain(parts) {
        let Some(p) = b.as_para() else { continue };
        let jc = match p.props.align {
            Some(Align::Left) => MathJc::Left,
            Some(Align::Right) => MathJc::Right,
            Some(Align::Center) => MathJc::Center,
            _ => continue,
        };
        let Some(was) = lone_display_jc(p) else { continue };
        if was == jc || (jc == MathJc::Center && was == MathJc::CenterGroup) {
            continue;
        }
        if let Block::Para(p) = Arc::make_mut(b) {
            for o in &mut p.objects {
                if let InlineObject::Equation { display: true, math, .. } = o {
                    math.jc = jc;
                }
            }
        }
    }
}
