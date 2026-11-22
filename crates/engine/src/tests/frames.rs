//! Insert Frame, Format Frame and Remove Frame: text frames (`w:framePr`) made and changed through
//! the engine, as Word's Insert Frame and Format Frame dialog do.

use super::run;
use crate::Session;
use serde_json::json;
use wordcraft_doc::props::TextFrame;
use wordcraft_doc::{Document, Path, Pos, StoryRef};

/// Paragraphs "one", "two", "three", "four"; "two" and "three" selected.
fn two_and_three() -> Session {
    let mut s = Session::new(Document::from_text("one\ntwo\nthree\nfour"));
    run(&mut s, "select.range", json!({"anchor": Pos::body(1, 0), "focus": Pos::body(2, 3)}));
    s
}

fn frame(s: &Session, i: usize) -> Option<TextFrame> {
    s.doc.para(StoryRef::Body, &Path::top(i)).unwrap().props.frame.clone()
}

#[test]
fn insert_frame_frames_the_selected_paragraphs_with_word_defaults() {
    let mut s = two_and_three();
    let before = s.doc.clone();
    let r = run(&mut s, "insert.frame", json!({}));
    assert_eq!(r["paragraphs"], 2);
    let f = frame(&s, 1).expect("two is framed");
    assert_eq!(frame(&s, 2).as_ref(), Some(&f), "one frame: identical framePr");
    assert!(frame(&s, 0).is_none() && frame(&s, 3).is_none());
    assert_eq!(f.wrap, "around");
    assert_eq!((f.w, f.h, f.h_exact), (None, None, false));
    assert_eq!((f.x_align.as_deref(), f.y_align.as_deref()), (None, None));
    assert_eq!((f.h_anchor.as_str(), f.v_anchor.as_str()), ("text", "text"));
    assert!((f.h_space - 9.0).abs() < 0.01 && f.v_space.abs() < 0.01);
    let info = run(&mut s, "format.frameInfo", json!({}));
    assert_eq!(info["wrap"], "around");
    assert_eq!(info["moveWithText"], true);
    assert_eq!(info["horizontal"]["relativeTo"], "column");
    assert_eq!(info["vertical"]["relativeTo"], "paragraph");
    assert_eq!(info["paragraphs"], 2);
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc.same_content(&before), "one undo step");
}

#[test]
fn insert_frame_at_a_caret_frames_its_paragraph_and_refuses_inside_a_frame() {
    let mut s = Session::new(Document::from_text("one\ntwo"));
    run(&mut s, "caret.set", json!({"pos": Pos::body(1, 1)}));
    run(&mut s, "insert.frame", json!({}));
    assert!(frame(&s, 1).is_some() && frame(&s, 0).is_none());
    assert!(s.run("insert.frame", &json!({})).is_err(), "already in a frame");
}

#[test]
fn format_frame_maps_the_dialog_to_framepr() {
    let mut s = two_and_three();
    run(&mut s, "insert.frame", json!({}));
    run(&mut s, "caret.set", json!({"pos": Pos::body(2, 1)}));
    run(
        &mut s,
        "format.frame",
        json!({
            "wrap": "none",
            "width": 144.0,
            "height": {"rule": "exactly", "value": 72.0},
            "horizontal": {"position": "center", "relativeTo": "page", "distance": 4.5},
            "vertical": {"position": 36.0, "relativeTo": "margin", "distance": 6.0},
            "lockAnchor": true
        }),
    );
    let f = frame(&s, 1).unwrap();
    assert_eq!(frame(&s, 2).as_ref(), Some(&f), "both paragraphs changed: still one frame");
    assert_eq!(f.wrap, "notBeside");
    assert_eq!((f.w, f.h, f.h_exact), (Some(144.0), Some(72.0), true));
    assert_eq!((f.x_align.as_deref(), f.h_anchor.as_str()), (Some("center"), "page"));
    assert_eq!((f.y_align.as_deref(), f.y, f.v_anchor.as_str()), (None, 36.0, "margin"));
    assert_eq!((f.h_space, f.v_space, f.anchor_lock), (4.5, 6.0, Some(true)));
    let info = run(&mut s, "format.frameInfo", json!({}));
    assert_eq!(info["wrap"], "none");
    assert_eq!(info["width"], 144.0);
    assert_eq!(info["height"]["rule"], "exactly");
    assert_eq!(info["horizontal"]["position"], "center");
    assert_eq!(info["vertical"]["position"], 36.0);
    assert_eq!(info["moveWithText"], false);
    assert_eq!(info["lockAnchor"], true);
    // Absent keys keep their values; At least height; Move with text sets Paragraph.
    run(&mut s, "format.frame", json!({"height": {"rule": "atLeast", "value": 20.0}, "moveWithText": true, "width": null}));
    let f = frame(&s, 1).unwrap();
    assert_eq!((f.w, f.h, f.h_exact), (None, Some(20.0), false));
    assert_eq!(f.v_anchor, "text");
    assert_eq!(f.x_align.as_deref(), Some("center"), "horizontal kept");
    run(&mut s, "format.frame", json!({"moveWithText": false}));
    assert_eq!(frame(&s, 1).unwrap().v_anchor, "margin");
}

#[test]
fn format_frame_reads_word_wrap_values_and_refuses_bad_input() {
    let mut s = Session::new(Document::from_text("framed\nplain"));
    s.doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap().props.frame =
        Some(TextFrame { wrap: "tight".into(), h_anchor: "text".into(), v_anchor: "text".into(), ..Default::default() });
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 1)}));
    assert_eq!(run(&mut s, "format.frameInfo", json!({}))["wrap"], "around");
    let before = s.doc.clone();
    for bad in [
        json!({"width": 0.0}),
        json!({"width": 2000.0}),
        json!({"height": {"rule": "sometimes", "value": 10.0}}),
        json!({"horizontal": {"position": "middle"}}),
        json!({"horizontal": {"relativeTo": "paragraph"}}),
        json!({"vertical": {"relativeTo": "column"}}),
        json!({"vertical": {"distance": -1.0}}),
        json!({"horizontal": {"position": 5000.0}}),
        json!({"wrap": "tight"}),
    ] {
        assert!(s.run("format.frame", &bad).is_err(), "{bad} must be refused");
        assert!(s.doc.same_content(&before), "{bad} changed nothing");
    }
    run(&mut s, "caret.set", json!({"pos": Pos::body(1, 1)}));
    assert!(run(&mut s, "format.frameInfo", json!({})).is_null());
    assert!(s.run("format.frame", &json!({"wrap": "none"})).is_err(), "not in a frame");
    assert!(s.run("format.removeFrame", &json!({})).is_err(), "not in a frame");
}

#[test]
fn remove_frame_removes_the_whole_frame_only() {
    let mut s = Session::new(Document::from_text("a\nb\nc"));
    let f = TextFrame { wrap: "around".into(), h_anchor: "text".into(), v_anchor: "text".into(), ..Default::default() };
    let g = TextFrame { x: 72.0, ..f.clone() };
    for (i, fr) in [(0, f.clone()), (1, f), (2, g.clone())] {
        s.doc.para_mut(StoryRef::Body, &Path::top(i)).unwrap().props.frame = Some(fr);
    }
    run(&mut s, "caret.set", json!({"pos": Pos::body(0, 0)}));
    assert_eq!(run(&mut s, "format.frameInfo", json!({}))["paragraphs"], 2);
    run(&mut s, "format.removeFrame", json!({}));
    assert!(frame(&s, 0).is_none() && frame(&s, 1).is_none());
    assert_eq!(frame(&s, 2), Some(g), "a different frame next to it stays");
}
