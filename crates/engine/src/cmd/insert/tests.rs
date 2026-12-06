use super::*;

/// #3619: a huge finite width can't make a tall picture's height infinite, which a `.json` save
/// writes as `null` and can't read back.
#[test]
fn a_huge_picture_width_keeps_the_size_finite() {
    let img = image::RgbaImage::from_pixel(2, 400, image::Rgba([10, 20, 30, 255]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut s = Session::new(wordcraft_doc::Document::new());
    let r = s.run("insert.picture", &json!({"data": base64_encode(&png), "width": 3e38})).unwrap();
    let (w, h) = (r["width"].as_f64().unwrap(), r["height"].as_f64().unwrap());
    assert!(w.is_finite() && h.is_finite() && (h / w - 200.0).abs() < 0.01, "{w} x {h}");
    let saved = crate::io::save_bytes("a.json", &s.doc).unwrap();
    assert!(crate::io::open_bytes("a.json", &saved).is_ok());
}

/// A 4 × 4 RGB TIFF that says its strips are JPEG (they aren't): its header still reads.
fn jpeg_strip_tiff() -> Vec<u8> {
    let mut t = Vec::new();
    image::RgbImage::new(4, 4).write_to(&mut std::io::Cursor::new(&mut t), image::ImageFormat::Tiff).unwrap();
    assert_eq!(&t[..4], b"II*\0");
    let ifd = u32::from_le_bytes(t[4..8].try_into().unwrap()) as usize;
    let n = usize::from(u16::from_le_bytes([t[ifd], t[ifd + 1]]));
    let e = (0..n).map(|i| ifd + 2 + 12 * i).find(|&e| t[e..e + 2] == 259u16.to_le_bytes()).unwrap();
    t[e + 8..e + 10].copy_from_slice(&7u16.to_le_bytes());
    t
}

/// #3645: a TIFF with JPEG strips is never decoded, so it is neither inserted nor swapped in;
/// before, its readable header was all insertion looked at.
#[test]
fn tiffs_with_jpeg_strips_are_refused() {
    let tiff = jpeg_strip_tiff();
    assert_eq!(wordcraft_render::image_size(&tiff), Some((4, 4)), "its header reads");
    let mut s = Session::new(wordcraft_doc::Document::new());
    let e = s.run("insert.picture", &json!({"data": base64_encode(&tiff)})).unwrap_err().to_string();
    assert!(e.contains("TIFF"), "{e}");
    assert!(s.doc.media.is_empty());
    let mut plain = Vec::new();
    image::RgbImage::new(4, 4).write_to(&mut std::io::Cursor::new(&mut plain), image::ImageFormat::Tiff).unwrap();
    s.run("insert.picture", &json!({"data": base64_encode(&plain)})).unwrap();
    let e = s.run("picture.change", &json!({"data": base64_encode(&tiff)})).unwrap_err().to_string();
    assert!(e.contains("TIFF"), "{e}");
    assert_eq!(s.doc.media.len(), 1);
}

/// A small PNG with its header changed to declare the requested size. The pixel data stays
/// tiny: insertion must reject an oversized header before anything decodes it (#5637).
fn png_with_declared_size(width: u32, height: u32, sixteen_bit: bool) -> Vec<u8> {
    let img = if sixteen_bit {
        image::DynamicImage::ImageRgba16(image::ImageBuffer::new(1, 1))
    } else {
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(1, 1))
    };
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png[16..20].copy_from_slice(&width.to_be_bytes());
    png[20..24].copy_from_slice(&height.to_be_bytes());
    let mut crc = u32::MAX;
    for &byte in &png[12..29] {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    png[29..33].copy_from_slice(&(!crc).to_be_bytes());
    png
}

fn assert_oversized_picture_refused(s: &mut Session, command: &str, png: &[u8], width: u32, height: u32) {
    let doc = serde_json::to_value(&s.doc).unwrap();
    let sel = s.sel.clone();
    let undo = s.undo_labels();
    let redo = s.redo_label().map(str::to_string);
    let dirty = s.dirty;
    let e = s.run(command, &json!({"data": base64_encode(png), "width": 4})).unwrap_err().to_string();
    assert!(e.contains("too large to display") && e.contains("resize"), "{e}");
    assert!(e.contains(&format!("{width} × {height}")), "the error names the pixel dimensions: {e}");
    assert_eq!(serde_json::to_value(&s.doc).unwrap(), doc, "no text or media is replaced");
    assert_eq!(s.sel, sel);
    assert_eq!(s.undo_labels(), undo);
    assert_eq!(s.redo_label(), redo.as_deref());
    assert_eq!(s.dirty, dirty);
}

/// Checking the boundary allocates no large pixel buffers. RGB/RGBA8 needs eight bytes per
/// pixel at peak, while RGBA16 needs twelve; either pixmap side must also fit `u16` (#5637).
#[test]
fn picture_size_preflight_keeps_displayable_boundary_sizes() {
    for (width, height, sixteen_bit, fits) in [
        (8192, 8192, false, true),
        (8193, 8193, false, false),
        (6688, 6688, true, true),
        (6689, 6689, true, false),
        (65535, 1, false, true),
        (1, 65535, false, true),
        (65536, 1, false, false),
        (1, 65536, false, false),
    ] {
        let png = png_with_declared_size(width, height, sixteen_bit);
        let p = wordcraft_geom::picture::probe(&png).unwrap();
        assert_eq!(check_picture_size(&p).is_ok(), fits, "{width} × {height}, sixteen_bit: {sixteen_bit}");
    }
}

/// A progressive JPEG holds its coefficients beside the decoded pixels: a size that fits
/// with the ordinary eight bytes per pixel can still be too large to display (#5637).
#[test]
fn picture_size_preflight_counts_progressive_jpeg_buffers() {
    let mut original = Vec::new();
    image::RgbImage::new(1, 1).write_to(&mut std::io::Cursor::new(&mut original), image::ImageFormat::Jpeg).unwrap();
    for (side, progressive, fits) in [(8000u16, false, true), (8000, true, false), (8333, false, false)] {
        let mut jpeg = original.clone();
        let sof = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        jpeg[sof + 5..sof + 7].copy_from_slice(&side.to_be_bytes());
        jpeg[sof + 7..sof + 9].copy_from_slice(&side.to_be_bytes());
        for component in 0..usize::from(jpeg[sof + 9]) {
            jpeg[sof + 11 + 3 * component] = 0x11; // Three full-resolution components.
        }
        if progressive {
            jpeg[sof + 1] = 0xC2;
            let sos = jpeg.windows(2).position(|m| m == [0xFF, 0xDA]).unwrap();
            let components = usize::from(jpeg[sos + 4]);
            jpeg[sos + 6 + 2 * components] = 0; // A progressive DC-only first scan.
        }
        let p = wordcraft_geom::picture::probe(&jpeg).unwrap();
        assert_eq!(check_picture_size(&p).is_ok(), fits, "{side} × {side}, progressive: {progressive}");
        if !fits {
            let mut s = Session::new(wordcraft_doc::Document::new());
            assert_oversized_picture_refused(&mut s, "insert.picture", &jpeg, u32::from(side), u32::from(side));
        }
    }
}

/// #5637: shrinking a picture's display width cannot shrink its decode peak. Refuse before
/// replacing selected text or adding media, in the body and in a header alike.
#[test]
fn oversized_pictures_are_refused_before_insertion() {
    for header in [false, true] {
        let mut s = Session::new(wordcraft_doc::Document::new());
        if header {
            s.run("insert.editHeader", &json!({})).unwrap();
        }
        s.run("text.insert", &json!({"text": "Keep this text"})).unwrap();
        s.run("select.text", &json!({"text": "this text"})).unwrap();
        s.run("format.bold", &json!({})).unwrap();
        s.run("edit.undo", &json!({})).unwrap();
        s.dirty = false;
        for (width, height, sixteen_bit) in [(8333, 8333, false), (7000, 7000, true), (65536, 1, false), (1, 65536, false)] {
            let png = png_with_declared_size(width, height, sixteen_bit);
            let p = wordcraft_geom::picture::probe(&png).unwrap();
            assert_eq!((p.width, p.height), (width, height), "the header is readable");
            assert_oversized_picture_refused(&mut s, "insert.picture", &png, width, height);
        }
    }
}

/// Change Picture must apply the same limits as insertion, leaving the old picture and redo
/// history intact when a replacement cannot be displayed (#5637).
#[test]
fn oversized_picture_replacements_keep_the_original() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    let small = png_with_declared_size(1, 1, false);
    s.run("insert.picture", &json!({"data": base64_encode(&small)})).unwrap();
    s.run("picture.crop", &json!({"left": 0.1})).unwrap();
    s.run("edit.undo", &json!({})).unwrap();
    s.dirty = false;
    for (width, height, sixteen_bit) in [(8333, 8333, false), (7000, 7000, true), (65536, 1, false), (1, 65536, false)] {
        let png = png_with_declared_size(width, height, sixteen_bit);
        assert_oversized_picture_refused(&mut s, "picture.change", &png, width, height);
    }
    s.run("edit.redo", &json!({})).unwrap();
    assert_eq!(s.doc.media.len(), 1, "the original image remains the only media");
    assert!(s.doc.media.values().any(|bytes| bytes.as_slice() == small));
}

/// Closing the header or footer (Esc, the ribbon) puts the caret back where it was in the
/// body, not on page 1 (#3331).
#[test]
fn close_header_returns_to_the_body_selection() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("text.insert", &json!({"text": "One"})).unwrap();
    s.run("insert.pageBreak", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Two words here"})).unwrap();
    s.run("select.text", &json!({"text": "words"})).unwrap();
    let before = s.sel.clone();
    // A header written to stays.
    s.run("insert.editHeader", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Head"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.sel, before);
    // An empty one made by a double-click on page 2 is taken away again.
    s.run("insert.editFooter", &json!({"page": 1})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.sel, before);
    assert_eq!(s.doc.last_section.footers, Default::default());
}

/// #960: editing the header of a page that has none creates the one that page shows (first
/// page, even page or default); typing goes into it, and closing an unwritten one takes it
/// away again so the saved file stays as it was.
#[test]
fn edit_header_on_a_page_creates_its_slot() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("text.insert", &json!({"text": "One"})).unwrap();
    s.run("insert.pageBreak", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Two"})).unwrap();
    assert_eq!(s.layout().pages.len(), 2);
    // Plain document: the default header, then closing it unwritten leaves no header.
    let r = s.run("insert.editHeader", &json!({"page": 1})).unwrap();
    let id = r["story"].as_u64().unwrap() as u32;
    assert_eq!(s.sel.focus.story, StoryRef::Part(id));
    assert_eq!(s.doc.last_section.headers.default, Some(id));
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.doc.last_section.headers, Default::default());
    assert!(!s.doc.parts.contains_key(&id));
    let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    assert!(back.parts.values().all(|p| !matches!(p.kind, PartKind::Header | PartKind::Footer)), "no empty header saved");
    // Written footer stays.
    let r = s.run("insert.editFooter", &json!({"page": 0})).unwrap();
    let foot = r["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Foot"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.doc.last_section.footers.default, Some(foot));
    assert_eq!(s.layout().pages[1].footer_story, Some(foot));
    // Different first page: page 0's header is the first-page one, page 1's the default.
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    let first = s.run("insert.editHeader", &json!({"page": 0})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Cover"})).unwrap();
    assert_eq!(s.doc.last_section.headers.first, Some(first));
    assert_eq!(s.doc.last_section.headers.default, None);
    // Odd & even: page 1 (page number 2) gets the even header.
    s.run("layout.differentOddEven", &json!({"value": true})).unwrap();
    let even = s.run("insert.editHeader", &json!({"page": 1})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Even"})).unwrap();
    assert_eq!(s.doc.last_section.headers.even, Some(even));
    // A page that shows a header edits that one; a junk page is an error, not a panic.
    assert_eq!(s.run("insert.editHeader", &json!({"page": 0})).unwrap()["story"].as_u64(), Some(first as u64));
    assert!(s.run("insert.editHeader", &json!({"page": 99})).is_err());
    assert!(s.run("insert.editHeader", &json!({"page": u64::MAX})).is_err());
}

/// #2826: with Different First Page on, Insert › Header and Edit Header with the caret on
/// page 1 give page 1 its own header; page 2 keeps the default one.
#[test]
fn different_first_page_header_is_reachable_from_page_one() {
    let mut s = two_pages();
    s.run("insert.header", &json!({"text": "Head"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    let head = s.doc.last_section.headers.default.unwrap();
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    assert_eq!(s.layout().pages[0].header_story, None, "page 1 shows the empty first-page header");
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    let first = s.run("insert.header", &json!({"preset": "title"})).unwrap()["story"].as_u64().unwrap() as u32;
    assert_ne!(first, head);
    assert_eq!(s.doc.last_section.headers.first, Some(first));
    let pages = s.layout().pages.clone();
    assert_eq!((pages[0].header_story, pages[1].header_story), (Some(first), Some(head)));
    // Edit Footer from page 1 (no page given): page 1's own footer, not the default.
    s.run("insert.closeHeader", &json!({})).unwrap();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    let foot = s.run("insert.editFooter", &json!({})).unwrap()["story"].as_u64().unwrap() as u32;
    assert_eq!((s.doc.last_section.footers.first, s.doc.last_section.footers.default), (Some(foot), None));
}

#[test]
fn removing_a_first_page_header_or_footer_keeps_the_default() {
    let mut s = two_pages();
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    for (cmd, page, text) in [
        ("insert.editHeader", 0, "Cover header"),
        ("insert.editHeader", 1, "Default header"),
        ("insert.editFooter", 0, "Cover footer"),
        ("insert.editFooter", 1, "Default footer"),
    ] {
        s.run(cmd, &json!({"page": page})).unwrap();
        s.run("text.insert", &json!({"text": text})).unwrap();
        s.run("insert.closeHeader", &json!({})).unwrap();
    }
    let page_stories = |s: &mut Session| {
        let pages = &s.layout().pages;
        assert_eq!(pages.len(), 2);
        [(pages[0].header_story, pages[0].footer_story), (pages[1].header_story, pages[1].footer_story)]
    };
    let [first, default] = page_stories(&mut s);
    assert!(first.0.is_some() && first.1.is_some());
    assert!(default.0.is_some() && default.1.is_some());
    assert_ne!(first, default);

    s.run("insert.editHeader", &json!({"page": 0})).unwrap();
    s.run("insert.removeHeader", &json!({})).unwrap();
    assert_eq!(page_stories(&mut s), [(None, first.1), default]);
    assert_eq!(s.sel.focus.story, StoryRef::Body);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(page_stories(&mut s), [first, default]);
    s.run("insert.closeHeader", &json!({})).unwrap();

    s.run("insert.editFooter", &json!({"page": 0})).unwrap();
    s.run("insert.removeFooter", &json!({})).unwrap();
    assert_eq!(page_stories(&mut s), [(first.0, None), default]);
    assert_eq!(s.sel.focus.story, StoryRef::Body);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(page_stories(&mut s), [first, default]);
}

#[test]
fn refused_first_page_removal_keeps_the_selection_for_close_header_and_footer() {
    let mut s = two_pages();
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    for (edit, text) in [("insert.editHeader", "Cover header"), ("insert.editFooter", "Cover footer")] {
        s.run(edit, &json!({"page": 0})).unwrap();
        s.run("text.insert", &json!({"text": text})).unwrap();
        s.run("insert.closeHeader", &json!({})).unwrap();
    }
    s.run("select.text", &json!({"text": "Two"})).unwrap();
    s.run("review.restrict", &json!({"exception": "add"})).unwrap();
    s.run("review.restrict", &json!({"mode": "readOnly"})).unwrap();
    let body_selection = s.sel.clone();
    assert_eq!(s.selected_text(), "Two");
    let before = s.doc.clone();

    for (edit, remove) in [("insert.editHeader", "insert.removeHeader"), ("insert.editFooter", "insert.removeFooter")] {
        s.run(edit, &json!({"page": 0})).unwrap();
        let editing = s.sel.clone();
        assert!(s.in_header_footer());
        let error = s.run(remove, &json!({})).unwrap_err().to_string();
        assert!(error.contains("only the editable regions"), "{error}");
        assert_eq!(s.doc, before);
        assert_eq!(s.sel, editing, "the refusal leaves the editor in the first-page story");

        s.run("insert.closeHeader", &json!({})).unwrap();
        assert_eq!(s.sel, body_selection, "explicit Close returns to the saved selection after {remove}");
    }
}

#[test]
fn removing_an_inherited_first_page_header_keeps_the_previous_section() {
    let mut s = two_pages();
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    let first = s.run("insert.editHeader", &json!({"page": 0})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Cover header"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("text.insert", &json!({"text": "Section two"})).unwrap();
    s.run("layout.differentFirstPage", &json!({"value": true})).unwrap();
    // Start with a linked first-page slot in the later section.
    s.doc.last_section.headers.first = None;
    s.touch();
    let page = s.layout().pages.iter().position(|page| page.section == 1).unwrap();
    assert_eq!(s.layout().pages[page].header_story, Some(first));
    s.run("insert.editHeader", &json!({"page": page})).unwrap();
    s.run("insert.removeHeader", &json!({})).unwrap();
    let blank = s.doc.last_section.headers.first.unwrap();
    assert_ne!(blank, first);
    assert_eq!(s.layout().pages[0].header_story, Some(first));
    assert_eq!(s.layout().pages[page].header_story, Some(blank));
    assert!(s.doc.para(StoryRef::Part(blank), &Path(vec![0])).unwrap().text.is_empty());

    let saved = wordcraft_docx::write(&s.doc).unwrap();
    let mut reopened = Session::new(wordcraft_docx::read(&saved).unwrap());
    let reopened_layout = reopened.layout();
    let cover = reopened_layout.pages[0].header_story.unwrap();
    let blank = reopened_layout.pages.iter().find(|page| page.section == 1).unwrap().header_story.unwrap();
    assert_eq!(reopened.doc.para(StoryRef::Part(cover), &Path(vec![0])).unwrap().text.as_str(), "Cover header");
    assert!(reopened.doc.para(StoryRef::Part(blank), &Path(vec![0])).unwrap().text.is_empty());
}

fn two_pages() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("text.insert", &json!({"text": "One"})).unwrap();
    s.run("insert.pageBreak", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Two"})).unwrap();
    s
}

fn headers(s: &Session) -> usize {
    s.doc.parts.values().filter(|p| matches!(p.kind, PartKind::Header | PartKind::Footer)).count()
}

/// #960 review: making a header is an edit — a read-only document refuses it (an existing
/// header can still be gone into), and Undo takes a made one away again.
#[test]
fn creating_a_header_is_an_undoable_protected_edit() {
    let mut s = two_pages();
    s.doc.settings.protection = Some("readOnly".into());
    assert!(s.run("insert.editHeader", &json!({"page": 0})).is_err(), "read only: no new header");
    assert!(s.run("insert.editFooter", &json!({})).is_err(), "read only: no new footer");
    assert_eq!(headers(&s), 0);
    s.doc.settings.protection = None;
    let id = s.run("insert.editHeader", &json!({"page": 1})).unwrap()["story"].as_u64().unwrap() as u32;
    assert!(s.doc.parts.contains_key(&id));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(headers(&s), 0, "undo takes the new header away");
    assert_eq!(s.doc.last_section.headers, Default::default());
    // Going into one that is there is no edit: allowed read-only, and no undo step.
    let id = s.run("insert.editHeader", &json!({"page": 0})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Head"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    let steps = s.undo_labels().len();
    s.doc.settings.protection = Some("readOnly".into());
    assert_eq!(s.run("insert.editHeader", &json!({"page": 1})).unwrap()["story"].as_u64(), Some(id as u64));
    assert_eq!(s.undo_labels().len(), steps);
}

/// #960 review: a new header still empty isn't saved, even while it is open; and one an Undo
/// brings back after closing is taken away on the next close.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_empty_new_header_is_never_saved() {
    let dir = std::env::temp_dir().join(format!("wordcraft-hf960-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("x.docx");
    let mut s = two_pages();
    s.run("insert.editHeader", &json!({"page": 0})).unwrap();
    s.run("file.save", &json!({"path": path.to_string_lossy()})).unwrap();
    let back = wordcraft_docx::read(&std::fs::read(&path).unwrap()).unwrap();
    assert!(back.parts.values().all(|p| p.kind != PartKind::Header), "no empty header saved");
    assert_eq!(headers(&s), 1, "still open for typing");
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(headers(&s), 0);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(headers(&s), 1, "undo brings it back");
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(headers(&s), 0, "and the next close takes it away again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #960 review: with no header anywhere, one made on a later section's page goes in the first
/// section, linked through to the later ones (Word's "Link to Previous" default); with Odd &
/// Even on and only a default header, an even page shows none and editing it makes an even one.
#[test]
fn new_header_links_to_previous_and_even_pages_edit_what_they_show() {
    let mut s = two_pages();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("text.insert", &json!({"text": "Three"})).unwrap();
    let pages = s.layout().pages.len();
    assert!(pages >= 3 && s.layout().pages[pages - 1].section == 1, "a second section");
    let id = s.run("insert.editHeader", &json!({"page": pages - 1})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "All"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert!(s.layout().pages.iter().all(|p| p.header_story == Some(id)), "every page shows it");
    assert_eq!(s.doc.sections()[0].1.headers.default, Some(id));
    s.run("layout.differentOddEven", &json!({"value": true})).unwrap();
    // An even page with no even header shows none, as in Word; editing it makes the even one.
    assert_eq!(s.layout().pages[1].header_story, None);
    let even = s.run("insert.editHeader", &json!({"page": 1})).unwrap()["story"].as_u64().unwrap() as u32;
    assert_ne!(even, id);
    assert_eq!(s.doc.sections()[0].1.headers.even, Some(even), "an even header made");
}

/// "Go see Kiln now" with "Kiln" linked to `old`, its "ln" bold, and the caret in it.
fn linked_kiln() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Go see Kiln now"));
    s.run("select.text", &json!({"text": "Kiln"})).unwrap();
    s.run("insert.link", &json!({"url": "https://old.example"})).unwrap();
    s.run("select.text", &json!({"text": "ln"})).unwrap();
    s.run("format.bold", &json!({})).unwrap();
    let at = Pos { off: 8, ..s.sel.focus.clone() };
    s.sel = Selection::caret(at);
    s
}

/// (text, link, bold) of each run of the first paragraph.
fn link_runs(s: &Session) -> Vec<(String, Option<String>, bool)> {
    let p = s.doc.body.first().and_then(|b| b.as_para()).unwrap();
    p.run_ranges().map(|(r, c)| (p.text[r].to_string(), c.link.clone(), c.bold == Some(true))).collect()
}

/// #4974: the whole link moves to the new address, its formatting stays.
#[test]
fn edit_link_retargets_all_of_the_link() {
    let mut s = linked_kiln();
    let found = crate::cmd::insert::link_at_selection(&s).unwrap();
    assert_eq!((found.url.as_str(), found.text.as_str()), ("https://old.example", "Kiln"));
    s.run("insert.editLink", &json!({"url": "https://new.example", "text": "Kiln"})).unwrap();
    let new = Some("https://new.example".to_string());
    let runs = link_runs(&s);
    assert_eq!(runs[1], ("Ki".to_string(), new.clone(), false));
    assert_eq!(runs[2], ("ln".to_string(), new, true));
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Go see Kiln now");
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(link_runs(&s)[1].1.as_deref(), Some("https://old.example"));
}

#[test]
fn edit_link_retypes_the_text_and_typing_after_it_is_plain() {
    let mut s = linked_kiln();
    s.run("insert.editLink", &json!({"url": "https://new.example", "text": "Oven"})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Go see Oven now");
    assert_eq!(link_runs(&s)[1].1.as_deref(), Some("https://new.example"));
    assert_eq!(s.doc.body[0].as_para().unwrap().props_of_char(7).style.as_deref(), Some("Hyperlink"));
    s.run("text.insert", &json!({"text": "!"})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Go see Oven! now");
    assert_eq!(s.doc.body[0].as_para().unwrap().props_of_char(11).link, None);
}

#[test]
fn edit_link_with_empty_text_shows_the_target() {
    let mut s = linked_kiln();
    s.run("insert.editLink", &json!({"url": "https://new.example", "text": ""})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Go see https://new.example now");
}

#[test]
fn edit_link_tracks_a_retyped_text() {
    let mut s = linked_kiln();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("insert.editLink", &json!({"url": "https://new.example", "text": "Oven"})).unwrap();
    assert!(s.doc.plain_text(StoryRef::Body).contains("Oven"));
    assert!(s.doc.plain_text(StoryRef::Body).contains("Kiln"), "the old text stays as a deletion");
    let p = s.doc.body[0].as_para().unwrap();
    let off = p.text.find("Oven").unwrap();
    assert_eq!(p.props_of_char(off).link.as_deref(), Some("https://new.example"));
}

#[test]
fn a_caret_or_selection_finds_a_link_only_inside_it() {
    let mut s = linked_kiln();
    let para = s.sel.focus.clone();
    let at = |off: usize| Pos { off, ..para.clone() };
    for (from, to, on) in [(7, 7, true), (11, 11, true), (9, 11, true), (6, 6, false), (12, 12, false), (5, 9, false), (9, 13, false)] {
        s.sel = Selection { anchor: at(from), focus: at(to) };
        assert_eq!(crate::cmd::insert::link_at_selection(&s).is_some(), on, "{from}..{to}");
    }
    s.sel = Selection::caret(at(2));
    assert!(s.run("insert.editLink", &json!({"url": "https://new.example"})).is_err());
}

#[test]
fn a_link_next_to_another_stays_apart() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("OneTwo"));
    for (text, url) in [("One", "https://one.example"), ("Two", "https://two.example")] {
        s.run("select.text", &json!({"text": text})).unwrap();
        s.run("insert.link", &json!({"url": url})).unwrap();
    }
    s.sel = Selection::caret(Pos { off: 1, ..s.sel.focus.clone() });
    s.run("insert.editLink", &json!({"url": "https://new.example"})).unwrap();
    let links: Vec<_> = link_runs(&s).into_iter().map(|r| r.1.unwrap()).collect();
    assert_eq!(links, ["https://new.example", "https://two.example"]);
}

#[test]
fn edit_link_refuses_text_it_cannot_put_in_one_line() {
    let mut s = linked_kiln();
    for text in ["two\nlines", "two\rlines", "\u{FFFC}"] {
        assert!(s.run("insert.editLink", &json!({"url": "https://new.example", "text": text})).is_err(), "{text:?}");
    }
    assert!(s.run("insert.editLink", &json!({"url": ""})).is_err());
    assert!(s.run("insert.editLink", &json!({})).is_err());
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Go see Kiln now");
}

/// A link around a field: the address can change, but its text can't be retyped.
#[test]
fn a_link_holding_an_object_keeps_its_text() {
    let mut s = linked_kiln();
    s.run("insert.field", &json!({"instr": "PAGE", "result": "1"})).unwrap();
    let found = crate::cmd::insert::link_at_selection(&s).unwrap();
    assert!(found.has_objects && !found.text.contains('\u{FFFC}'));
    assert!(s.run("insert.editLink", &json!({"url": "https://new.example", "text": "Oven"})).is_err());
    s.run("insert.editLink", &json!({"url": "https://new.example"})).unwrap();
    assert_eq!(crate::cmd::insert::link_at_selection(&s).unwrap().url, "https://new.example");
}

/// Insert › Footer › Page Number while a later section's page shows the first section's footer
/// (the "Link to Previous" default) writes into that footer, the one in front of the person; it
/// does not make a second one for the page's own section and leave theirs untouched.
#[test]
fn a_page_number_goes_into_the_footer_the_page_shows() {
    let mut s = two_pages();
    s.run("insert.footer", &json!({"text": "Foot"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    let foot = s.doc.sections()[0].1.footers.default.expect("a footer");
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("text.insert", &json!({"text": "Three"})).unwrap();
    let last = s.layout().pages.len() - 1;
    assert_eq!(s.layout().pages[last].section, 1, "a second section");
    // A file saved this way links the section: it names no footer and shows the first one's.
    s.doc.section_mut(crate::cmd::page::section_block(&s, 1)).footers = Default::default();
    assert_eq!(s.layout().pages[last].footer_story, Some(foot), "it shows the first section's footer");
    // A double-click there edits that footer, and the page number goes into it.
    assert_eq!(s.run("insert.editFooter", &json!({"page": last})).unwrap()["story"].as_u64(), Some(foot as u64));
    let parts = s.doc.parts.len();
    let r = s.run("insert.footer", &json!({"preset": "pageNumber"})).unwrap();
    assert_eq!(r["story"].as_u64(), Some(foot as u64), "the footer being edited");
    assert_eq!(s.doc.parts.len(), parts, "no second footer");
    assert_eq!(s.doc.sections()[1].1.footers.default, None, "the second section still links to the first one's");
    let has_page = s.doc.story(StoryRef::Part(foot)).is_some_and(|blocks| {
        blocks
            .iter()
            .any(|b| matches!(&**b, Block::Para(p) if p.objects.iter().any(|o| matches!(o, InlineObject::Field { instr, .. } if instr == "PAGE"))))
    });
    assert!(has_page, "the page number went into the footer");
}

#[test]
fn inserting_header_or_footer_sets_page_hint_to_the_body_page() {
    let mut s = two_pages();
    s.run("select.text", &json!({"text": "Two"})).unwrap();
    assert_eq!(s.layout().page_of(&s.sel.focus), Some(1));
    s.run("insert.header", &json!({"text": "Head"})).unwrap();
    assert_eq!(s.page_hint, 1, "page_hint updated to page 2 when inserting header");
}

/// Edit Header from the body on a later section's page makes the header in the first section,
/// linked through to every page, as on main: the caret's page selects the page, not the section.
#[test]
fn edit_header_from_the_body_links_to_previous_sections() {
    let mut s = two_pages();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("text.insert", &json!({"text": "Three"})).unwrap();
    let pages = s.layout().pages.len();
    assert!(pages >= 3 && s.layout().pages[pages - 1].section == 1, "a second section");
    s.sel = Selection::caret(s.doc.end_of(StoryRef::Body));
    let id = s.run("insert.editHeader", &json!({})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("text.insert", &json!({"text": "Draft"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert!(s.layout().pages.iter().all(|p| p.header_story == Some(id)), "every page shows it");
    assert_eq!(s.doc.sections()[0].1.headers.default, Some(id), "made in the first section");
    assert_eq!(s.doc.sections()[1].1.headers.default, None, "the later section inherits it");
}

#[test]
fn base64_round_trip() {
    let data = b"hello world!?";
    assert_eq!(base64_decode(&base64_encode(data)).unwrap(), data);
    assert!(base64_decode("!!!").is_none());
}

/// Every bookmark mark in the body, in order: (paragraph, start or end, name).
fn bookmark_marks(s: &Session) -> Vec<(usize, bool, String)> {
    let mut out = Vec::new();
    for (i, path) in s.doc.para_paths(StoryRef::Body).iter().enumerate() {
        let p = s.doc.para(StoryRef::Body, path).unwrap();
        for off in p.object_offsets() {
            match p.object_at(off) {
                Some(InlineObject::BookmarkStart { name }) => out.push((i, true, name.clone())),
                Some(InlineObject::BookmarkEnd { name }) => out.push((i, false, name.clone())),
                _ => {}
            }
        }
    }
    out
}

/// Insert › Bookmark › Delete (#1236): a bookmark across two paragraphs loses both its marks,
/// the text and the selection stay where they were, and one undo brings it back. Go To
/// selects the bookmark's text, as in Word.
#[test]
fn deleting_a_bookmark_removes_its_start_and_end() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Alpha beta\ngamma delta"));
    s.sel = Selection { anchor: Pos::body(0, 6), focus: Pos::body(1, 5) };
    s.run("insert.bookmark", &json!({"name": "Across"})).unwrap();
    assert_eq!(bookmark_marks(&s), vec![(0, true, "Across".into()), (1, false, "Across".into())]);
    s.run("edit.goto", &json!({"bookmark": "Across"})).unwrap();
    let picked = s.selected_text();
    assert!(picked.starts_with("beta") && picked.ends_with("gamma"), "{picked:?}");
    s.run("select.text", &json!({"text": "delta"})).unwrap();
    s.run("insert.deleteBookmark", &json!({"name": "Across"})).unwrap();
    assert!(bookmark_marks(&s).is_empty(), "{:?}", bookmark_marks(&s));
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha beta\ngamma delta");
    assert_eq!(s.selected_text(), "delta", "the selection stays on its text");
    assert!(s.run("insert.deleteBookmark", &json!({"name": "Across"})).is_err(), "gone");
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(bookmark_marks(&s).len(), 2, "one undo step");
}

/// Adding a bookmark under a name in use moves it, and the old end goes too — it was only
/// looked for in the start's paragraph, so a bookmark across paragraphs left a stray end.
#[test]
fn adding_a_bookmark_again_moves_all_of_it() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Alpha beta\ngamma delta"));
    s.sel = Selection { anchor: Pos::body(0, 6), focus: Pos::body(1, 5) };
    s.run("insert.bookmark", &json!({"name": "Spot"})).unwrap();
    s.run("select.text", &json!({"text": "delta"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "Spot"})).unwrap();
    assert_eq!(bookmark_marks(&s), vec![(1, true, "Spot".into()), (1, false, "Spot".into())]);
    assert_eq!(crate::cmd::references::bookmark_text(&s.doc, "Spot").as_deref(), Some("delta"));
}

/// Insert › Bookmark offers the visible bookmark added last; a refused name or a hidden one
/// leaves the recorded name alone.
#[test]
fn a_refused_bookmark_name_keeps_the_last_added() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Alpha beta gamma"));
    assert_eq!(s.last_bookmark, None);
    s.run("select.text", &json!({"text": "beta"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "Kept"})).unwrap();
    assert_eq!(s.last_bookmark.as_deref(), Some("Kept"));
    s.run("select.text", &json!({"text": "gamma"})).unwrap();
    assert!(s.run("insert.bookmark", &json!({"name": "1bad"})).is_err());
    assert_eq!(s.last_bookmark.as_deref(), Some("Kept"), "a refused name changes nothing");
    s.run("insert.bookmark", &json!({"name": "_Hidden"})).unwrap();
    assert_eq!(s.last_bookmark.as_deref(), Some("Kept"), "hidden names are never offered");
}

/// #3491: Bookmark names are validated by Unicode character count and character classes.
#[test]
fn bookmark_name_validation_rules() {
    // Valid names:
    assert!(bookmark_name_ok("Mark1"));
    assert!(bookmark_name_ok("A"));
    assert!(bookmark_name_ok("Alpha_Beta_123"));
    // Valid leading underscore (Word hidden bookmarks, e.g. _Toc, _Ref, _Hidden):
    assert!(bookmark_name_ok("_Hidden"));
    assert!(bookmark_name_ok("_foo"));
    // Valid 27-character Unicode Cyrillic name (51 UTF-8 bytes):
    assert!(bookmark_name_ok("быстрый_доступ_к_документам"));
    // Valid 40-character name:
    let exactly_40 = "a".repeat(40);
    assert!(bookmark_name_ok(&exactly_40));
    let exactly_40_unicode = "я".repeat(40);
    assert!(bookmark_name_ok(&exactly_40_unicode));

    // Invalid: empty
    assert!(!bookmark_name_ok(""));
    // Invalid: leading digit
    assert!(!bookmark_name_ok("1mark"));
    // Invalid: symbols / punctuation
    assert!(!bookmark_name_ok("a&b"));
    assert!(!bookmark_name_ok("a!b"));
    assert!(!bookmark_name_ok("a-b"));
    assert!(!bookmark_name_ok("a.b"));
    assert!(!bookmark_name_ok("foo bar"));
    // Invalid: more than 40 characters
    assert!(!bookmark_name_ok(&"a".repeat(41)));
    assert!(!bookmark_name_ok(&"я".repeat(41)));

    // Verification through `insert.bookmark` command
    let mut s = Session::new(wordcraft_doc::Document::from_text("Test content"));
    assert!(s.run("insert.bookmark", &json!({"name": "быстрый_доступ_к_документам"})).is_ok());
    assert!(s.run("insert.bookmark", &json!({"name": "_Hidden"})).is_ok());
    assert!(s.run("insert.bookmark", &json!({"name": "1mark"})).is_err());
    assert!(s.run("insert.bookmark", &json!({"name": "a&b"})).is_err());
    assert!(s.run("insert.bookmark", &json!({"name": "a!b"})).is_err());
}

/// Insert › Symbol with a font: only the symbol takes it, the caret's font carries on after.
#[test]
fn a_mixed_symbol_string_keeps_symbols_and_text_apart() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("a"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.symbol", &json!({"char": "\u{F041}A", "font": "My Custom Font"})).unwrap();
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert_eq!(p.props_of_char(1).sym_font.as_deref(), Some("My Custom Font"), "the private-use glyph");
    assert_eq!(p.props_of_char(4).sym_font, None, "the plain letter");
    assert_eq!(p.props_of_char(4).font.as_deref(), Some("My Custom Font"));
}

#[test]
fn an_astral_symbol_stays_text_in_its_font() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("a"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.symbol", &json!({"char": "\u{1F600}", "font": "Wingdings"})).unwrap();
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert_eq!(p.props_of_char(1).sym_font, None, "w:sym can't hold it");
    assert_eq!(p.props_of_char(1).font.as_deref(), Some("Wingdings"));
}

#[test]
fn symbol_takes_its_own_font() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("ab"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.symbol", &json!({"char": "\u{2665}", "font": "DejaVu Sans"})).unwrap();
    s.run("text.insert", &json!({"text": "c"})).unwrap();
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert_eq!(p.text, "ab\u{2665}c");
    assert_eq!(p.props_of_char(2).font.as_deref(), Some("DejaVu Sans"), "the symbol");
    assert_eq!(p.props_of_char(5).font, None, "typing after it (byte offsets)");
    assert!(s.run("insert.symbol", &json!({"char": ""})).is_err());
}

#[test]
fn date_pictures_keep_quoted_text() {
    // Text in single quotes is shown as it is (Word's date-time picture); two quotes are one.
    assert_eq!(format_date_parts("H' o''clock'", 2026, 10, 21, (8, 0, 0), 0), "8 o'clock");
    assert_eq!(format_date_parts("'Day' d 'at' h", 2026, 10, 21, (17, 0, 0), 0), "Day 21 at 5");
    // An unclosed quote runs to the end.
    assert_eq!(format_date_parts("yyyy 'and so", 2026, 10, 21, (0, 0, 0), 0), "2026 and so");
    // Two quotes outside quoted text are one too (an apostrophe), not an empty quoted text.
    assert_eq!(format_date_parts("yyyy '' MM", 2026, 10, 21, (0, 0, 0), 0), "2026 ' 10");
    assert_eq!(format_date_parts("d''MM", 2026, 10, 21, (0, 0, 0), 0), "21'10");
}

#[test]
fn date_pictures() {
    // Word accepts either case for the day and year instructions.
    assert_eq!(format_date_parts("MM/DD/YYYY", 2026, 10, 21, (17, 27, 3), 0), "10/21/2026");
    assert_eq!(format_date_parts("D MMMM YYYY", 2026, 10, 21, (17, 27, 3), 0), "21 October 2026");
    // Both 12-hour instructions pad a single-digit hour; only the 12-hour one wraps at noon.
    assert_eq!(format_date_parts("hh:mm", 2026, 10, 21, (17, 27, 3), 0), "05:27");
    assert_eq!(format_date_parts("h:mm", 2026, 10, 21, (17, 27, 3), 0), "5:27");
    assert_eq!(format_date_parts("HH:mm", 2026, 10, 21, (5, 7, 3), 0), "05:07");
    let d = format_date("yyyy-MM-dd");
    assert_eq!(d.len(), 10);
    assert!(format_date("MMMM d, yyyy").contains(", "));
    let t = format_date("h:mm:ss am/pm");
    assert!(t.ends_with(" AM") || t.ends_with(" PM"), "{t}");
    assert_eq!(t.matches(':').count(), 2, "{t}");
    use super::super::references::date_picture;
    assert_eq!(date_picture(r#"DATE \@ "MMMM d, yyyy" \* MERGEFORMAT"#).as_deref(), Some("MMMM d, yyyy"));
    assert_eq!(date_picture(r#"TIME \@ HH:mm"#).as_deref(), Some("HH:mm"));
    assert_eq!(date_picture("DATE"), None);

    // #3488: Quoted literals and bare 'a'
    use super::format_date_parts;
    assert_eq!(format_date_parts("yyyy 'Q'", 2026, 10, 21, (14, 30, 0), 0), "2026 Q");
    assert_eq!(format_date_parts("yyyy 'at' h:mm", 2026, 10, 21, (9, 5, 0), 0), "2026 at 9:05");
    assert_eq!(format_date_parts("yyyy 'O''clock'", 2026, 10, 21, (14, 30, 0), 0), "2026 O'clock");
    assert_eq!(format_date_parts("yyyy a", 2026, 10, 21, (14, 30, 0), 0), "2026 a");
    assert_eq!(format_date_parts("hh:mm", 2026, 10, 21, (9, 5, 0), 0), "09:05");
    assert_eq!(format_date_parts("h:mm", 2026, 10, 21, (9, 5, 0), 0), "9:05");
}

/// #1707: Insert ▸ Date & Time and DATE/TIME fields use the local civil date, time and
/// weekday, not UTC's.
#[test]
fn format_date_uses_the_local_offset() {
    // Noon on Saturday 31 October in New Zealand (UTC+13) is 2026-10-30T23:00:00Z.
    assert_eq!(format_date_at("dddd, MMMM d, yyyy h:mm am/pm", 1_793_401_200, 13 * 3600), "Saturday, October 31, 2026 12:00 PM");
    assert_eq!(format_date_at("M/d/yyyy H:mm", 1_793_498_400, -5 * 3600), "10/31/2026 21:00");
    assert_eq!(format_date_at("M/d/yyyy H:mm", 1_793_401_200, 0), "10/30/2026 23:00");
}

#[test]
fn local_civil_date_follows_the_utc_offset() {
    let pic = "dddd d MMMM yyyy HH:mm";
    let show = |unix: u64, off: i64| {
        let (y, m, d, hms, days) = crate::cmd::local_civil(unix, off);
        format_date_parts(pic, y, m as usize, d, hms, days)
    };
    // 2026-10-30T23:00:00Z in New Zealand (UTC+13) is Saturday 31 October, noon.
    assert_eq!(show(1_793_401_200, 13 * 3600), "Saturday 31 October 2026 12:00");
    // 2026-11-01T02:00:00Z at UTC-5 is still Saturday 31 October, 21:00.
    assert_eq!(show(1_793_498_400, -5 * 3600), "Saturday 31 October 2026 21:00");
    // Offset 0 is UTC.
    assert_eq!(show(1_793_401_200, 0), "Friday 30 October 2026 23:00");
    // Near the epoch with a negative offset: the day before 1970, no overflow.
    assert_eq!(show(0, -3600), "Wednesday 31 December 1969 23:00");
    // Hostile values never panic.
    let _ = crate::cmd::local_civil(u64::MAX, i64::MAX);
    let _ = crate::cmd::local_civil(u64::MAX, i64::MIN);
    let _ = crate::cmd::local_civil(0, i64::MIN);
    // The machine's zone is a real offset (within ±26 h) and asking never panics.
    for unix in [0, 1_793_401_200, u64::MAX] {
        assert!(crate::cmd::local_offset_secs(unix).abs() <= 26 * 3600);
    }
}

/// The ScreenTip of every character of the body's first paragraph, with its link.
fn link_tips(s: &Session) -> Vec<(Option<String>, Option<String>)> {
    let para = s.doc.body.first().and_then(|b| b.as_para()).unwrap();
    para.text.char_indices().map(|(i, _)| para.props_of_char(i)).map(|c| (c.link.clone(), c.link_tip.as_deref().map(str::to_string))).collect()
}

fn document_xml(s: &Session) -> String {
    let bytes = wordcraft_docx::write(&s.doc).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    xml
}

/// A session holding only "a link" to example.com with the ScreenTip "More about it", selected.
fn tipped_link() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.link", &json!({"url": "https://example.com", "text": "a link", "screenTip": "More about it"})).unwrap();
    s.run("select.all", &json!({})).unwrap();
    s
}

#[test]
fn insert_link_sets_the_screen_tip() {
    let mut s = tipped_link();
    let tips = link_tips(&s);
    assert_eq!(tips.len(), "a link".len());
    assert!(tips.iter().all(|(l, t)| l.as_deref() == Some("https://example.com") && t.as_deref() == Some("More about it")), "{tips:?}");
    assert!(document_xml(&s).contains(r#"w:tooltip="More about it""#));
    // Insert Hyperlink opened on the link shows its tip.
    assert_eq!(s.run("link.targets", &json!({})).unwrap()["screenTip"], "More about it");
}

#[test]
fn editing_the_address_keeps_the_screen_tip() {
    let mut s = tipped_link();
    s.run("insert.link", &json!({"url": "https://example.org"})).unwrap();
    assert!(link_tips(&s).iter().all(|(l, t)| l.as_deref() == Some("https://example.org") && t.as_deref() == Some("More about it")));
    s.run("insert.link", &json!({"url": "https://example.org", "screenTip": ""})).unwrap();
    assert!(link_tips(&s).iter().all(|(l, t)| l.as_deref() == Some("https://example.org") && t.is_none()));
    assert!(!document_xml(&s).contains("w:tooltip"));
}

#[test]
fn a_screen_tip_over_255_characters_is_refused() {
    let mut s = tipped_link();
    let before = s.doc.clone();
    assert!(s.run("insert.link", &json!({"url": "https://example.com", "screenTip": "a".repeat(256)})).is_err());
    assert_eq!(s.doc, before);
    for bad in [json!("tab\there"), json!(7)] {
        assert!(s.run("insert.link", &json!({"url": "https://example.com", "screenTip": bad})).is_err());
        assert_eq!(s.doc, before);
    }
    s.run("insert.link", &json!({"url": "https://example.com", "screenTip": "a".repeat(255)})).unwrap();
    assert!(link_tips(&s).iter().all(|(_, t)| t.as_deref() == Some("a".repeat(255).as_str())));
}

/// Remove Hyperlink takes the ScreenTip with the link.
#[test]
fn removing_a_link_clears_its_screen_tip() {
    let mut s = tipped_link();
    s.run("insert.removeLink", &json!({})).unwrap();
    assert!(link_tips(&s).iter().all(|(l, t)| l.is_none() && t.is_none()));
}

/// Insert Style Separator (Word's Ctrl+Alt+Enter) splits the paragraph at the caret and hides the
/// first part's mark with `w:specVanish`; the document keeps two paragraphs, a DOCX save keeps
/// the flag, and one Undo takes it all back.
#[test]
fn style_separator_hides_the_mark_in_one_undo_step() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("HeadingBody text"));
    s.sel = Selection::caret(Pos::body(0, 7));
    s.run("insert.styleSeparator", &json!({})).unwrap();
    assert_eq!(s.doc.body.len(), 2);
    let first = s.doc.body[0].as_para().unwrap();
    assert_eq!(first.text, "Heading");
    assert_eq!((first.mark.hidden, first.mark.spec_vanish), (Some(true), Some(true)));
    let second = s.doc.body[1].as_para().unwrap();
    assert_eq!(second.text, "Body text");
    assert_ne!(second.mark.hidden, Some(true));
    assert_eq!(s.sel.focus, Pos::body(1, 0));
    let bytes = crate::io::save_bytes("a.docx", &s.doc).unwrap();
    let back = crate::io::open_bytes("a.docx", &bytes).unwrap();
    let p = back.body[0].as_para().unwrap();
    assert_eq!((p.mark.hidden, p.mark.spec_vanish), (Some(true), Some(true)));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc.body.len(), 1);
    let p = s.doc.body[0].as_para().unwrap();
    assert_eq!(p.text, "HeadingBody text");
    assert_eq!((p.mark.hidden, p.mark.spec_vanish), (None, None));
    // At the end of a paragraph nothing is split: only the mark is hidden.
    s.sel = Selection::caret(Pos::body(0, 16));
    s.run("insert.styleSeparator", &json!({})).unwrap();
    assert_eq!(s.doc.body.len(), 1);
    assert_eq!(s.doc.body[0].as_para().unwrap().mark.hidden, Some(true));
}

/// Close Header and Footer restores the body selection, with or without a page argument.
#[test]
fn close_header_preserves_original_body_selection() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("First paragraph.\nSecond paragraph with more text."));
    // Place caret at offset 7 in the second paragraph.
    s.sel = Selection::caret(Pos::new(StoryRef::Body, Path::top(1), 7));
    let original = s.sel.clone();

    // Edit footer from ribbon without a page argument.
    s.run("insert.editFooter", &json!({})).unwrap();
    assert!(s.in_header_footer());

    // Close header and footer.
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.sel, original, "original body selection was preserved without page argument");

    // Edit footer explicitly specifying the page of the current section.
    s.sel = original.clone();
    s.run("insert.editFooter", &json!({"page": 0})).unwrap();
    assert!(s.in_header_footer());

    // Close header and footer.
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.sel, original, "original body selection was preserved with same-section page argument");
}

/// Entering a header or footer on another section's page leaves the body caret that Close Header
/// and Footer returns to where it was (#3331); the page only picks the section commands act on.
#[test]
fn closing_a_header_on_another_sections_page_returns_to_the_body_caret() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("front\nbody"));
    s.run("select.text", &json!({"text": "front"})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("insert.editFooter", &json!({"page": 0})).unwrap();
    s.run("text.insert", &json!({"text": "Footer on sec 0"})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    // The body caret stays in the first section, page 1 belongs to the second.
    let before = Selection::caret(Pos::new(StoryRef::Body, Path::top(0), 2));
    s.sel = before.clone();
    s.run("insert.editFooter", &json!({"page": 0})).unwrap();
    // A click into the footer on page 1's page, while the footer is open.
    s.run("insert.editFooter", &json!({"page": 1})).unwrap();
    assert!(s.in_header_footer());
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert_eq!(s.sel, before);
}

#[test]
fn shared_base64_preserves_command_payload_bytes() {
    for (plain, encoded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
        assert_eq!(super::objects::base64_encode(plain.as_bytes()), encoded);
    }
    let bytes: Vec<u8> = (0..513).map(|i| (i % 256) as u8).collect();
    for len in 0..=bytes.len() {
        let encoded = super::objects::base64_encode(&bytes[..len]);
        assert_eq!(encoded.len(), len.div_ceil(3) * 4);
        assert!(!encoded.contains(['\r', '\n']));
        assert_eq!(super::objects::base64_decode(&encoded), Some(bytes[..len].to_vec()));
    }
    assert_eq!(super::objects::base64_encode(&[251, 255, 255]), "+///");
    // The existing decoder intentionally accepts URL-safe symbols, whitespace and optional padding.
    assert_eq!(super::objects::base64_decode("-___"), Some(vec![251, 255, 255]));
    assert_eq!(super::objects::base64_decode("Z g\n"), Some(b"f".to_vec()));
    assert_eq!(super::objects::base64_decode("!!!!"), None);
}

/// A footer's paragraph zero belongs to its own story, not section one's body.
#[test]
fn page_number_from_third_section_footer_preserves_earlier_sections() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    for text in ["One", "Two"] {
        s.run("text.insert", &json!({"text": text})).unwrap();
        s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    }
    s.run("text.insert", &json!({"text": "Three"})).unwrap();
    let footer = s.doc.add_part(PartKind::Footer, vec![para_block(Paragraph::new().styled("Footer"))]);
    s.doc.last_section.footers.default = Some(footer);
    let earlier: Vec<_> = s.doc.sections().iter().take(2).map(|(_, sec)| (*sec).clone()).collect();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Part(footer)));
    // A stale page hint must not turn footer paragraph zero into body paragraph zero.
    s.page_hint = 0;
    s.run("insert.pageNumber", &json!({"position": "bottom"})).unwrap();
    assert_eq!(s.doc.last_section.footers.default, Some(footer));
    assert!(
        s.doc
            .para_at(&s.doc.start_of(StoryRef::Part(footer)))
            .unwrap()
            .objects
            .iter()
            .any(|o| matches!(o, InlineObject::Field { instr, .. } if instr == "PAGE"))
    );
    let after: Vec<_> = s.doc.sections().iter().take(2).map(|(_, sec)| (*sec).clone()).collect();
    assert_eq!(after, earlier);
}

mod blank_page_header;

/// #3486: uppercase D and Y in date pictures are days and years, grouped regardless of case.
#[test]
fn date_pictures_take_uppercase_d_and_y() {
    assert_eq!(format_date_parts("YYYY-MM-DD", 2026, 10, 21, (0, 0, 0), 0), "2026-10-21");
    assert_eq!(format_date_parts("D MMMM YYYY", 2026, 10, 21, (0, 0, 0), 0), "21 October 2026");
    assert_eq!(format_date_parts("DD/MM/YY", 2026, 10, 21, (0, 0, 0), 0), "21/10/26");
    assert_eq!(format_date_parts("Yyyy-MM-Dd", 2026, 10, 7, (0, 0, 0), 0), "2026-10-07");
    assert_eq!(format_date_parts("DDDD", 2026, 10, 22, (0, 0, 0), 0), "Thursday");
    assert_eq!(format_date_parts("DDD", 2026, 10, 22, (0, 0, 0), 0), "Thu");
}

#[test]
fn insert_date_time_uppercase_d_and_y() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.dateTime", &json!({"format": "MM/DD/YYYY"})).unwrap();
    let p = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap();
    assert!(!p.text.contains("DD"), "text should format day: {}", p.text);
    assert!(!p.text.contains("YYYY"), "text should format year: {}", p.text);
    assert_eq!(p.text.matches('/').count(), 2);
}
/// Each paragraph of `lines` bookmarked whole, as Word keys them (`K0`, `K1`...).
fn keyed(lines: &[&str]) -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text(&lines.join("\n")));
    for (i, line) in lines.iter().enumerate() {
        s.run("select.text", &json!({"text": line})).unwrap();
        s.run("insert.bookmark", &json!({"name": format!("K{i}")})).unwrap();
    }
    s
}

/// The words of the paragraph each bookmark starts in, in order.
fn bookmark_starts(s: &Session) -> Vec<(String, String)> {
    let paths = s.doc.para_paths(StoryRef::Body);
    bookmark_marks(s)
        .into_iter()
        .filter(|m| m.1)
        .map(|(i, _, name)| {
            let p = s.doc.para(StoryRef::Body, &paths[i]).unwrap();
            (name, p.text.replace(wordcraft_doc::para::OBJ, ""))
        })
        .collect()
}

/// Paragraphs copied or cut and pasted in front of a bookmarked paragraph: its bookmark stays
/// with its text, as in Word. The caret sits after the bookmark's start, and the paste split
/// the paragraph there, so the start went onto the pasted paragraph.
#[test]
fn pasting_in_front_of_a_bookmarked_paragraph_leaves_its_bookmark() {
    let lines = ["Upon termination return it", "Upon renewal bring it", "All personnel will keep it", "It is the duty to hold it", "Keep this copy"];
    let mut s = keyed(&lines);
    for (cmd, from, before) in [("edit.copy", "Upon termination", "Upon renewal"), ("edit.cut", "It is the duty", "All personnel")] {
        s.run("caret.docStart", &json!({})).unwrap();
        s.run("select.text", &json!({"text": from})).unwrap();
        s.run("select.paragraph", &json!({})).unwrap();
        s.run(cmd, &json!({})).unwrap();
        s.run("caret.docStart", &json!({})).unwrap();
        s.run("select.text", &json!({"text": before})).unwrap();
        s.run("caret.left", &json!({})).unwrap();
        s.run("edit.paste", &json!({})).unwrap();
    }
    let starts = bookmark_starts(&s);
    for (i, line) in lines.iter().enumerate() {
        let on: Vec<&str> = starts.iter().filter(|(n, _)| *n == format!("K{i}")).map(|(_, t)| t.as_str()).collect();
        // The copy of the copied paragraph carries its bookmark too; every other stays alone.
        assert!(!on.is_empty() && on.iter().all(|t| t == line), "K{i}: {starts:?}");
        assert!(i == 0 || on.len() == 1, "K{i}: {starts:?}");
    }
    let order: Vec<String> = s.doc.plain_text(StoryRef::Body).lines().map(str::to_owned).collect();
    assert_eq!(order, [lines[0], lines[0], lines[1], lines[3], lines[2], lines[4]], "the paste lands in front of the paragraph");
}

/// A cover page whose control can't be deleted (`w:lock sdtLocked`) is neither removed nor
/// replaced; the document stays as it was.
#[test]
fn a_locked_cover_page_is_not_removed_or_replaced() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Body text"));
    s.run("insert.coverPage", &json!({"title": "Kept"})).unwrap();
    let body = s.doc.story_mut(StoryRef::Body).unwrap();
    let Some(Block::Para(p)) = body.first_mut().map(Arc::make_mut) else { panic!("no first paragraph") };
    let Some(InlineObject::ControlStart { control }) = p.objects.first_mut() else { panic!("no cover control") };
    control.lock = wordcraft_doc::control::ControlLock::SdtLocked;
    let before = s.doc.clone();
    assert!(s.run("insert.removeCoverPage", &json!({})).is_err());
    assert!(s.run("insert.coverPage", &json!({"title": "New"})).is_err());
    assert!(s.doc == before);
}

/// The width of the first table's columns together.
fn new_table_width(s: &Session) -> f32 {
    s.doc.body.iter().find_map(|b| b.as_table()).map_or(0.0, |t| t.grid.iter().sum())
}

/// #6303: as in Word, Insert Table splits the text width of the section the caret is in among
/// the columns, not the first section's; in a section set in columns, the caret's column's.
#[test]
fn a_new_table_takes_the_width_of_the_caret_s_section_and_column() {
    let close = |a: f32, b: f32| (a - b).abs() < 0.5;
    // A landscape second section: 9" of text, not the first section's 6.5".
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("text.insert", &json!({"text": "Portrait"})).unwrap();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("layout.orientation", &json!({"value": "landscape"})).unwrap();
    let first = s.doc.sections().first().map(|(_, x)| x.text_width()).unwrap();
    let here = crate::cmd::page::sect(&s).text_width();
    assert!(close(first, 468.0) && close(here, 648.0), "{first} {here}");
    s.run("insert.table", &json!({"rows": 2, "cols": 3})).unwrap();
    assert!(close(new_table_width(&s), here), "{} in a section {here} wide", new_table_width(&s));

    // Narrow margins first, wide ones where the caret is: the table stays within them.
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("layout.margins", &json!({"preset": "narrow"})).unwrap();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("layout.margins", &json!({"preset": "wide"})).unwrap();
    let here = crate::cmd::page::sect(&s).text_width();
    assert!(here < s.doc.sections().first().map(|(_, x)| x.text_width()).unwrap() - 100.0);
    s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
    assert!(close(new_table_width(&s), here), "{} in a section {here} wide", new_table_width(&s));

    // Two equal columns: one column's width.
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("layout.columns", &json!({"count": 2, "space": 36.0})).unwrap();
    s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
    assert!(close(new_table_width(&s), 216.0), "{}", new_table_width(&s));

    // Unequal columns: the width of the column the caret is in.
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("layout.columns", &json!({"widths": [[144.0, 36.0], [288.0, 0.0]]})).unwrap();
    s.run("text.insert", &json!({"text": "Left"})).unwrap();
    s.run("layout.break", &json!({"kind": "column"})).unwrap();
    s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
    assert!(close(new_table_width(&s), 288.0), "{}", new_table_width(&s));
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("layout.columns", &json!({"widths": [[144.0, 36.0], [288.0, 0.0]]})).unwrap();
    s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
    assert!(close(new_table_width(&s), 144.0), "{}", new_table_width(&s));

    // A single-section document is as before.
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.table", &json!({"rows": 1, "cols": 4})).unwrap();
    assert!(close(new_table_width(&s), 468.0), "{}", new_table_width(&s));
}

/// #6303 review: unequal columns with no space between them share an edge, where the caret
/// stands at the start of the second column. The table takes the second column's width.
#[test]
fn a_new_table_at_the_start_of_a_touching_column_takes_that_column_s_width() {
    let close = |a: f32, b: f32| (a - b).abs() < 0.5;
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("layout.columns", &json!({"widths": [[144.0, 0.0], [324.0, 0.0]]})).unwrap();
    s.run("text.insert", &json!({"text": "Left"})).unwrap();
    s.run("layout.break", &json!({"kind": "column"})).unwrap();
    s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
    assert!(close(new_table_width(&s), 324.0), "{}", new_table_width(&s));
}

/// #6303 review: with a selection across a section break, Insert Table first deletes the
/// selection; the table takes the width of the section it ends up in, whichever way the
/// selection was made.
#[test]
fn a_new_table_replacing_a_selection_across_sections_takes_its_own_section_s_width() {
    for backward in [false, true] {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("text.insert", &json!({"text": "Portrait"})).unwrap();
        s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
        s.run("layout.orientation", &json!({"value": "landscape"})).unwrap();
        s.run("text.insert", &json!({"text": "Landscape"})).unwrap();
        let widths: Vec<f32> = s.doc.sections().iter().map(|(_, x)| x.text_width()).collect();
        assert_eq!(widths.len(), 2, "{widths:?}");
        let last = s.doc.body.len() as u32 - 1;
        let (a, b) = (Pos { story: StoryRef::Body, path: Path(vec![0]), off: 4 }, Pos { story: StoryRef::Body, path: Path(vec![last]), off: 4 });
        s.sel = if backward { Selection { anchor: b, focus: a } } else { Selection { anchor: a, focus: b } };
        let before = s.doc.plain_text(StoryRef::Body);
        s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
        let at = s.doc.body.iter().position(|b| b.as_table().is_some()).unwrap();
        let own = s.doc.sections().get(s.doc.section_index_of(at)).map(|(_, x)| x.text_width()).unwrap();
        assert!((new_table_width(&s) - own).abs() < 0.5, "backward={backward}: {} in a section {own} wide ({widths:?})", new_table_width(&s));
        // Deleting the selection and inserting the table are one step to undo.
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc.plain_text(StoryRef::Body), before, "backward={backward}");
    }
}

/// #6303 review: in a right-to-left section the columns run leftwards, the first at the right.
/// The table takes the width of the column the caret is in, read by its left edge.
#[test]
fn a_new_table_in_a_right_to_left_section_takes_its_column_s_width() {
    let close = |a: f32, b: f32| (a - b).abs() < 0.5;
    for (widths, first, second) in [(json!([[144.0, 36.0], [288.0, 0.0]]), 144.0, 288.0), (json!([[144.0, 0.0], [324.0, 0.0]]), 144.0, 324.0)] {
        // The first column, at the right.
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("layout.columns", &json!({"widths": widths})).unwrap();
        s.run("layout.sectionRtl", &json!({"value": true})).unwrap();
        s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
        assert!(close(new_table_width(&s), first), "{widths}: first column, {}", new_table_width(&s));
        // The second, at the left.
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("layout.columns", &json!({"widths": widths})).unwrap();
        s.run("layout.sectionRtl", &json!({"value": true})).unwrap();
        s.run("text.insert", &json!({"text": "First"})).unwrap();
        s.run("layout.break", &json!({"kind": "column"})).unwrap();
        s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
        assert!(close(new_table_width(&s), second), "{widths}: second column, {}", new_table_width(&s));
    }
}

/// #6303 review: the caret's column is read from the pages as they are once the selection is
/// deleted, not as they were laid out before. A selection from a right-to-left section into a
/// left-to-right one leaves the caret's paragraph in the left-to-right section's first column.
#[test]
fn a_new_table_replacing_a_selection_reads_the_caret_s_column_after_the_deletion() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("layout.columns", &json!({"widths": [[144.0, 36.0], [288.0, 0.0]]})).unwrap();
    s.run("layout.sectionRtl", &json!({"value": true})).unwrap();
    s.run("text.insert", &json!({"text": "Right"})).unwrap();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    s.run("layout.sectionRtl", &json!({"value": false})).unwrap();
    s.run("text.insert", &json!({"text": "Left"})).unwrap();
    let last = s.doc.body.len() as u32 - 1;
    s.sel = Selection {
        anchor: Pos { story: StoryRef::Body, path: Path(vec![0]), off: 2 },
        focus: Pos { story: StoryRef::Body, path: Path(vec![last]), off: 2 },
    };
    // The pages as the window last drew them.
    let _ = s.layout();
    s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
    assert!(!crate::cmd::page::sect(&s).rtl, "the left-to-right section's properties are left");
    assert!((new_table_width(&s) - 144.0).abs() < 0.5, "{}", new_table_width(&s));
}
