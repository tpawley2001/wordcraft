use super::{
    Block, CharProps, CmdError, CmdResult, Float, InlineObject, Paragraph, PartKind, Path, Pos, Rgb, Selection, Session, ShapeKind, StoryRef, Table,
    Value, Wrap, delete_selection, json, p, para_block, sel_result,
};

/// Insert a block after the caret's paragraph (splitting it if the caret is mid-paragraph).
fn insert_block_at_caret(s: &mut Session, block: Block) -> Result<Path, CmdError> {
    let at = delete_selection(s)?;
    let len = s.doc.para_at(&at).map(|p| p.len()).unwrap_or(0);
    let insert_at = if at.off == 0 {
        at.path.clone()
    } else {
        let new = s.doc.split_paragraph(&at)?;
        if at.off >= len { at.path.with_last(at.path.last() + 1) } else { new.path }
    };
    s.doc.insert_block(at.story, &insert_at, block)?;
    // Word keeps a paragraph after a table.
    let next = insert_at.with_last(insert_at.last() + 1);
    if s.doc.block(at.story, &next).is_none() {
        s.doc.insert_block(at.story, &next, Block::Para(Paragraph::new()))?;
    }
    // An empty paragraph we inserted before? Remove if the table took its place at the start.
    Ok(insert_at)
}

/// The widest Fixed column width, 22 in, as Word allows.
const MAX_COL_WIDTH: f64 = 22.0 * 72.0;

/// Most rows an inserted table has. The table model holds more, but an inserted table starts
/// small: the command that inserts one clamps to this, so the others read it rather than
/// repeating the number.
pub const MAX_TABLE_ROWS: usize = 1_000;

/// The width a new table's columns share, as in Word (#6303): the text width of the section the
/// caret is in (as laid out), or in a body section set in columns, the width of the caret's
/// column. Headers, footers and notes take their section's text width.
fn table_width_at_caret(s: &mut Session) -> f32 {
    let sect = crate::cmd::page::laid_out_sect(s);
    let boxes = sect.column_boxes();
    let Some(&(_, first)) = boxes.first().filter(|_| boxes.len() > 1 && s.sel.focus.story == StoryRef::Body) else {
        return sect.text_width();
    };
    if boxes.iter().all(|(_, w)| (w - first).abs() < 0.01) {
        return first;
    }
    // Unequal columns: the one the caret is laid out in (the first when it isn't laid out). The
    // caret's lines start at their column's left edge whatever their direction; the caret's own x
    // can't tell touching columns apart, as the start of one column is the end of the other.
    let focus = s.sel.focus.clone();
    let l = s.layout();
    let Some((caret, page)) = l.caret(&focus).and_then(|c| Some((c, l.pages.get(c.page)?))) else { return first };
    let lines_x = page.items.iter().find_map(|it| match it {
        wordcraft_layout::Placed::Lines { story: StoryRef::Body, path, para, l0, l1, x, .. }
            if *path == focus.path && (*l0..*l1).contains(&para.line_of(focus.off)) =>
        {
            Some(*x)
        }
        _ => None,
    });
    let x = lines_x.unwrap_or(caret.x) - page.body.x;
    // The column with the rightmost left edge at or before x. `column_boxes` is in reading order,
    // which in a right-to-left section runs leftwards, so pick by edge, not by position in it.
    boxes.iter().filter(|(cx, _)| x >= cx - 0.5).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(first, |(_, w)| *w)
}

pub(super) fn table(s: &mut Session, v: &Value) -> CmdResult {
    let rows = p::u64(v, "rows").unwrap_or(2).clamp(1, MAX_TABLE_ROWS as u64) as usize;
    let cols = p::u64(v, "cols").unwrap_or(2).clamp(1, 63) as usize;
    // Insert Table's AutoFit behavior; without it, equal columns across the text width.
    let fit = match p::str(v, "autofit") {
        None => None,
        Some(m @ ("fixed" | "contents" | "window")) => Some(m),
        Some(x) => return Err(CmdError::Params(format!("unknown AutoFit behavior `{x}`"))),
    };
    // Fixed column width: 0 (or none) is Auto; Word takes 0 to 22 in.
    let col_width = match v.get("colWidth") {
        _ if fit != Some("fixed") => 0.0,
        None | Some(Value::Null) => 0.0,
        Some(w) => match w.as_f64() {
            Some(w) if (0.0..=MAX_COL_WIDTH).contains(&w) => w as f32,
            _ => return Err(CmdError::Params("`colWidth` must be between 0 and 1584 pt (22 in)".into())),
        },
    };
    let style = match p::str(v, "style") {
        Some(st) => Some(s.doc.styles.find(st).map(|x| x.id.clone()).ok_or_else(|| CmdError::Params(format!("no table style `{st}`")))?),
        // Table Styles › Set as Default (§17.15.1.24): new tables take the document's default.
        None => crate::cmd::table_style::default_style(s),
    };
    // Like Word, a table inserted in a right-to-left paragraph is a right-to-left table (#2634):
    // its first cell stands at the right, so Tab, which follows reading order, moves leftwards.
    let bidi = s.doc.para_at(&s.sel.focus).is_some_and(|p| s.doc.styles.resolve_para(&p.props).bidi);
    let typing = s.typing_props();
    // The table replaces the selection: it is sized for where it goes once the selection is
    // deleted, as a selection across a section break leaves one section's properties (#6303).
    delete_selection(s)?;
    // A new revision, so the caret's column is read from the pages laid out after the deletion.
    s.touch();
    let width = table_width_at_caret(s);
    let mut t = Table::new(rows, cols, width);
    if style.is_some() {
        t.props.style = style;
    }
    if let Some(mode) = fit {
        // As `table.autofit` would fit it in the caret's section and column.
        crate::cmd::table::fit_table(&s.doc, &mut t, mode, width);
        if col_width > 0.0 {
            t.grid.iter_mut().for_each(|g| *g = col_width);
            t.props.width = None;
            t.props.width_pct = None;
            crate::cmd::table::sync_cell_widths(&mut t);
        }
    }
    if bidi {
        t.props.bidi_visual = true;
    }
    cells_in_language(&mut t, &typing);
    let story = s.sel.focus.story;
    let mut path = insert_block_at_caret(s, Block::Table(t))?;
    // AutoCaption: the label's caption above or below the table, in the same undo step.
    s.sel = Selection::caret(Pos { story, path: path.clone(), off: 0 });
    if crate::cmd::references::add_auto_caption(s, crate::cmd::references::AUTO_TABLE)? == Some(true) {
        path = crate::cmd::references::below_caption(&path);
    }
    let mut first = path.0.clone();
    first.extend([0, 0, 0]);
    s.sel = Selection::caret(Pos { story, path: Path(first), off: 0 });
    // Remember dimensions for new tables: the next Insert Table opens with these; `false`
    // forgets them.
    match p::bool(v, "remember") {
        Some(true) => {
            s.prefs.insert_table = crate::prefs::InsertTablePrefs {
                rows: rows as u32,
                cols: cols as u32,
                autofit: fit.unwrap_or("fixed").into(),
                col_width,
                remember: true,
            }
        }
        Some(false) => s.prefs.insert_table = Default::default(),
        None => {}
    }
    Ok(json!({"table": path.0}))
}

/// Like Word, a new table is in the language of the text it is inserted in (#6013): each cell's
/// paragraph mark takes `at`'s languages and Do not check spelling, so what is typed in the cells
/// is proofed in that language rather than the document's default. Unset ones stay unset.
fn cells_in_language(t: &mut Table, at: &CharProps) {
    for cell in t.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
        for b in &mut cell.blocks {
            if let Block::Para(p) = std::sync::Arc::make_mut(b) {
                let mark = &mut p.mark;
                if at.lang.is_some() {
                    mark.lang.clone_from(&at.lang);
                }
                for (to, from) in [(&mut mark.lang_ea, &at.lang_ea), (&mut mark.lang_bidi, &at.lang_bidi)] {
                    if from.is_some() {
                        to.clone_from(from);
                    }
                }
                if at.no_proof.is_some() {
                    mark.no_proof = at.no_proof;
                }
            }
        }
    }
}

/// Minimal base64 (standard alphabet, padding optional, whitespace ignored).
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut n = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((buf >> n) as u8);
            buf &= (1 << n) - 1;
        }
    }
    Some(out)
}

pub fn base64_encode(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for ch in b.chunks(3) {
        let n =
            (ch.first().copied().unwrap_or(0) as u32) << 16 | (ch.get(1).copied().unwrap_or(0) as u32) << 8 | ch.get(2).copied().unwrap_or(0) as u32;
        for i in 0..4 {
            if i <= ch.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub(crate) fn picture(s: &mut Session, v: &Value) -> CmdResult {
    let Some(bytes) = picture_bytes(v)? else {
        s.push_ui_request(json!({"open": "insertPicture"}));
        return sel_result(s);
    };
    place_picture(s, bytes, p::f32(v, "width"), p::str(v, "alt").unwrap_or(""))
}

/// The media extension of an encoded image by its magic bytes, as the picture probe accepted it
/// (TIFF included when its compression is one the `image` crate decodes within limits).
pub(crate) fn image_ext(bytes: &[u8]) -> &'static str {
    match bytes.get(..4) {
        Some([0x89, b'P', b'N', b'G']) => "png",
        Some([0xFF, 0xD8, ..]) => "jpeg",
        Some([b'G', b'I', b'F', _]) => "gif",
        Some([b'R', b'I', b'F', b'F']) => "webp",
        Some([b'B', b'M', ..]) => "bmp",
        Some([b'I', b'I', 0x2A, 0x00]) | Some([b'M', b'M', 0x00, 0x2A]) => "tiff",
        _ => "png",
    }
}

/// Refuse a raster picture the renderer cannot display, without decoding its pixels (#5637).
/// A smaller display width does not change the decode peak; the pixmap also has `u16` sides.
pub(crate) fn check_picture_size(pic: &wordcraft_geom::picture::Probe<'_>) -> Result<(), CmdError> {
    if !pic.fits(wordcraft_geom::MAX_DECODED_BYTES) || pic.width > u32::from(u16::MAX) || pic.height > u32::from(u16::MAX) {
        return Err(CmdError::Failed(format!(
            "the picture is too large to display ({} × {} pixels); resize it and try again",
            pic.width, pic.height
        )));
    }
    Ok(())
}

/// The encoded picture a command's `data` (base64) or `path` gives, `None` when it gives neither.
pub(crate) fn picture_bytes(v: &Value) -> Result<Option<Vec<u8>>, CmdError> {
    if let Some(d) = p::str(v, "data") {
        base64_decode(d).map(Some).ok_or_else(|| CmdError::Params("bad base64 data".into()))
    } else if let Some(path) = p::str(v, "path") {
        crate::io::read_file(path).map(Some).map_err(CmdError::Failed)
    } else {
        Ok(None)
    }
}

/// An encoded picture's natural size in points and its media extension, refusing what the app
/// cannot show. Natural size: pixels at 96 ppi, or a metafile's own frame (WMF, EMF: #802). A
/// picture that is never decoded (a TIFF with JPEG strips, #3645) is refused.
pub(crate) fn picture_natural_size(bytes: &[u8]) -> Result<(f32, f32, &'static str), CmdError> {
    if bytes.len() > 200 << 20 {
        return Err(CmdError::Failed("image is larger than 200 MB".into()));
    }
    match wordcraft_geom::picture::probe(bytes) {
        Ok(pic) => {
            check_picture_size(&pic)?;
            Ok((pic.width as f32 * 0.75, pic.height as f32 * 0.75, image_ext(bytes)))
        }
        Err(wordcraft_geom::picture::Refusal::Unsupported(why)) => Err(CmdError::Failed(why.into())),
        Err(_) => wordcraft_render::metafile_size(bytes)
            .ok_or_else(|| CmdError::Failed("not a supported image (PNG, JPEG, GIF, WebP, BMP, TIFF, WMF, EMF)".into())),
    }
}

/// Insert an encoded image at the selection as an inline picture, `width` points wide (default:
/// its natural size at 96 ppi), never wider than the text column. The caret ends after it, so a
/// script's next typing doesn't replace it (#965); Picture Format commands still act on it. The
/// app selects a picture the person inserts (`WordApp::run`).
fn place_picture(s: &mut Session, bytes: Vec<u8>, width: Option<f32>, alt: &str) -> CmdResult {
    let (natural_w, natural_h, ext) = picture_natural_size(&bytes)?;
    // Fit to the destination cell, column and paragraph indents before adding the picture.
    let max_w = s.room_at(&s.sel.ordered().0);
    let key = s.doc.add_media(bytes, ext);
    let (mut w, mut h) = (natural_w, natural_h);
    if let Some(want) = width {
        // At most 22 inches, as for icons: a huge width made the height of a tall picture infinite.
        let k = want.clamp(4.0, 1584.0) / w.max(1.0);
        w *= k;
        h *= k;
    }
    if w > max_w {
        h *= max_w / w;
        w = max_w;
    }
    let obj = InlineObject::Image {
        media: key.clone(),
        w,
        h,
        alt: alt.to_string(),
        // Word locks the aspect ratio of a picture it inserts.
        float: Float { lock_aspect: Some(true), ..Float::default() },
        crop: [0.0; 4],
        fx: Default::default(),
        ole: None,
    };
    // A selected Drawing Canvas takes it in.
    if let Some(i) = crate::cmd::canvas::add_member(s, obj.clone())? {
        return Ok(json!({"media": key, "canvasMember": i}));
    }
    let props = s.typing_props();
    let at = delete_selection(s)?;
    let end = s.doc.insert_object(&at, obj, &props)?;
    s.sel = Selection::caret(end);
    Ok(json!({"media": key, "width": w, "height": h}))
}

/// Insert › Icons: a library icon (original artwork drawn in code, `wordcraft_render::icon_lib`)
/// rendered to a PNG picture `size` points square (default 1 inch) in `color` (default black).
/// Without an `id` it lists the library (narrowed by `query` and `category`) and asks a front end
/// for its icon picker.
pub(super) fn icon(s: &mut Session, v: &Value) -> CmdResult {
    use wordcraft_render::icon_lib;
    let Some(id) = p::str(v, "id") else {
        let category = p::str(v, "category").and_then(icon_lib::Category::parse);
        let icons: Vec<Value> = icon_lib::search(p::str(v, "query").unwrap_or(""), category)
            .iter()
            .map(|i| json!({"id": i.id, "name": i.name, "category": i.category.name(), "keywords": i.keywords}))
            .collect();
        s.push_ui_request(json!({"open": "icons"}));
        return Ok(json!({"icons": icons}));
    };
    let icon = icon_lib::find(id).ok_or_else(|| CmdError::Params(format!("no icon {id:?} (insert.icon without an id lists them)")))?;
    let ink = match p::str(v, "color") {
        Some(c) => Rgb::parse(c).ok_or_else(|| CmdError::Params(format!("bad color {c:?}: use RRGGBB")))?,
        None => Rgb::BLACK,
    };
    let size = p::f32(v, "size").unwrap_or(72.0).clamp(4.0, 1584.0);
    // About 300 pixels per inch, so it prints sharply.
    let px = (size * 300.0 / 72.0).round().clamp(64.0, 1024.0) as u32;
    let png = icon_lib::render(icon, px, ink).to_png();
    if png.is_empty() {
        return Err(CmdError::Failed("couldn't draw the icon".into()));
    }
    let mut r = place_picture(s, png, Some(size), icon.name)?;
    r["icon"] = json!(icon.id);
    Ok(r)
}

pub(super) fn shape(s: &mut Session, v: &Value) -> CmdResult {
    let kind: ShapeKind =
        serde_json::from_value(v.get("kind").cloned().unwrap_or(json!("rectangle"))).map_err(|e| CmdError::Params(e.to_string()))?;
    let w = p::f32(v, "width").unwrap_or(108.0).clamp(4.0, 2000.0);
    let h =
        p::f32(v, "height").unwrap_or(if kind == ShapeKind::Line { 1.0 } else { 72.0 }).clamp(if kind.is_connector() { 0.0 } else { 1.0 }, 2000.0);
    let fill = match p::str(v, "fill") {
        Some(c) => Rgb::parse(c),
        None if kind.is_open() => None,
        None => Some(Rgb(0x15, 0x60, 0x82)),
    };
    // Arrowheads on lines and connectors.
    let (arrow_start, arrow_end) = match p::str(v, "arrow") {
        Some("end") => (false, true),
        Some("start") => (true, false),
        Some("both") => (true, true),
        Some("none") | None => (false, false),
        Some(x) => return Err(CmdError::Params(format!("`arrow`: none, start, end or both, not `{x}`"))),
    };
    let extra = wordcraft_doc::connector::ShapeExtra { arrow_start, arrow_end, ..Default::default() };
    // Connectors float in front of the text, so they can be glued to floating shapes.
    let float = if kind.is_connector() {
        Float { wrap: Wrap::InFrontOfText, ..Default::default() }
    } else {
        Float { wrap: Wrap::Inline, ..Default::default() }
    };
    let stroke = p::str(v, "stroke").and_then(Rgb::parse).or(Some(Rgb(0x0E, 0x40, 0x5A)));
    let obj = InlineObject::Shape {
        kind,
        w,
        h,
        fill: fill.map(wordcraft_doc::fill::Fill::solid),
        stroke,
        stroke_width: 1.0,
        float,
        story: None,
        freeform: None,
        effects: Default::default(),
        extra,
    };
    // A selected Drawing Canvas takes it in (and stays selected for the next one).
    if crate::cmd::canvas::add_member(s, obj.clone())?.is_some() {
        return sel_result(s);
    }
    // Word draws a new shape beside what is selected and never deletes it: the shape just
    // inserted (which is selected) stays, and so does selected text (#2019). It goes after the
    // selection and becomes the selection. (A picture does replace the selection, as in Word.)
    let props = s.typing_props();
    let (_, at) = s.sel.ordered();
    let end = s.doc.insert_object(&at, obj, &props)?;
    s.sel = Selection { anchor: at, focus: end };
    sel_result(s)
}

pub(super) fn text_box(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(name) = p::str(v, "entry") {
        // A Text Boxes gallery entry, inserted with its own behaviour like any building block.
        let e = crate::cmd::tools::gallery_entry(&s.doc, name, "txtBox")
            .ok_or_else(|| CmdError::Params(format!("no Text Boxes gallery entry `{name}`")))?;
        let (frag, behavior) = crate::cmd::tools::entry_fragment(&s.doc, e);
        crate::cmd::tools::insert_with_behavior(s, &frag, &behavior)?;
        return sel_result(s);
    }
    // Simple Text Box: a floating box centred in the column, its placeholder selected.
    let simple = match p::str(v, "preset") {
        None => false,
        Some("simple") => true,
        Some(other) => return Err(CmdError::Params(format!("unknown text box preset `{other}`"))),
    };
    let default_text = if simple { "[Type the text of your text box here.]" } else { "" };
    let text = p::str(v, "text").unwrap_or(default_text).to_string();
    let default_w = if simple { 252.0 } else { 144.0 };
    let w = p::f32(v, "width").unwrap_or(default_w).clamp(18.0, 2000.0);
    let h = p::f32(v, "height").unwrap_or(72.0).clamp(18.0, 2000.0);
    let id = s.doc.try_add_part(PartKind::TextBox, vec![para_block(Paragraph::with_text(&text, CharProps::default()))])?;
    let obj = InlineObject::Shape {
        kind: ShapeKind::TextBox,
        w,
        h,
        fill: Some(wordcraft_doc::fill::Fill::solid(Rgb::WHITE)),
        stroke: Some(Rgb::BLACK),
        stroke_width: 0.75,
        float: if simple {
            Float {
                wrap: Wrap::Square,
                h_rel: wordcraft_doc::para::Anchor::Column,
                h_align: Some(wordcraft_doc::para::FloatAlign::Center),
                v_rel: wordcraft_doc::para::Anchor::Paragraph,
                y: 0.0,
                v_align: None,
                ..Float::default()
            }
        } else {
            Float::default()
        },
        story: Some(id),
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    };
    // A selected Drawing Canvas takes it in; otherwise it goes at the caret.
    if crate::cmd::canvas::add_member(s, obj.clone())?.is_none() {
        let props = s.typing_props();
        let at = delete_selection(s)?;
        s.doc.insert_object(&at, obj, &props)?;
    }
    // Like Word, type straight into the new box; Simple Text Box selects its placeholder so
    // typing replaces it.
    let end = s.doc.end_of(StoryRef::Part(id));
    s.sel = if simple { Selection { anchor: s.doc.start_of(StoryRef::Part(id)), focus: end } } else { Selection::caret(end) };
    Ok(json!({"story": id}))
}
