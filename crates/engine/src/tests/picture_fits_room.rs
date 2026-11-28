//! #5428 (from storytold/wordcraft#6903): an inserted or pasted picture fits where it goes, as in
//! Word: the table cell (a nested cell's too), the text column, its own section; not the whole
//! page's text width. Web Layout and Read Mode still fit the page's text width.

use serde_json::json;
use wordcraft_doc::Pos;

use super::{docx_with_styles, run};
use crate::{Session, cmd};

/// #5428: an inserted or pasted picture fits where it goes, as in Word: a table cell's width
/// (a nested cell's too), a column's, not the whole page's text width.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_inserted_or_pasted_picture_fits_where_it_goes() {
    let png = |w: u32, h: u32| {
        let mut b = Vec::new();
        image::RgbaImage::from_pixel(w, h, image::Rgba([30, 90, 200, 255]))
            .write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png)
            .unwrap();
        cmd::insert::base64_encode(&b)
    };
    let widths = |s: &Session| {
        let mut v = Vec::new();
        for b in s.doc.body.iter() {
            let mut b = (**b).clone();
            cmd::paste::each_para(&mut b, 0, &mut |p| {
                for o in &p.objects {
                    if let wordcraft_doc::InlineObject::Image { w, h, .. } = o {
                        v.push((*w, *h));
                    }
                }
            });
        }
        v
    };
    let text_w = crate::io::text_width(&Session::new(wordcraft_doc::Document::new()).doc);
    let in_cell = |cols: u32| {
        let mut s = Session::new(wordcraft_doc::Document::new());
        run(&mut s, "insert.table", json!({"rows": 1, "cols": cols}));
        assert!(s.sel.focus.path.depth() > 0, "the caret is in the first cell");
        s
    };
    // Insert › Pictures and Paste in a cell of a three-column table.
    let cell = text_w / 3.0;
    let mut s = in_cell(3);
    run(&mut s, "insert.picture", json!({"data": png(1000, 200)}));
    let mut p = in_cell(3);
    let html = format!("<p><img src=\"data:image/png;base64,{}\"></p>", png(1000, 200));
    run(&mut p, "edit.pasteSpecial", json!({"as": "html", "html": html}));
    for (how, s) in [("inserted", &s), ("pasted", &p)] {
        let got = widths(s);
        let [(w, h)] = got.as_slice() else { panic!("{how}: {got:?}") };
        assert!(*w <= cell && *w > cell - 20.0, "{how}: {w} fits the cell's text area ({cell} less its margins)");
        assert!((h * 5.0 - w).abs() < 0.1, "{how}: proportions kept: {w} × {h}");
    }
    // A table in that cell: its own narrower cell.
    let mut s = in_cell(2);
    let outer = s.room_at(&s.sel.focus.clone());
    // (A table inserted in a cell takes the page's text width for its columns, so four columns
    // make its cells narrower than the outer one.)
    run(&mut s, "insert.table", json!({"rows": 1, "cols": 4}));
    assert!(s.sel.focus.path.depth() > 1, "the caret is in the nested cell");
    let nested = s.room_at(&s.sel.focus.clone());
    assert!(nested < outer - 50.0, "the nested cell ({nested}) is narrower than the outer one ({outer})");
    run(&mut s, "insert.picture", json!({"data": png(1000, 200)}));
    let w = widths(&s)[0].0;
    assert!((w - nested).abs() < 0.5 && w <= text_w / 4.0, "{w} fits the nested cell ({nested})");
    // Two text columns: one column's width.
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "layout.columns", json!({"count": 2}));
    let column = s.doc.sections()[0].1.column_boxes()[0].1;
    run(&mut s, "insert.picture", json!({"data": png(1000, 200)}));
    let w = widths(&s)[0].0;
    assert!((w - column).abs() < 0.5, "{w} fits the column ({column})");
    // Body text keeps the full text width.
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "insert.picture", json!({"data": png(1000, 200)}));
    assert!((widths(&s)[0].0 - text_w).abs() < 0.5);
}

/// #5428 review: a page can hold several continuous sections; a picture goes by the section of the
/// position, not of the page's first one (two columns, then a continuous single-column section).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_picture_after_a_continuous_break_fits_its_own_section() {
    let sect = |cols: &str, kind: &str| format!(r#"<w:sectPr>{kind}<w:pgSz w:w="11906" w:h="16838"/><w:cols {cols} w:space="708"/></w:sectPr>"#);
    let body = [
        "<w:p><w:r><w:t>one</w:t></w:r></w:p>".to_string(),
        format!("<w:p><w:pPr>{}</w:pPr></w:p>", sect(r#"w:num="2""#, "")),
        "<w:p><w:r><w:t>two</w:t></w:r></w:p>".to_string(),
        sect("", r#"<w:type w:val="continuous"/>"#),
    ]
    .concat();
    let mut s = Session::new(wordcraft_docx::read(&docx_with_styles(&body, "")).unwrap());
    let last = s.doc.body.len() - 1;
    s.sel = crate::Selection::caret(Pos::body(last, 0));
    let room = s.room_at(&s.sel.focus.clone());
    let column = s.doc.sections()[0].1.column_boxes()[0].1;
    assert!(room > column + 50.0, "{room} is the single column's width, not the earlier two columns' ({column})");
}

/// #5428 review: Web Layout and Read Mode reflow the text to the window, but a picture put in
/// there is fitted to the page's text width, as in Print Layout: the size stays in the document.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_picture_put_in_in_web_layout_fits_the_page_not_the_window() {
    let png = |w: u32, h: u32| {
        let mut b = Vec::new();
        image::RgbaImage::from_pixel(w, h, image::Rgba([30, 90, 200, 255]))
            .write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png)
            .unwrap();
        cmd::insert::base64_encode(&b)
    };
    let width = |s: &Session| {
        s.doc.body.iter().filter_map(|b| b.as_para()).flat_map(|p| p.objects.iter()).find_map(|o| match o {
            wordcraft_doc::InlineObject::Image { w, .. } => Some(*w),
            _ => None,
        })
    };
    let text_w = crate::io::text_width(&Session::new(wordcraft_doc::Document::new()).doc);
    let web = || {
        let mut s = Session::new(wordcraft_doc::Document::new());
        run(&mut s, "view.webLayout", json!({}));
        // A narrow window, or a high zoom.
        s.view.web_width = 350.0;
        assert!(s.layout().pages[0].w < text_w, "the window is narrower than the page's text");
        s
    };
    let mut s = web();
    run(&mut s, "insert.picture", json!({"data": png(1000, 200)}));
    let mut p = web();
    let html = format!("<p><img src=\"data:image/png;base64,{}\"></p>", png(1000, 200));
    run(&mut p, "edit.pasteSpecial", json!({"as": "html", "html": html}));
    for (how, s) in [("inserted", &s), ("pasted", &p)] {
        let w = width(s).unwrap();
        assert!((w - text_w).abs() < 0.5, "{how}: {w} fits the page's text width ({text_w})");
    }
    // Read Mode's narrow pages don't set it either.
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "text.insert", json!({"text": "Read"}));
    run(&mut s, "view.readMode", json!({}));
    s.view.read_width = 240.0;
    let room = s.room_at(&s.sel.focus.clone());
    assert!((room - text_w).abs() < 0.5, "Read Mode: {room} is the page's text width ({text_w})");
}

