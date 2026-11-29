//! Positional (alignment) tabs (#7294; RTF 1.9.1 "Positional tabs"): an optional leader word
//! (`\ptablnone`, `\ptabldot`, `\ptablminus`, `\ptabluscore`, `\ptablmdot`) followed by one
//! alignment word (`\pmartabql/qc/qr` relative to the margins, `\pindtabql/qc/qr` relative to
//! the indents), which is the tab itself.
//!
//! Both ways the tab travels through the text as a place marker (see
//! [`super::state::MARK_OPEN`]) tagged [`TAG`] whose number packs its alignment, base and leader.

use super::state::{Dest, MARK_CLOSE, MARK_OPEN};
use super::{Arc, Block, Blocks, Document, InlineObject, Paragraph, Reader};
use wordcraft_doc::para::{PTabAlign, PTabBase};
use wordcraft_doc::props::TabLeader;

/// The place marker tag of a positional tab.
pub(super) const TAG: char = 'P';

const LEADERS: [(TabLeader, &str); 5] = [
    (TabLeader::None, "ptablnone"),
    (TabLeader::Dot, "ptabldot"),
    (TabLeader::Hyphen, "ptablminus"),
    (TabLeader::Underscore, "ptabluscore"),
    (TabLeader::MiddleDot, "ptablmdot"),
];

const ALIGNS: [(PTabAlign, PTabBase, &str); 6] = [
    (PTabAlign::Left, PTabBase::Margin, "pmartabql"),
    (PTabAlign::Center, PTabBase::Margin, "pmartabqc"),
    (PTabAlign::Right, PTabBase::Margin, "pmartabqr"),
    (PTabAlign::Left, PTabBase::Indent, "pindtabql"),
    (PTabAlign::Center, PTabBase::Indent, "pindtabqc"),
    (PTabAlign::Right, PTabBase::Indent, "pindtabqr"),
];

/// The marker number of a tab: its index in [`ALIGNS`] and in [`LEADERS`].
fn code(align: PTabAlign, base: PTabBase, leader: TabLeader) -> Option<i64> {
    let a = ALIGNS.iter().position(|(al, b, _)| *al == align && *b == base)?;
    // RTF has no heavy positional-tab leader; Word draws heavy like underscore.
    let leader = if leader == TabLeader::Heavy { TabLeader::Underscore } else { leader };
    let l = LEADERS.iter().position(|(le, _)| *le == leader)?;
    i64::try_from(l * ALIGNS.len() + a).ok()
}

/// The tab a marker number stands for.
pub(super) fn decode(n: i64) -> Option<InlineObject> {
    let n = usize::try_from(n).ok()?;
    let (align, relative_to, _) = ALIGNS.get(n % ALIGNS.len())?;
    let (leader, _) = LEADERS.get(n / ALIGNS.len())?;
    Some(InlineObject::PositionalTab { align: *align, relative_to: *relative_to, leader: *leader })
}

/// The control words of the tab a marker number stands for: the leader word (left out for no
/// leader) and the alignment word.
fn words(n: i64) -> Option<String> {
    let n = usize::try_from(n).ok()?;
    let (_, _, align) = ALIGNS.get(n % ALIGNS.len())?;
    let (leader, word) = LEADERS.get(n / ALIGNS.len())?;
    Some(if *leader == TabLeader::None { format!("\\{align}") } else { format!("\\{word}\\{align}") })
}

impl Reader {
    /// A positional tab's leader or alignment word. The leader waits for the next alignment word
    /// in its group; the alignment word places the tab in the text.
    pub(super) fn ptab_word(&mut self, w: &str) -> bool {
        if let Some((leader, _)) = LEADERS.iter().find(|(_, word)| *word == w) {
            self.ptab_leader = Some((self.depth(), *leader));
            return true;
        }
        let Some((align, base, _)) = ALIGNS.iter().find(|(_, _, word)| *word == w) else { return false };
        let leader = match self.ptab_leader.take() {
            Some((d, l)) if d == self.depth() => l,
            other => {
                self.ptab_leader = other;
                TabLeader::None
            }
        };
        if self.st.dest != Dest::Body || self.skip_chars > 0 {
            // Where a tab character would go elsewhere (or is skipped), so does this one.
            self.ch('\t');
            return true;
        }
        if self.st.field.is_some() && self.field_inline() {
            // A field result kept with its field holds text only.
            self.ch('\t');
            return true;
        }
        self.flush_high_surrogate();
        self.finish_multibyte();
        let Some(n) = code(*align, *base, leader) else { return true };
        let fmt = self.text_fmt();
        self.push_mark(TAG, n, fmt);
        true
    }

    /// A group closed: a leader word read in it no longer waits for a tab.
    pub(super) fn ptab_group_closed(&mut self) {
        if self.ptab_leader.is_some_and(|(d, _)| self.depth() < d) {
            self.ptab_leader = None;
        }
    }
}

/// `doc` with every positional tab (body, table cells and every story) replaced by a place
/// marker in its formatting, for the writer to turn back into control words; none when there are
/// none.
pub(super) fn mark_ptabs(doc: &Document) -> Option<Document> {
    let any = has_ptabs(&doc.body, 0) || doc.parts.values().any(|p| has_ptabs(&p.blocks, 0));
    if !any {
        return None;
    }
    let mut d = doc.clone();
    mark_blocks(&mut d.body, 0);
    for part in d.parts.values_mut() {
        if has_ptabs(&part.blocks, 0) {
            mark_blocks(&mut part.blocks, 0);
        }
    }
    Some(d)
}

const MAX_DEPTH: usize = 8;

fn is_ptab(o: &InlineObject) -> bool {
    matches!(o, InlineObject::PositionalTab { .. })
}

fn has_ptabs(bl: &Blocks, depth: usize) -> bool {
    bl.iter().any(|b| match &**b {
        Block::Para(p) => p.objects.iter().any(is_ptab),
        Block::Table(t) => depth < MAX_DEPTH && t.rows.iter().flat_map(|r| &r.cells).any(|c| has_ptabs(&c.blocks, depth + 1)),
        Block::SubDocument(_) => false,
    })
}

fn mark_blocks(bl: &mut Blocks, depth: usize) {
    for b in bl.iter_mut() {
        let needs = match &**b {
            Block::Para(p) => p.objects.iter().any(is_ptab),
            Block::Table(_) => depth < MAX_DEPTH,
            Block::SubDocument(_) => false,
        };
        if !needs {
            continue;
        }
        match Arc::make_mut(b) {
            Block::Para(p) => mark_para(p),
            Block::Table(t) => {
                for c in t.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                    mark_blocks(&mut c.blocks, depth + 1);
                }
            }
            Block::SubDocument(_) => {}
        }
    }
}

fn mark_para(p: &mut Paragraph) {
    for off in p.object_offsets().into_iter().rev() {
        let Some(InlineObject::PositionalTab { align, relative_to, leader }) = p.object_at(off).cloned() else { continue };
        let Some(n) = code(align, relative_to, leader) else { continue };
        let props = p.props_of_char(off).clone();
        if p.delete(off, off + wordcraft_doc::para::OBJ.len_utf8()).is_err() {
            continue;
        }
        if p.insert_text(off, &format!("{MARK_OPEN}{TAG}{n}{MARK_CLOSE}"), &props).is_err() {
            continue;
        }
    }
}

/// The RTF for a positional tab's marker token (`P` and its number), or `None` when `tok` is
/// some other marker.
pub(super) fn token_words(tok: &str) -> Option<String> {
    let n = tok.strip_prefix(TAG)?.parse::<i64>().ok()?;
    words(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_survives_its_marker_number() {
        for (leader, _) in LEADERS {
            for (align, base, _) in ALIGNS {
                let n = code(align, base, leader).unwrap();
                assert_eq!(decode(n), Some(InlineObject::PositionalTab { align, relative_to: base, leader }));
            }
        }
        assert_eq!(decode(-1), None);
        assert_eq!(decode(i64::MAX), None);
    }

    fn footer_tabs(d: &Document) -> Vec<(InlineObject, bool)> {
        d.parts
            .values()
            .filter(|p| p.kind == wordcraft_doc::PartKind::Footer)
            .flat_map(|p| p.blocks.iter())
            .filter_map(|b| b.as_para())
            .flat_map(|p| p.object_offsets().into_iter().filter_map(move |o| Some((p.object_at(o)?.clone(), p.props_of_char(o).bold == Some(true)))))
            .filter(|(o, _)| is_ptab(o))
            .collect()
    }

    #[test]
    fn a_footer_tab_keeps_its_formatting_and_the_text_after_it() {
        let src = r"{\rtf1\ansi{\footer\pard Left{\b\ptabluscore\pindtabqc}Mid\pmartabqr 7\par}\pard body\par}";
        let d = super::super::import(src.as_bytes()).unwrap();
        let want = vec![
            (InlineObject::PositionalTab { align: PTabAlign::Center, relative_to: PTabBase::Indent, leader: TabLeader::Underscore }, true),
            (InlineObject::PositionalTab { align: PTabAlign::Right, relative_to: PTabBase::Margin, leader: TabLeader::None }, false),
        ];
        assert_eq!(footer_tabs(&d), want);
        let out = super::super::export(&d);
        let again = super::super::import(out.as_bytes()).unwrap();
        assert_eq!(footer_tabs(&again), want, "{out}");
        let text: Vec<String> = again
            .parts
            .values()
            .filter(|p| p.kind == wordcraft_doc::PartKind::Footer)
            .flat_map(|p| p.blocks.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()))
            .collect();
        assert!(text.iter().any(|t| t == "Left\tMid\t7"), "{text:?}");
    }

    #[test]
    fn a_leader_word_does_not_reach_past_its_group() {
        let d = super::super::import(br"{\rtf1\ansi\pard a{\ptabldot}\pmartabqr b\par}").unwrap();
        let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
        assert_eq!(p.objects, [InlineObject::PositionalTab { align: PTabAlign::Right, relative_to: PTabBase::Margin, leader: TabLeader::None }]);
    }
}
