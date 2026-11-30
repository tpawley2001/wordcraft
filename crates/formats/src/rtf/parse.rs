use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::reader::Reader;
use super::state::{CommentData, Dest, DocOpts, HeaderFooter, HfPages, MARK_CLOSE, MARK_OPEN, NoteData, PageGeom};
use super::{Arc, Block, Blocks, Cell, Document, FBlock, Flow, HashMap, InlineObject, Para, Paragraph, model};

/// Parse RTF bytes into the flow model.
pub fn parse(bytes: &[u8]) -> Result<Flow, String> {
    let mut flow = parse_with_page(bytes)?.0;
    super::frames::settle_flow(&mut flow.blocks, 0);
    Ok(flow)
}

/// The flow, the page, and the default font (`\deff`, font 0 when the file names none), which
/// is the font of all text that doesn't select one.
fn parse_with_page(bytes: &[u8]) -> Result<(Flow, PageGeom, Option<String>), String> {
    parse_full(bytes, false).map(|r| (r.flow, r.page, r.default_font))
}

/// Everything an import takes from an RTF file.
struct Parsed {
    flow: Flow,
    /// The information group beyond the flow's metadata, and the user properties.
    info: Info,
    page: PageGeom,
    /// The document formatting words that go into the document's settings.
    doc_opts: DocOpts,
    /// The last section's properties (the others are on the paragraphs that end them).
    last_section: wordcraft_doc::SectionProps,
    default_font: Option<String>,
    /// The document's default languages: Latin, East Asian and complex-script text.
    def_langs: [Option<&'static str>; 3],
    /// Each section's headers and footers, in order, the last section's last.
    headers_footers: Vec<Vec<(HeaderFooter, Vec<FBlock>)>>,
    /// Another program's heading, title and quote styles: the document style each stands for,
    /// with the formatting its stylesheet entry gives it.
    foreign_styles: Vec<(String, wordcraft_doc::props::ParaProps, wordcraft_doc::props::CharProps)>,
    /// The document's own paragraph and character styles the stylesheet defines.
    own_styles: Vec<wordcraft_doc::styles::Style>,
    /// Font alignment and Automatically adjust right indent of the fixed styles' entries.
    fixed_style_flags: Vec<(String, Option<wordcraft_doc::props::TextAlignment>, bool)>,
    /// The character formatting the stylesheet's Normal entry gives the Normal style.
    normal_chr: Option<wordcraft_doc::props::CharProps>,
    notes: Vec<NoteData>,
    comments: Vec<CommentData>,
    /// The note separator stories (`\ftnsep`…), in the order of [`super::state::SEP_WORDS`].
    note_seps: [Option<Vec<FBlock>>; 6],
    /// The document's footnote and endnote options; `num_fmt` is the number format.
    doc_notes: (wordcraft_doc::section::NoteProps, wordcraft_doc::section::NoteProps),
    /// The document's `\fetN`, when it names one.
    fet: Option<i32>,
    /// The document settings the header names.
    doc_set: super::reader::DocSettingWords,
    /// The latent-style table (`{\*\latentstyles …}`) as `w:latentStyles` XML.
    latent_styles: Option<String>,
    /// Who made each section's tracked formatting change, by the change's provisional revision.
    sec_marks: Vec<model::RevMark>,
}

/// What the information group gives the document's properties beyond [`model::Meta`], with the user
/// properties (`{\*\userprops …}`).
#[derive(Debug, Default)]
struct Info {
    more: super::state::InfoMore,
    /// `\revtim` and `\printim` as `YYYY-MM-DDTHH:MM:00Z` (empty when absent).
    modified: String,
    printed: String,
}

impl Info {
    fn apply(self, doc: &mut Document) {
        let c = &mut doc.core;
        c.last_modified_by = self.more.last_modified_by;
        c.category = self.more.category;
        c.revision = self.more.revision;
        c.modified = self.modified;
        c.last_printed = self.printed;
        doc.custom_props = self.more.props;
        doc.settings.doc_vars = self.more.doc_vars;
        let mut kept = String::new();
        let minutes = self.more.edit_minutes.map(|m| m.to_string()).unwrap_or_default();
        for (name, value) in
            [("Manager", self.more.manager), ("Company", self.more.company), ("TotalTime", minutes), ("HyperlinkBase", self.more.hyperlink_base)]
        {
            if let Some(v) = app_kept_value(value) {
                kept.push_str(name);
                kept.push('\t');
                kept.push_str(&v);
                kept.push('\n');
            }
        }
        if !kept.is_empty() {
            doc.passthrough.insert(wordcraft_doc::APP_KEPT.into(), Arc::new(kept.into_bytes()));
        }
    }
}

/// The longest value the kept extended properties hold (as the DOCX reader keeps them).
const MAX_APP_KEPT_VALUE: usize = 2048;

/// An information-group value as the line-based `wordcraft:app.kept` store holds it: trimmed, tabs
/// and line ends turned into spaces (they would break the line), at most 2048 bytes; `None` when
/// empty.
fn app_kept_value(value: String) -> Option<String> {
    let mut v: String = value.trim().chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect();
    super::state::truncate_chars(&mut v, MAX_APP_KEPT_VALUE);
    (!v.is_empty()).then_some(v)
}

/// An information-group date read from `\yr \mo \dy \hr \min`, as `YYYY-MM-DDTHH:MM:00Z`; empty
/// when it wasn't given or has no year.
fn info_date(d: Option<(u32, u32, u32, u32, u32)>) -> String {
    match d {
        Some((y, mo, d, h, mi)) if y > 0 => {
            format!("{y:04}-{:02}-{:02}T{:02}:{:02}:00Z", mo.clamp(1, 12), d.clamp(1, 31), h.min(23), mi.min(59))
        }
        _ => String::new(),
    }
}

/// Where the document `{\rtf…}` starting at `start` ends: at the `}` that first brings the depth
/// back to 0 (left for `finalize`, which ends a last paragraph without `\par` before the outer
/// group's state is restored), or the end of the bytes if the outer group never closes (RTF
/// spec, "RTF Syntax": the file is one group). Anything after that brace is not part of the document: text,
/// control words, raw bytes and groups, another `{\rtf` group included. A stray `}` inside the
/// document closes the outer group there, so what follows it is ignored too. `\binN` data is
/// skipped by the count the parser reads, so braces in it don't count.
fn document_end(bytes: &[u8], start: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while let Some(&c) = bytes.get(i) {
        match c {
            b'{' => {
                depth = depth.saturating_add(1);
                i += 1;
            }
            b'}' => {
                if depth <= 1 {
                    return i;
                }
                depth -= 1;
                i += 1;
            }
            b'\\' => i = past_control(bytes, i),
            _ => i += 1,
        }
    }
    bytes.len()
}

/// Where the control symbol or word starting with the `\` at `i` ends, lexed as `parse_full`
/// lexes it: up to 32 letters, an optional `-`, the entire digit run (clamped to `i32`) and one
/// optional space. After `\bin` that is past its data too. An escaped brace or backslash is text.
fn past_control(bytes: &[u8], i: usize) -> usize {
    if !bytes.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
        return i.saturating_add(2);
    }
    let mut j = i + 1;
    while bytes.get(j).is_some_and(u8::is_ascii_alphabetic) && j - i <= 32 {
        j += 1;
    }
    let is_bin = bytes.get(i + 1..j) == Some(b"bin".as_slice());
    let mut k = j;
    let neg = bytes.get(k) == Some(&b'-');
    if neg {
        k += 1;
    }
    let d0 = k;
    let mut v = 0i64;
    while let Some(d) = bytes.get(k).filter(|d| d.is_ascii_digit()) {
        // Keep consuming after saturation so digits cannot become text or shift binary data.
        v = v.saturating_mul(10).saturating_add(i64::from(d - b'0'));
        k += 1;
    }
    if k == d0 && neg {
        k -= 1;
    }
    if bytes.get(k) == Some(&b' ') {
        k += 1;
    }
    if !is_bin {
        return k;
    }
    let v = if neg { -v } else { v };
    let n = usize::try_from(v.clamp(0, i64::from(i32::MAX))).unwrap_or(0);
    k.saturating_add(n)
}

/// Close a group, and leave the information group or a `\upr` pair's Unicode group it ends.
fn close_group(r: &mut Reader) {
    r.close();
    if r.info_depth.is_some_and(|d| r.depth() < d) {
        r.info_depth = None;
    }
    if r.ud_depth.is_some_and(|d| r.depth() < d) {
        r.ud_depth = None;
    }
}

/// `{\upr{ANSI}{\*\ud{Unicode}}}`: the same content twice (RTF 1.9.1, "Unicode RTF"). Only the
/// `\ud` group is read, as ordinary content; the ANSI group is passed over unread. With the
/// `\upr` word ending at `at`, this opens the `\*\ud` group (its own `}` closes it) and returns
/// where its content starts; `None` (the ANSI group is read) without a complete `\ud` group.
fn open_unicode_alternative(r: &mut Reader, bytes: &[u8], at: usize, checked_to: &mut usize) -> Option<usize> {
    if !upr_selectable(r) {
        return None;
    }
    let content = unicode_alternative(bytes, at, checked_to)?;
    r.open();
    if r.st.dest == Dest::Skip && r.ud_depth.is_none() {
        r.ud_depth = Some(r.depth());
    }
    Some(content)
}

/// Whether a `\upr` group read here picks its Unicode copy: wherever its content is read, and
/// directly in the information group, whose fields (`\title`, `\author`...) Word wraps in it.
/// In an ignored destination, a picture or an object the pair is passed over as before.
fn upr_selectable(r: &Reader) -> bool {
    match r.st.dest {
        Dest::Pict | Dest::Object => false,
        Dest::Skip => r.info_depth.is_some_and(|d| d.saturating_add(1) == r.depth()),
        _ => true,
    }
}

/// After the `\upr` word ending at `at`: where the content of its `{\*\ud …}` group starts,
/// past the ANSI group. `None` (read the ANSI group) when either group is missing or the file
/// ends inside one. `checked_to` is the end of the last `\ud` group found complete; a pair
/// inside it needs no second scan of its `\ud` group, so nested pairs are scanned once.
fn unicode_alternative(bytes: &[u8], at: usize, checked_to: &mut usize) -> Option<usize> {
    let skip_space = |mut at: usize| {
        while bytes.get(at).is_some_and(|b| b.is_ascii_whitespace() || *b == 0) {
            at += 1;
        }
        at
    };
    let ansi = skip_space(at);
    if bytes.get(ansi) != Some(&b'{') {
        return None;
    }
    let ud = skip_space(group_end(bytes, ansi)?);
    let mut k = ud.saturating_add(1);
    if bytes.get(ud) != Some(&b'{') {
        return None;
    }
    k = skip_space(k);
    if bytes.get(k..k.saturating_add(2)) != Some(b"\\*".as_slice()) {
        return None;
    }
    k = skip_space(k + 2);
    if bytes.get(k..k.saturating_add(3)) != Some(b"\\ud".as_slice()) || bytes.get(k + 3).is_some_and(u8::is_ascii_alphanumeric) {
        return None;
    }
    k += 3;
    if bytes.get(k) == Some(&b' ') {
        k += 1;
    }
    if ud >= *checked_to {
        *checked_to = group_end(bytes, ud)?;
    }
    Some(k)
}

/// The end (past its `}`) of the group whose `{` is at `at`, lexed as `parse_full` lexes it;
/// `None` when the file ends first.
fn group_end(bytes: &[u8], mut at: usize) -> Option<usize> {
    let mut depth = 0usize;
    while let Some(&c) = bytes.get(at) {
        match c {
            b'{' => {
                depth = depth.saturating_add(1);
                at += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                at += 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            b'\\' => at = past_control(bytes, at),
            _ => at += 1,
        }
    }
    None
}

/// `marks`: also read footnotes, endnotes and comments (as place markers in the flow's text, for
/// [`import`] to turn into objects); without it they are skipped.
fn parse_full(bytes: &[u8], marks: bool) -> Result<Parsed, String> {
    let start = bytes.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(0);
    if !bytes.get(start..).is_some_and(|b| b.starts_with(b"{\\rtf")) {
        return Err("not an RTF document (it doesn't start with {\\rtf)".into());
    }
    // Whatever follows the document's closing brace isn't part of it, as in Word. The brace
    // itself is closed by `finalize`.
    let bytes = bytes.get(..document_end(bytes, start)).unwrap_or(bytes);
    let mut r = Reader::default();
    r.marks_on = marks;
    let mut i = start;
    let mut first_in_group = false;
    let mut starred = false;
    // The end of the last `\ud` group found complete: groups inside it are complete too.
    let mut ud_checked_to = 0;
    while let Some(&c) = bytes.get(i) {
        match c {
            b'{' => {
                r.open();
                first_in_group = true;
                starred = false;
                i += 1;
                continue;
            }
            b'}' => {
                close_group(&mut r);
                first_in_group = false;
                starred = false;
                i += 1;
                continue;
            }
            b'\\' => {
                let Some(&n) = bytes.get(i + 1) else { break };
                if n.is_ascii_alphabetic() {
                    let mut j = i + 1;
                    while bytes.get(j).is_some_and(u8::is_ascii_alphabetic) && j - i <= 32 {
                        j += 1;
                    }
                    let word = std::str::from_utf8(bytes.get(i + 1..j).unwrap_or(b"")).unwrap_or("");
                    let mut k = j;
                    let neg = bytes.get(k) == Some(&b'-');
                    if neg {
                        k += 1;
                    }
                    let d0 = k;
                    // Consume the entire parameter so excess digits cannot leak into text.
                    // Saturating arithmetic below keeps zero-padded counts and bounds huge values.
                    while bytes.get(k).is_some_and(u8::is_ascii_digit) {
                        k += 1;
                    }
                    let param = if k > d0 {
                        let digits = bytes.get(d0..k).unwrap_or_default();
                        let v = digits.iter().fold(0i64, |v, d| v.saturating_mul(10).saturating_add(i64::from(d - b'0')));
                        let v = if neg { -v } else { v };
                        // A date (DTTM) is a 32-bit pattern some writers put unsigned.
                        let v = if matches!(word, "revdttm" | "revdttmdel" | "crdate" | "prdate" | "srdate" | "trdate")
                            && v > i64::from(i32::MAX)
                            && v <= i64::from(u32::MAX)
                        {
                            v - (1i64 << 32)
                        } else {
                            v
                        };
                        Some(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
                    } else {
                        if neg {
                            k -= 1;
                        }
                        None
                    };
                    if bytes.get(k) == Some(&b' ') {
                        k += 1;
                    }
                    i = k;
                    if word == "bin" {
                        // The control word and its entire payload are one Unicode fallback
                        // character (RTF 1.9.1, Unicode RTF), not the text that follows them.
                        r.skip_chars = r.skip_chars.saturating_sub(1);
                        let n = param.unwrap_or(0).max(0) as usize;
                        let end = i.saturating_add(n).min(bytes.len());
                        if let Some(data) = bytes.get(i..end) {
                            r.bin_data(data);
                        }
                        i = end;
                        continue;
                    }
                    if r.skip_chars > 0
                        && matches!(
                            r.st.dest,
                            Dest::Body
                                | Dest::Info(_)
                                | Dest::FldInst
                                | Dest::FfText(_)
                                | Dest::Bookmark(_)
                                | Dest::FontTbl
                                | Dest::FontAlt
                                | Dest::RevTbl
                                | Dest::Atn(_)
                                | Dest::Math
                        )
                    {
                        r.skip_chars -= 1;
                        first_in_group = false;
                        continue;
                    }
                    // `{\upr{ANSI}{\*\ud{Unicode}}}`: read the Unicode group only.
                    if word == "upr"
                        && first_in_group
                        && !starred
                        && let Some(at) = open_unicode_alternative(&mut r, bytes, i, &mut ud_checked_to)
                    {
                        i = at;
                        first_in_group = false;
                        continue;
                    }
                    if word == "info" {
                        r.info_depth = Some(r.depth());
                    }
                    r.word(word, param, starred, first_in_group);
                    first_in_group = false;
                    starred = false;
                    continue;
                }
                if r.skip_chars > 0 && n != b'\'' {
                    r.skip_chars -= 1;
                    i += 2;
                    first_in_group = false;
                    continue;
                }
                match n {
                    b'\'' => {
                        // `from_str_radix` takes a leading `+`: a pair that isn't both hex digits
                        // is not an escape at all.
                        let h = bytes
                            .get(i + 2..i + 4)
                            .and_then(|h| std::str::from_utf8(h).ok())
                            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
                            .and_then(|h| u8::from_str_radix(h, 16).ok());
                        match h {
                            Some(v) => {
                                if r.st.dest == Dest::Pict {
                                    // Hex digits, two at a time, without a String per picture byte.
                                    const HEX: &[u8; 16] = b"0123456789abcdef";
                                    let h = [HEX[usize::from(v >> 4)], HEX[usize::from(v & 0x0f)]];
                                    if let Ok(s) = std::str::from_utf8(&h) {
                                        r.text(s);
                                    }
                                } else {
                                    r.byte(v);
                                }
                                i += 4;
                            }
                            // Not two hex digits: the escape is malformed. Consume the escape and
                            // any hex digits of a truncated pair, and leave every other byte,
                            // `}` or a control word's `\`, to be read as the structure it is.
                            None => {
                                i += 2;
                                let mut n = 0;
                                while n < 2 && bytes.get(i).is_some_and(u8::is_ascii_hexdigit) {
                                    i += 1;
                                    n += 1;
                                }
                            }
                        }
                    }
                    b'*' => {
                        starred = true;
                        i += 2;
                        continue;
                    }
                    b'~' | b' ' => {
                        r.ch('\u{00A0}');
                        i += 2;
                    }
                    b'-' => {
                        r.ch('\u{00AD}');
                        i += 2;
                    }
                    b'_' => {
                        r.ch('\u{2011}');
                        i += 2;
                    }
                    b'\n' | b'\r' => {
                        r.word("par", None, false, false);
                        i += 2;
                    }
                    b'\\' | b'{' | b'}' => {
                        r.ch(n as char);
                        i += 2;
                    }
                    _ => i += 2,
                }
                first_in_group = false;
            }
            b'\r' | b'\n' | 0 => i += 1,
            _ => {
                // A run of plain text.
                let mut j = i;
                while bytes.get(j).is_some_and(|b| !matches!(b, b'{' | b'}' | b'\\' | b'\r' | b'\n' | 0)) {
                    j += 1;
                }
                let chunk = bytes.get(i..j).unwrap_or(b"");
                if r.st.dest == Dest::Pict && r.skip_chars == 0 && chunk.is_ascii() {
                    // Picture hex is not text: it needs no decoder, so neither a pending lead byte
                    // nor the code page's single-byte path applies to it.
                    if let Ok(s) = std::str::from_utf8(chunk) {
                        r.text(s);
                    }
                } else if r.skip_chars == 0 && chunk.is_ascii() && r.mb_decoder.is_none() {
                    // Plain ASCII with no multibyte run open: append it as it is.
                    if let Ok(s) = std::str::from_utf8(chunk) {
                        r.text(s);
                    }
                } else {
                    r.run(chunk);
                }
                i = j;
                first_in_group = false;
            }
        }
    }
    Ok(finalize(r))
}

fn finalize(mut r: Reader) -> Parsed {
    // A multibyte run ends here, and so does a note, comment, header or footer left open by a
    // truncated file.
    r.flush_high_surrogate();
    r.finish_multibyte();
    // A last paragraph with no `\par` (it ends at the closing brace, or the file is cut short)
    // takes the paragraph properties in force there, as in Word, not those the open groups
    // restore when they close.
    if r.st.dest == Dest::Body && r.sub.is_none() && r.hf.is_none() && !r.in_shape_text() && (r.para_has || !r.para.inlines.is_empty()) {
        r.end_para(false);
    }
    // Old formatting the file leaves open is incomplete: no change.
    r.drop_open_old_groups();
    while r.depth() > 0 {
        r.close();
    }
    r.end_sub();
    r.end_header_footer();
    if r.para_has || !r.para.inlines.is_empty() {
        r.end_para(false);
    }
    r.close_table();
    let [created, modified, printed] = r.dates.map(info_date);
    r.meta.created = created;
    r.info_more.commit_user_prop();
    let info = Info { more: std::mem::take(&mut r.info_more), modified, printed };
    let mut blocks = std::mem::take(&mut r.body);
    // A file that ends with `\sect` ends its last section there: no empty one follows, and
    // header or footer groups after that `\sect` (a section without text) are dropped.
    let mut last_section = r.sec.props(&r.page);
    last_section.no_endnote = r.no_endnote();
    last_section.fmt_change = r.section_change();
    let mut headers_footers = std::mem::take(&mut r.section_parts);
    if let Some(FBlock::Para(p)) = blocks.last_mut()
        && let Some(s) = p.section.take()
    {
        last_section = *s;
    } else {
        headers_footers.push(std::mem::take(&mut r.hf_parts));
    }
    if blocks.is_empty() {
        blocks.push(FBlock::Para(Para::default()));
    }
    let default_font = r.fonts.get(&r.deff).map(|n| n.to_string());
    let foreign_styles = r.foreign_styles();
    let own_styles = r.own_styles();
    let fixed_style_flags = r.fixed_style_flags();
    let normal_chr = r.normal_chr();
    Parsed {
        info,
        flow: Flow { blocks, meta: r.meta },
        page: r.page,
        doc_opts: r.doc_opts,
        last_section,
        default_font,
        def_langs: r.def_langs,
        headers_footers,
        foreign_styles,
        own_styles,
        fixed_style_flags,
        normal_chr,
        notes: r.notes,
        comments: r.comments,
        note_seps: std::mem::take(&mut r.note_seps),
        doc_notes: r.doc_notes,
        fet: r.fet,
        doc_set: r.doc_set,
        latent_styles: r.latent.take(),
        sec_marks: std::mem::take(&mut r.sec_marks),
    }
}

/// Most grid columns a table gets (the document model's own cap); excess columns merge narrowest first.
const MAX_GRID_COLS: usize = 63;
/// Grid columns of this width or less, in twips (1 pt), always merge: the document model refuses
/// them, and would then give the table equal columns.
const NO_GRID_GAP: i64 = 20;

/// The column grid of a table from its rows' cell right edges: every distinct edge starts a grid
/// column, and each cell spans the grid columns between its left and right edges, as Word lays
/// out RTF rows whose cells don't line up. Returns the widths in points, or none (equal columns)
/// when no grid fits, which only a row of more cells than grid columns can cause.
///
/// One odd row never costs the whole table its grid (a form exported from a spreadsheet, with
/// many narrow columns, otherwise had its wide title squeezed into one of four equal columns):
/// - Over [`MAX_GRID_COLS`] columns, or columns of [`NO_GRID_GAP`] or less, merge
///   ([`coarse_edges`]); other edges stay where each row puts them. Each merged cell edge moves
///   to the nearest grid edge.
/// - A cell that ends at or before the previous one (a zero-width cell, or a cell with no
///   `\cellx` of its own) still gets a grid column of its own; cells pushed past the table's
///   right edge move back.
pub(super) fn column_grid(rows: &mut [Vec<Cell>], rights: &[Vec<i32>]) -> Vec<f32> {
    if rights.len() != rows.len() {
        return Vec::new();
    }
    let mut edges: Vec<i32> = rights.iter().flatten().copied().filter(|&x| x > 0).collect();
    edges.sort_unstable();
    edges.dedup();
    if edges.is_empty() {
        return Vec::new();
    }
    let grid = coarse_edges(&edges);
    // Each cell's right edge as a grid edge number (1 = the first grid column's right edge).
    let mut ends: Vec<Vec<usize>> = Vec::with_capacity(rows.len());
    for (row, x) in rows.iter().zip(rights) {
        if row.len() > grid.len() {
            return Vec::new();
        }
        let mut at: Vec<usize> = Vec::with_capacity(row.len());
        let mut prev = 0;
        for i in 0..row.len() {
            let end = x.get(i).map_or(0, |&r| nearest_edge(&grid, r)).max(prev + 1);
            at.push(end);
            prev = end;
        }
        // Cells pushed past the right edge move back, each keeping a column of its own.
        let mut limit = grid.len();
        for end in at.iter_mut().rev() {
            *end = (*end).min(limit);
            limit = end.saturating_sub(1);
        }
        ends.push(at);
    }
    for (row, at) in rows.iter_mut().zip(&ends) {
        let mut left = 0;
        for (c, &end) in row.iter_mut().zip(at) {
            c.colspan = u32::try_from(end.saturating_sub(left)).unwrap_or(1).max(1);
            left = end;
        }
    }
    let mut prev = 0i64;
    grid.iter()
        .map(|&e| {
            let w = (i64::from(e) - prev) as f32 / 20.0;
            prev = i64::from(e);
            w
        })
        .collect()
}

/// The grid edges kept from the sorted, distinct, positive `edges`. The narrowest column merges
/// into the next, one at a time, so an edge moves only when it has to: while there are over
/// [`MAX_GRID_COLS`] columns, or columns of [`NO_GRID_GAP`] or less. All other edges, including
/// the table's right edge, are kept.
fn coarse_edges(edges: &[i32]) -> Vec<i32> {
    let n = edges.len();
    // Each edge's neighbours among the edges still kept.
    let mut left: Vec<Option<usize>> = (0..n).map(|i| i.checked_sub(1)).collect();
    let mut right: Vec<Option<usize>> = (1..=n).map(|i| (i < n).then_some(i)).collect();
    let mut kept = vec![true; n];
    let at = |i: Option<usize>| i.and_then(|i| edges.get(i)).map_or(0, |&e| i64::from(e));
    let width = |i: usize, left: &[Option<usize>]| at(Some(i)) - at(left.get(i).copied().flatten());
    let mut narrowest: BinaryHeap<Reverse<(i64, usize)>> = (0..n).map(|i| Reverse((width(i, &left), i))).collect();
    let mut count = n;
    while count > 1 {
        let Some(Reverse((w, i))) = narrowest.pop() else {
            break;
        };
        // A column that has since grown, or gone, has a fresher entry or none.
        if !kept.get(i).copied().unwrap_or(false) || w != width(i, &left) {
            continue;
        }
        if count <= MAX_GRID_COLS && w > NO_GRID_GAP {
            break;
        }
        // The column's right edge goes, unless it is the table's: then its left edge does.
        let last = right.get(i).copied().flatten().is_none();
        let Some(gone) = (if last { left.get(i).copied().flatten() } else { Some(i) }) else {
            break;
        };
        let before = left.get(gone).copied().flatten();
        let after = right.get(gone).copied().flatten();
        if let Some(slot) = before.and_then(|b| right.get_mut(b)) {
            *slot = after;
        }
        if let Some(a) = after {
            if let Some(slot) = left.get_mut(a) {
                *slot = before;
            }
            narrowest.push(Reverse((width(a, &left), a)));
        }
        if let Some(slot) = kept.get_mut(gone) {
            *slot = false;
        }
        count -= 1;
    }
    edges.iter().zip(&kept).filter(|&(_, &k)| k).map(|(&e, _)| e).collect()
}

/// The number of the grid edge nearest `x` (1-based; 0 is the table's left edge).
fn nearest_edge(grid: &[i32], x: i32) -> usize {
    if x <= 0 {
        return 0;
    }
    let p = grid.partition_point(|&e| e < x);
    let below = if p == 0 { 0 } else { grid.get(p - 1).copied().unwrap_or(0) };
    match grid.get(p) {
        Some(&above) if i64::from(above) - i64::from(x) <= i64::from(x) - i64::from(below) => p + 1,
        Some(_) => p,
        None => grid.len(),
    }
}

/// Gives the sections' tracked formatting changes (`\oldsprops`) their revision: the one of who
/// made each and when (`\srauth`, `\srdate`), whose mark is at the change's provisional revision
/// in `marks`; a change without them is the "Unknown" author's, undated.
fn set_section_revisions(doc: &mut Document, marks: &[model::RevMark]) {
    use wordcraft_doc::Block;
    let unknown = model::RevMark { author: "Unknown".to_string(), date: String::new(), id: None };
    let mark = |rev: u32| usize::try_from(rev).ok().and_then(|i| marks.get(i)).unwrap_or(&unknown).clone();
    let mut changes = Vec::new();
    for (i, b) in doc.body.iter().enumerate() {
        if let Block::Para(p) = &**b
            && let Some(c) = p.section.as_ref().and_then(|s| s.fmt_change.as_deref())
        {
            changes.push((Some(i), mark(c.rev)));
        }
    }
    if let Some(c) = doc.last_section.fmt_change.as_deref() {
        changes.push((None, mark(c.rev)));
    }
    for (at, m) in changes {
        let rev = model::format_revision(doc, &m);
        let change = match at {
            Some(i) => doc.body.get_mut(i).and_then(|b| match std::sync::Arc::make_mut(b) {
                Block::Para(p) => p.section.as_deref_mut().and_then(|s| s.fmt_change.as_deref_mut()),
                _ => None,
            }),
            None => doc.last_section.fmt_change.as_deref_mut(),
        };
        if let Some(c) = change {
            c.rev = rev;
        }
    }
}

/// Parse RTF bytes into a document.
pub fn import(bytes: &[u8]) -> Result<Document, String> {
    model::begin_import();
    let Parsed {
        flow,
        info,
        last_section,
        default_font,
        def_langs,
        headers_footers,
        foreign_styles,
        own_styles,
        fixed_style_flags,
        normal_chr,
        mut notes,
        comments,
        note_seps,
        doc_notes,
        fet,
        doc_opts,
        doc_set,
        latent_styles,
        sec_marks,
        ..
    } = parse_full(bytes, true)?;
    let mut doc = model::to_doc_in(&flow, last_section);
    info.apply(&mut doc);
    doc_opts.apply(&mut doc.settings);
    doc_set.apply(&mut doc.settings);
    let (mut foot, mut end) = doc_notes;
    if let Some(f) = foot.num_fmt.take() {
        doc.settings.footnote_format = f;
    }
    if let Some(f) = end.num_fmt.take() {
        doc.settings.endnote_format = f;
    }
    // Word reads a file that never says where footnotes go (no `\ftnbj` or `\ftntj` in the
    // document formatting, `\fet` absent or 0) as holding endnotes: every `{\footnote}` without
    // `\ftnalt` is an endnote then, numbered i, ii… whatever `\aftnn…` says.
    if foot.pos.is_none() && fet.unwrap_or(0) == 0 && notes.iter().any(|n| !n.endnote) {
        for n in &mut notes {
            n.endnote = true;
        }
        doc.settings.endnote_format = wordcraft_doc::section::NumFormat::LowerRoman;
    }
    (doc.settings.footnote_pr, doc.settings.endnote_pr) = (foot, end);
    // Each section's own headers and footers; those it leaves out stay linked to the previous.
    let mut sets = Vec::with_capacity(headers_footers.len());
    for parts in &headers_footers {
        let (mut headers, mut footers) = (wordcraft_doc::section::HeaderSet::default(), wordcraft_doc::section::HeaderSet::default());
        for (which, blocks) in parts {
            let blocks = model::part_blocks(&mut doc, blocks);
            let id = doc.add_part(if which.footer { wordcraft_doc::PartKind::Footer } else { wordcraft_doc::PartKind::Header }, blocks);
            let set = if which.footer { &mut footers } else { &mut headers };
            match which.pages {
                HfPages::Default => set.default = Some(id),
                HfPages::First => set.first = Some(id),
                HfPages::Even => set.even = Some(id),
            }
        }
        sets.push((headers, footers));
    }
    let mut sets = sets.into_iter();
    for b in &mut doc.body {
        if let wordcraft_doc::Block::Para(p) = &**b
            && p.section.is_some()
            && let wordcraft_doc::Block::Para(p) = std::sync::Arc::make_mut(b)
            && let Some(s) = p.section.as_deref_mut()
            && let Some((h, f)) = sets.next()
        {
            (s.headers, s.footers) = (h, f);
        }
    }
    if let Some((h, f)) = sets.next() {
        (doc.last_section.headers, doc.last_section.footers) = (h, f);
    }
    set_section_revisions(&mut doc, &sec_marks);
    place_notes_and_comments(&mut doc, notes, comments);
    place_note_separators(&mut doc, note_seps);
    // A drop cap's letter paragraph joins the paragraph it starts.
    super::frames::merge_drop_caps(&mut doc);
    // RTF's paragraph defaults are single spacing and no space around paragraphs; what a file
    // wants beyond that it states on each paragraph.
    let dp = &mut Arc::make_mut(&mut doc.styles).default_para;
    dp.space_before = Some(0.0);
    dp.space_after = Some(0.0);
    dp.line_spacing = Some(wordcraft_doc::props::LineSpacing::Multiple(1.0));
    // RTF has no kerning unless a run or style asks for it (`\kerningN`); the built-in 1 pt
    // default is for new documents only.
    Arc::make_mut(&mut doc.styles).default_chr.kern = None;
    if latent_styles.is_some() {
        Arc::make_mut(&mut doc.styles).latent_styles = latent_styles;
    }
    if default_font.is_some() {
        Arc::make_mut(&mut doc.styles).default_chr.font = default_font;
    }
    let [lang, lang_ea, lang_bidi] = def_langs;
    let chr = &mut Arc::make_mut(&mut doc.styles).default_chr;
    if let Some(tag) = lang {
        chr.lang = Some(tag.to_string());
    }
    for (tag, slot) in [(lang_ea, &mut chr.lang_ea), (lang_bidi, &mut chr.lang_bidi)] {
        if let Some(tag) = tag {
            *slot = Some(tag.into());
        }
    }
    // Another program's styles have what its stylesheet sets, not WordCraft's built-in
    // formatting; the outline level a heading style gives stays.
    for (id, para, chr) in foreign_styles {
        if let Some(s) = Arc::make_mut(&mut doc.styles).get_mut(&id) {
            s.para = wordcraft_doc::props::ParaProps { outline_level: s.para.outline_level, ..para };
            s.chr = chr;
        }
    }
    // The fixed styles' font alignment and adjust right indent, as their entries say.
    for (id, fa, adjust) in fixed_style_flags {
        if let Some(s) = Arc::make_mut(&mut doc.styles).get_mut(&id) {
            s.para.text_alignment = fa.or(s.para.text_alignment);
            s.para.adjust_right_indent = Some(adjust);
        }
    }
    // The document's own styles, which its paragraphs and runs already name.
    for style in own_styles {
        Arc::make_mut(&mut doc.styles).upsert(style);
    }
    if let Some(chr) = normal_chr {
        set_normal_chr(&mut doc, &chr);
    }
    // Without `\widowctrl` Word has widow control off for every paragraph that doesn't say.
    if !doc_opts.widow_control {
        set_widow_control_off(&mut doc);
    }
    restart_orphan_continues(&mut doc);
    Ok(doc)
}

/// Gives the Normal style the character formatting `chr` its stylesheet entry sets, while every
/// run and paragraph mark keeps the look it had without it: text in an RTF paragraph shows only
/// what its own words say, as Word draws it, so what Normal's formatting would change in a run's
/// resolved look becomes direct formatting on the run.
fn set_normal_chr(doc: &mut Document, chr: &wordcraft_doc::props::CharProps) {
    use wordcraft_doc::StoryRef;
    use wordcraft_doc::resolve::StyleResolver;
    let before = doc.styles.clone();
    match Arc::make_mut(&mut doc.styles).get_mut("Normal") {
        Some(s) => s.chr.overlay(chr),
        None => return,
    }
    let after = doc.styles.clone();
    let (old, new) = (StyleResolver::new(&before), StyleResolver::new(&after));
    let stories: Vec<StoryRef> = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|&id| StoryRef::Part(id))).collect();
    for story in stories {
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            let style = p.props.style.as_deref();
            let mut mark = p.mark.clone();
            let mut runs: Vec<_> = p.runs.iter().map(|r| r.props.clone()).collect();
            let mut changed = keep_look(&mut mark, style, &old, &new);
            for r in &mut runs {
                changed |= keep_look(r, style, &old, &new);
            }
            if !changed {
                continue;
            }
            if let Ok(p) = doc.para_mut(story, &path) {
                p.mark = mark;
                for (r, props) in p.runs.iter_mut().zip(runs) {
                    r.props = props;
                }
                p.touch();
            }
        }
    }
}

/// Sets on `c` each property of the formatting Normal's character formatting can change whose
/// resolved value in a paragraph of `style` differs between `old` and `new`, to its `old` value.
/// Whether any changed.
fn keep_look(
    c: &mut wordcraft_doc::props::CharProps,
    style: Option<&str>,
    old: &wordcraft_doc::resolve::StyleResolver,
    new: &wordcraft_doc::resolve::StyleResolver,
) -> bool {
    let (a, b) = (old.resolve_char(style, c), new.resolve_char(style, c));
    if a == b {
        return false;
    }
    if a.font != b.font {
        c.font = Some(a.font);
    }
    if a.size != b.size {
        c.size = Some(a.size);
    }
    if a.bold != b.bold {
        c.bold = Some(a.bold);
    }
    if a.italic != b.italic {
        c.italic = Some(a.italic);
    }
    if a.underline != b.underline {
        c.underline = Some(a.underline);
    }
    if a.strike != b.strike {
        c.strike = Some(a.strike);
    }
    if a.caps != b.caps {
        c.caps = Some(a.caps);
    }
    if a.small_caps != b.small_caps {
        c.small_caps = Some(a.small_caps);
    }
    if a.color != b.color {
        c.color = Some(a.color);
    }
    if a.spacing != b.spacing {
        c.spacing = Some(a.spacing);
    }
    true
}

/// Turns widow control off for every paragraph that doesn't set it, in every story: the body,
/// table cells (nested too), headers and footers, notes, comments and text boxes.
/// Every table's cells marked `\clvmrg` with no vertical merge above them start a merge, as Word
/// shows them (see [`wordcraft_doc::Table::restart_orphan_continues`]); nested tables included.
fn restart_orphan_continues(doc: &mut Document) {
    fn walk(blocks: &mut wordcraft_doc::Blocks, depth: usize) {
        for b in blocks.iter_mut() {
            if !matches!(&**b, Block::Table(_)) {
                continue;
            }
            if let Block::Table(t) = Arc::make_mut(b) {
                t.restart_orphan_continues();
                if depth < wordcraft_doc::table::MAX_TABLE_DEPTH {
                    for cell in t.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                        walk(&mut cell.blocks, depth + 1);
                    }
                }
            }
        }
    }
    use wordcraft_doc::StoryRef;
    let stories: Vec<StoryRef> = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|&id| StoryRef::Part(id))).collect();
    for story in stories {
        if let Ok(blocks) = doc.story_mut(story) {
            walk(blocks, 0);
        }
    }
}

fn set_widow_control_off(doc: &mut Document) {
    use wordcraft_doc::StoryRef;
    let stories: Vec<StoryRef> = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|&id| StoryRef::Part(id))).collect();
    for story in stories {
        for path in doc.para_paths(story) {
            let unset = doc.para(story, &path).is_some_and(|p| p.props.widow_control.is_none());
            if !unset {
                continue;
            }
            if let Ok(p) = doc.para_mut(story, &path) {
                p.props.widow_control = Some(false);
                p.touch();
            }
        }
    }
}

/// Turn the place markers the reader left in the text into note references, comment ranges and
/// positional tabs, and add the notes' and comments' stories to `doc`.
fn place_notes_and_comments(doc: &mut Document, notes: Vec<NoteData>, comments: Vec<CommentData>) {
    use wordcraft_doc::para::NoteKind;
    use wordcraft_doc::{Comment, PartKind};
    // (kind, part id, custom mark) per note, by index.
    let mut note_parts: Vec<(NoteKind, u32, String)> = Vec::new();
    for n in notes {
        let (pk, nk, style) =
            if n.endnote { (PartKind::Endnote, NoteKind::Endnote, "EndnoteText") } else { (PartKind::Footnote, NoteKind::Footnote, "FootnoteText") };
        let mut blocks = model::part_blocks(doc, &n.blocks);
        for b in &mut blocks {
            if let Block::Para(p) = Arc::make_mut(b)
                && p.props.style.is_none()
            {
                p.props.style = Some(style.to_string());
            }
        }
        note_parts.push((nk, doc.add_part(pk, blocks), n.custom));
    }
    // RTF range id to the comment's id in the document.
    let mut by_rtf: HashMap<i64, u32> = HashMap::new();
    for (k, c) in comments.into_iter().enumerate() {
        let id = k as u32;
        let blocks = model::part_blocks(doc, &c.blocks);
        let part = doc.add_part(PartKind::Comment, blocks);
        doc.comments
            .insert(id, Comment { author: c.author, initials: c.initials, date: c.date, parent: None, resolved: false, part, ..Default::default() });
        by_rtf.insert(i64::from(c.rtf_id), id);
    }
    let ctx = Placer { note_parts, by_rtf };
    let mut body = std::mem::take(&mut doc.body);
    ctx.blocks(&mut body, None, 0);
    doc.body = body;
    let ids: Vec<u32> = doc.parts.keys().copied().collect();
    for id in ids {
        let Some(part) = doc.parts.get_mut(&id) else { continue };
        let own = ctx.note_parts.iter().find(|(_, p, _)| *p == id).map(|(k, p, c)| (*k, *p, c.as_str()));
        ctx.blocks(&mut part.blocks, own, 0);
        // A note starts with its own number (or custom mark), as Word's do.
        if let Some((kind, pid, custom)) = own
            && let Some(first) = part.blocks.first_mut()
            && let Block::Para(p) = Arc::make_mut(first)
            && !p.objects.iter().any(|o| matches!(o, InlineObject::NoteRef { id, .. } if *id == pid))
        {
            let props = Placer::ref_props(kind);
            if p.insert_object(0, InlineObject::NoteRef { kind, id: pid, custom: custom.to_string() }, &props).is_err() {
                // The paragraph can't take it; the note simply has no number mark.
            }
        }
    }
}

/// The document's own note separator stories, in the order of [`super::state::SEP_WORDS`].
fn place_note_separators(doc: &mut Document, seps: [Option<Vec<FBlock>>; 6]) {
    let ctx = Placer { note_parts: Vec::new(), by_rtf: HashMap::new() };
    for (k, story) in seps.into_iter().enumerate() {
        let Some(story) = story else { continue };
        let mut blocks = model::part_blocks(doc, &story);
        ctx.blocks(&mut blocks, None, 0);
        // Word's default groups (one paragraph holding only the kind's own line, no paragraph
        // formatting of its own) store nothing: the built-in separator is drawn.
        if is_default_separator(&blocks, k % 3 == 1) {
            continue;
        }
        let s = if k < 3 { &mut doc.footnote_separators } else { &mut doc.endnote_separators };
        let slot = match k % 3 {
            0 => &mut s.separator,
            1 => &mut s.continuation_separator,
            _ => &mut s.continuation_notice,
        };
        *slot = Some(blocks);
    }
}

/// One paragraph without text or direct paragraph formatting holding only the separator line
/// (`continuation`: the continuation line).
fn is_default_separator(blocks: &Blocks, continuation: bool) -> bool {
    let [b] = blocks.as_slice() else { return false };
    let Block::Para(p) = &**b else { return false };
    let [o] = p.objects.as_slice() else { return false };
    // Every RTF paragraph without `\aspalpha`/`\aspnum` says no automatic Asian spacing, one
    // without `\adjustright` says no automatic right indent, and `\ql` is the default alignment
    // (written for every paragraph): not formatting of its own.
    let plain = wordcraft_doc::props::ParaProps {
        style: p.props.style.clone(),
        align: p.props.align.filter(|a| *a == wordcraft_doc::Align::Left),
        auto_space_de: p.props.auto_space_de,
        auto_space_dn: p.props.auto_space_dn,
        adjust_right_indent: p.props.adjust_right_indent,
        ..Default::default()
    };
    o.as_note_separator() == Some(continuation) && p.plain_text().trim().is_empty() && p.props == plain
}

struct Placer {
    note_parts: Vec<(wordcraft_doc::para::NoteKind, u32, String)>,
    by_rtf: HashMap<i64, u32>,
}

impl Placer {
    fn ref_props(kind: wordcraft_doc::para::NoteKind) -> wordcraft_doc::CharProps {
        let style = if kind == wordcraft_doc::para::NoteKind::Endnote { "EndnoteReference" } else { "FootnoteReference" };
        wordcraft_doc::CharProps { style: Some(style.into()), ..Default::default() }
    }

    fn blocks(&self, bl: &mut Blocks, own: Option<(wordcraft_doc::para::NoteKind, u32, &str)>, depth: usize) {
        for b in bl.iter_mut() {
            let needs = match &**b {
                Block::SubDocument(_) => false,
                Block::Para(p) => p.text.contains(MARK_OPEN),
                Block::Table(_) => depth < 8,
            };
            if !needs {
                continue;
            }
            match Arc::make_mut(b) {
                Block::SubDocument(_) => {}
                Block::Para(p) => self.para(p, own),
                Block::Table(t) => {
                    for r in &mut t.rows {
                        for c in &mut r.cells {
                            self.blocks(&mut c.blocks, own, depth + 1);
                        }
                    }
                }
            }
        }
    }

    fn para(&self, p: &mut Paragraph, own: Option<(wordcraft_doc::para::NoteKind, u32, &str)>) {
        // Every pass removes one marker, so this ends; the bound is only a seat belt.
        for _ in 0..100_000 {
            let Some(a) = p.text.find(MARK_OPEN) else { return };
            let Some(len) = p.text.get(a..).and_then(|t| t.find(MARK_CLOSE)) else { return };
            let end = a + len + MARK_CLOSE.len_utf8();
            let inner = p.text.get(a + MARK_OPEN.len_utf8()..a + len).unwrap_or("").to_string();
            let mut chars = inner.chars();
            let tag = chars.next().unwrap_or(' ');
            let n = chars.as_str().parse::<i64>().unwrap_or(i64::MIN);
            let (obj, props) = match tag {
                'N' => match usize::try_from(n).ok().and_then(|i| self.note_parts.get(i)) {
                    Some((kind, id, custom)) => {
                        (Some(InlineObject::NoteRef { kind: *kind, id: *id, custom: custom.clone() }), Self::ref_props(*kind))
                    }
                    None => (None, Default::default()),
                },
                'S' => match own {
                    Some((kind, id, custom)) => (Some(InlineObject::NoteRef { kind, id, custom: custom.to_string() }), Self::ref_props(kind)),
                    None => (None, Default::default()),
                },
                // A separator line (`\chftnsep`, `\chftnsepc`: 1).
                'L' => (Some(InlineObject::note_separator(n == 1)), Default::default()),
                'B' => (self.by_rtf.get(&n).map(|&id| InlineObject::CommentStart { id }), Default::default()),
                'E' => (self.by_rtf.get(&n).map(|&id| InlineObject::CommentEnd { id }), Default::default()),
                // A positional tab, in the formatting its marker was read in.
                super::ptab::TAG => (super::ptab::decode(n), p.props_of_char(a).clone()),
                _ => (None, Default::default()),
            };
            if p.delete(a, end).is_err() {
                return;
            }
            if let Some(o) = obj
                && p.insert_object(a, o, &props).is_err()
            {
                return;
            }
        }
    }
}

#[cfg(test)]
mod parameter_tests {
    use super::{FBlock, document_end, parse, past_control};

    #[test]
    fn long_parameters_keep_only_the_following_text() {
        for (rtf, expected) in [(br"{\rtf1\ansi\li-999999999999 z}".as_slice(), "z"), (br"{\rtf1\ansi\fs24000000000000 y}".as_slice(), "y")] {
            let flow = parse(rtf).unwrap();
            let FBlock::Para(p) = &flow.blocks[0] else { panic!("expected paragraph") };
            assert_eq!(p.text(), expected);
        }
    }

    #[test]
    fn padded_binary_count_skips_a_payload_brace_before_finding_document_end() {
        let rtf = br"{\rtf1\ansi\bin0000000000000001 }Y}ignored";
        let end = rtf.iter().rposition(|b| *b == b'}').unwrap();
        assert_eq!(document_end(rtf, 0), end);
        let flow = parse(rtf).unwrap();
        let FBlock::Para(p) = &flow.blocks[0] else { panic!("expected paragraph") };
        assert_eq!(p.text(), "Y");
    }

    #[test]
    fn control_prescan_consumes_all_digits_and_saturates_binary_counts() {
        for control in [
            br"\li999999999999999999999999999999 x".as_slice(),
            br"\li-999999999999999999999999999999 x".as_slice(),
            br"\bin-999999999999999999999999999999 x".as_slice(),
        ] {
            assert_eq!(past_control(control, 0), control.len() - 1);
        }
        let control = br"\bin999999999999999999999999999999 x";
        assert_eq!(past_control(control, 0), control.len() - 1 + i32::MAX as usize);
    }
}
