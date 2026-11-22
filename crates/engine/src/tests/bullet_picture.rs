//! Define New Bullet › Picture…: `para.defineBullet` with a `picture` gives the selected
//! paragraphs a picture bullet (`w:numPicBullet` / `w:lvlPicBulletId`, ECMA-376 Part 1 §17.9.20,
//! §17.9.11), as Word's Define New Bullet does. The test picture is a 4 × 4 red PNG made for this
//! test.
#![cfg(not(target_arch = "wasm32"))]

use serde_json::{Value, json};
use wordcraft_doc::Pos;

use crate::Session;

const PNG_4X4: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAAEElEQVR4nGP4z8AARwzEcQCukw/x0F8jngAAAABJRU5ErkJggg==";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn png_bytes() -> Vec<u8> {
    crate::cmd::insert::base64_decode(PNG_4X4).expect("test PNG")
}

fn selected_two() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text("One\nTwo"));
    s.sel = crate::Selection { anchor: Pos::body(0, 0), focus: Pos::body(1, 3) };
    s
}

fn level0(s: &Session, i: usize) -> Option<wordcraft_doc::numbering::Level> {
    let n = s.doc.para_at(&Pos::body(i, 0))?.props.numbering.filter(|n| n.num != 0)?;
    s.doc.numbering.level(n.num, n.level).cloned()
}

#[test]
fn picture_gives_the_selection_a_picture_bullet() {
    let mut s = selected_two();
    run(&mut s, "para.defineBullet", json!({"picture": {"data": PNG_4X4}}));
    let (a, b) = (s.doc.para_at(&Pos::body(0, 0)).unwrap().props.numbering, s.doc.para_at(&Pos::body(1, 0)).unwrap().props.numbering);
    assert!(a.is_some_and(|n| n.num != 0) && a.map(|n| n.num) == b.map(|n| n.num), "one list for both: {a:?} {b:?}");
    let lvl = level0(&s, 0).expect("a list level");
    let pic = lvl.picture.expect("a picture bullet");
    let stored = s.doc.media.get(&pic.media).expect("the picture is in the document's media");
    assert_eq!(stored.as_slice(), png_bytes().as_slice(), "the picture's own bytes");
    assert!(pic.w > 0.0 && pic.h > 0.0, "a size: {} × {}", pic.w, pic.h);
    assert!((pic.w - pic.h).abs() < 0.01, "a square picture stays square: {} × {}", pic.w, pic.h);
    assert!(!lvl.text.is_empty(), "a text bullet stays as the fallback");
}

#[test]
fn a_picture_bullet_saves_as_words_picture_bullet_and_reads_back() {
    let mut s = selected_two();
    run(&mut s, "para.defineBullet", json!({"picture": {"data": PNG_4X4}}));
    let flat = String::from_utf8(wordcraft_docx::write_flat(&s.doc).expect("flat OPC writes")).expect("utf-8");
    assert!(flat.contains("w:numPicBullet"), "numbering has a numPicBullet");
    assert!(flat.contains("w:lvlPicBulletId"), "the level points at it");
    let back = Session::new(wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap());
    let lvl = level0(&back, 0).expect("still a list after a DOCX round trip");
    assert!(lvl.picture.is_some(), "still a picture bullet after a DOCX round trip");
}

#[test]
fn undo_takes_the_picture_bullet_off_in_one_step() {
    let mut s = selected_two();
    run(&mut s, "para.defineBullet", json!({"picture": {"data": PNG_4X4}}));
    run(&mut s, "edit.undo", json!({}));
    assert!(level0(&s, 0).is_none() && level0(&s, 1).is_none(), "no list after one undo");
}

#[test]
fn bad_pictures_are_refused_and_change_nothing() {
    let not_image = crate::cmd::insert::base64_encode(b"hello, not a picture");
    for bad in [json!({"data": "!!notbase64"}), json!({"data": not_image}), json!("x.png"), json!({})] {
        let mut s = selected_two();
        let media = s.doc.media.len();
        assert!(s.run("para.defineBullet", &json!({"picture": bad.clone()})).is_err(), "{bad} is refused");
        assert!(level0(&s, 0).is_none(), "{bad}: no list");
        assert_eq!(s.doc.media.len(), media, "{bad}: no media added");
    }
}

#[test]
fn size_and_alignment_still_apply_to_a_picture_bullet() {
    let mut s = selected_two();
    run(&mut s, "para.defineBullet", json!({"picture": {"data": PNG_4X4}, "size": 14, "align": "center"}));
    let lvl = level0(&s, 0).expect("a list level");
    assert!(lvl.picture.is_some());
    assert_eq!(lvl.chr.size, Some(14.0));
    assert_eq!(lvl.align, wordcraft_doc::props::Align::Center);
}

#[test]
fn a_picture_file_works_like_its_data() {
    let dir = std::env::temp_dir().join(format!("wordcraft-engine-bulletpic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bullet.png");
    std::fs::write(&path, png_bytes()).unwrap();
    let mut s = selected_two();
    run(&mut s, "para.defineBullet", json!({"picture": {"path": path.to_string_lossy()}}));
    let pic = level0(&s, 0).and_then(|l| l.picture).expect("a picture bullet from the file");
    assert_eq!(s.doc.media.get(&pic.media).map(|m| m.len()), Some(png_bytes().len()));
    let _ = std::fs::remove_dir_all(&dir);
}
