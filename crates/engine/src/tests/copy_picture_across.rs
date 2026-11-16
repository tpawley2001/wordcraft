//! Pictures copied from one document paste into another with the pictures, as in Word (from
//! storytold/wordcraft#5351).

use super::*;

/// A picture copied in one document, and the result of that Copy as the second document's Paste
/// gets it from the system clipboard.
fn copy_picture() -> (Session, serde_json::Value, Vec<u8>) {
    let mut a = s();
    let png = tiny_png();
    run(&mut a, "insert.picture", json!({"data": crate::cmd::insert::base64_encode(&png)}));
    run(&mut a, "select.all", json!({}));
    let r = run(&mut a, "edit.copy", json!({}));
    (a, r, png)
}

fn has_bytes(s: &Session, png: &[u8]) -> bool {
    s.doc.media.values().any(|m| m.as_slice() == png)
}

/// The copy pasted into another document whose media store lacks its key brings the picture's
/// bytes along: from the fragment when it carries them.
#[test]
fn a_copied_picture_pastes_into_another_document_with_its_bytes() {
    let (a, r, png) = copy_picture();
    let mut b = s();
    b.clipboard = a.clipboard.clone();
    let key = a.doc.media.keys().next().cloned().unwrap();
    assert!(!b.doc.media.contains_key(&key));
    run(&mut b, "edit.paste", json!({"text": r["text"], "html": r["html"]}));
    assert!(has_bytes(&b, &png), "{:?}", b.doc.media.keys().collect::<Vec<_>>());
}

/// A copy that doesn't carry its pictures' bytes, pasted into another document: the picture
/// comes from the HTML the copy put on the system clipboard (a data: URI) instead of being lost.
#[test]
fn a_copy_without_its_pictures_pastes_them_from_the_clipboard_html() {
    let (a, r, png) = copy_picture();
    let html = r["html"].as_str().unwrap_or_default();
    assert!(html.contains("data:image/png;base64,"), "{html}");
    let mut b = s();
    let mut f = a.clipboard.clone().unwrap();
    f.media.clear();
    b.clipboard = Some(f);
    run(&mut b, "edit.paste", json!({"text": r["text"], "html": r["html"]}));
    assert!(has_bytes(&b, &png), "{:?}", b.doc.media.keys().collect::<Vec<_>>());
}
