//! Word keeps an embedded object as an `EMBED` field, so an inline embedded (OLE) object reaching
//! past its line's right edge is followed by one more line, as a field result picture is
//! (`field_picture_overflow.rs`): measured in Word's PDF output with a 432 pt column (a 436 pt
//! object gets one more line, 13.8 pt in 12 pt text, 11.5 pt in 10 pt text; 430 and 432 pt
//! objects keep one line). A plain picture as wide keeps one line. Synthetic objects only.
use super::*;
use wordcraft_doc::graphic::Embedded;
use wordcraft_doc::para::InlineObject as Obj;

const COLUMN: f32 = 432.0;

/// An OLE object's markup as a DOCX `w:object` holds it.
fn ole_markup(w: f32, h: f32) -> Embedded {
    Embedded {
        xml: format!(
            "<w:object xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" w:dxaOrig=\"7440\" w:dyaOrig=\"3420\"><v:shape id=\"_x0000_i1028\" type=\"#_x0000_t75\" style=\"width:{w}pt;height:{h}pt\" o:ole=\"\"/><o:OLEObject Type=\"Embed\" ProgID=\"Word.Picture.8\" ShapeID=\"_x0000_i1028\" DrawAspect=\"Content\" ObjectID=\"_996496698\"/></w:object>"
        ),
        refs: Vec::new(),
    }
}

fn image(w: f32, ole: bool) -> Obj {
    Obj::Image {
        media: "object".into(),
        w,
        h: 50.0,
        alt: String::new(),
        float: Default::default(),
        crop: [0.0; 4],
        ole: ole.then(|| std::sync::Arc::new(ole_markup(w, 50.0))),
        fx: Default::default(),
    }
}

/// The first paragraph of `text` (its font `size` pt) with `obj` put at its start.
fn laid_out(text: &str, size: f32, obj: Obj) -> std::sync::Arc<para::ParaLayout> {
    crate::test_fonts();
    let mut d = Document::from_text(text);
    d.last_section.page_w = d.last_section.margin_left + d.last_section.margin_right + COLUMN;
    if let Ok(p) = d.para_mut(StoryRef::Body, &wordcraft_doc::Path::top(0)) {
        for r in p.runs.iter_mut() {
            r.props.size = Some(size);
        }
        p.mark.size = Some(size);
    }
    d.insert_object(&Pos::body(0, 0), obj, &Default::default()).unwrap();
    let l = lay(&d);
    let Some(para) = l.pages[0].items.iter().find_map(|i| if let Placed::Lines { para, .. } = i { Some(para.clone()) } else { None }) else {
        panic!("no lines")
    };
    para
}

fn empty_line(size: f32) -> f32 {
    crate::test_fonts();
    let mut d = Document::from_text("");
    if let Ok(p) = d.para_mut(StoryRef::Body, &wordcraft_doc::Path::top(0)) {
        p.mark.size = Some(size);
    }
    let l = lay(&d);
    let Some(para) = l.pages[0].items.iter().find_map(|i| if let Placed::Lines { para, .. } = i { Some(para.clone()) } else { None }) else {
        panic!("no lines")
    };
    para.height
}

#[test]
fn an_embedded_object_wider_than_the_line_is_followed_by_one_more_line() {
    for w in [433.0, 436.0, 456.0] {
        let p = laid_out("", 12.0, image(w, true));
        assert_eq!(p.lines.len(), 2, "{w} pt wide embedded object");
    }
}

#[test]
fn an_embedded_object_that_fits_keeps_one_line() {
    for w in [430.0, 432.0] {
        let p = laid_out("", 12.0, image(w, true));
        assert_eq!(p.lines.len(), 1, "{w} pt wide embedded object");
    }
}

#[test]
fn a_plain_picture_wider_than_the_line_keeps_one_line() {
    for w in [433.0, 436.0, 456.0] {
        let p = laid_out("", 12.0, image(w, false));
        assert_eq!(p.lines.len(), 1, "{w} pt wide picture");
    }
}

#[test]
fn the_added_line_is_as_high_as_an_empty_line_of_the_paragraph() {
    for size in [12.0, 10.0] {
        let bare = laid_out("", size, image(436.0, false));
        let ole = laid_out("", size, image(436.0, true));
        let empty = empty_line(size);
        assert_eq!(ole.lines.len(), 2, "{size} pt");
        let Some(second) = ole.lines.get(1) else { panic!("two lines") };
        assert!((second.height - empty).abs() < 0.01, "{size} pt: added line {} vs empty line {empty}", second.height);
        assert!((ole.height - (bare.height + empty)).abs() < 0.01, "{size} pt: paragraph {} vs {} + {empty}", ole.height, bare.height);
    }
}

#[test]
fn text_after_the_object_goes_to_the_second_line() {
    let p = laid_out("abc", 12.0, image(436.0, true));
    assert_eq!(p.lines.len(), 2);
}
