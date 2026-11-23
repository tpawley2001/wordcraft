use super::{Arc, CharProps, Deserialize, Paragraph, Rgb, Serialize, StyleKind, StyleSheet, Table, TextColor};

/// A block in a story. (Blocks are always behind an `Arc`, so the size difference is fine.)
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Block {
    Para(Paragraph),
    Table(Table),
    /// A master document's link to a subdocument (`w:subDoc`), shown collapsed as its target.
    SubDocument(SubDocument),
}

/// A master document's anchor for a subdocument (ECMA-376 Part 1 §17.17.1.1): the subdocument
/// itself lives in another file and is never opened; only its link is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubDocument {
    /// The relationship target, exactly as read (a relative path or a `file:` URL).
    pub target: String,
    /// The relationship's target is external to the package (`TargetMode="External"`).
    #[serde(default)]
    pub external: bool,
}

impl SubDocument {
    /// Longest target text shown (a hostile file may give a huge one); the whole target is kept.
    pub const MAX_SHOWN: usize = 1024;

    /// The line a collapsed subdocument shows: its target, drawn as a hyperlink (the
    /// document's Hyperlink character style, or blue underlined text without one). Laid out
    /// only, never edited: the anchor has no text of its own.
    pub fn shown(&self, styles: &StyleSheet) -> Paragraph {
        let text: String = self.target.chars().filter(|c| !c.is_control()).take(Self::MAX_SHOWN).collect();
        let props = match styles.find("Hyperlink").filter(|s| s.kind == StyleKind::Character) {
            Some(st) => CharProps { style: Some(st.id.clone()), ..Default::default() },
            None => CharProps {
                color: Some(TextColor::Rgb(Rgb(0x05, 0x63, 0xC1))),
                underline: Some(crate::props::Underline::Single),
                ..Default::default()
            },
        };
        Paragraph::with_text(&text, props)
    }
}

impl Block {
    pub fn as_para(&self) -> Option<&Paragraph> {
        match self {
            Block::Para(p) => Some(p),
            Block::Table(_) | Block::SubDocument(_) => None,
        }
    }
    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Block::Table(t) => Some(t),
            Block::Para(_) | Block::SubDocument(_) => None,
        }
    }
}

pub type Blocks = Vec<Arc<Block>>;

/// Text boxes inside text boxes count (and show) this many levels deep.
pub const MAX_TEXT_BOX_DEPTH: usize = 4;

/// Bounds the work of expanding text boxes inside text boxes (layout, walks, saving), whatever a
/// document says: a box isn't expanded inside itself, nesting stops at [`MAX_TEXT_BOX_DEPTH`], and
/// an outermost box expands at most [`BoxBudget::MAX_NESTED`] boxes inside it. (A box whose
/// shapes all show that same box, or chains of boxes each showing the next many times, would
/// otherwise grow exponentially.) Outermost boxes aren't capped: their number is the document's
/// (or its pages', for headers), so the work stays linear and no box is left blank for budget.
#[derive(Debug, Default)]
pub struct BoxBudget {
    open: Vec<u32>,
    nested: usize,
    total: usize,
}

impl BoxBudget {
    /// Boxes expanded inside one outermost box.
    pub const MAX_NESTED: usize = 64;

    /// Start expanding text box story `id`; false if it mustn't be (pair a true with `leave`).
    pub fn enter(&mut self, id: u32) -> bool {
        if self.open.contains(&id) || self.open.len() >= MAX_TEXT_BOX_DEPTH {
            return false;
        }
        if self.open.is_empty() {
            self.nested = 0;
        } else if self.nested >= Self::MAX_NESTED {
            return false;
        } else {
            self.nested += 1;
        }
        self.total += 1;
        self.open.push(id);
        true
    }

    /// Done expanding the box last entered.
    pub fn leave(&mut self) {
        self.open.pop();
    }

    /// Whether a text box is being expanded now.
    pub fn inside(&self) -> bool {
        !self.open.is_empty()
    }

    /// Boxes expanded so far.
    pub fn total(&self) -> usize {
        self.total
    }

    /// Forget the boxes expanded since the count was `total`: their layout was thrown away and
    /// done again.
    pub fn rewind(&mut self, total: usize) {
        self.total = self.total.min(total);
    }
}
