//! Acceptance: Design › Page Color › Fill Effects chooses a new page picture (Picture tab,
//! stretched over the page) or texture (Texture tab, tiled), applied with `design.pageFill` as one
//! undo step; a file that is not a picture is refused; an existing page picture opens on its tab
//! and writes back unchanged.

use super::*;

fn app() -> WordApp {
    WordApp::new(wordcraft_engine::Session::new(Document::from_text("x")), Default::default())
}

fn png(rgba: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_pixel(3, 2, image::Rgba(rgba)).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

fn page_picture_bytes(a: &WordApp) -> Option<(Vec<u8>, String)> {
    let p = a.session.doc.settings.page_picture.as_ref()?;
    let bytes = a.session.doc.media.get(&p.media)?;
    Some((bytes.to_vec(), p.fill_type.clone()))
}

#[test]
fn a_picked_picture_fills_the_page_stretched_in_one_undo_step() {
    let mut a = app();
    let bytes = png([10, 120, 200, 255]);
    let draft = DraftFill::from_picked(&bytes, false).expect("a PNG is a picture");
    assert!(!draft.is_texture());
    let params = draft.params();
    assert_eq!(params["fill"], "picture");
    assert_eq!(params["tile"], false);
    assert!(params["data"].is_string(), "picked bytes travel as base64 `data`: {params}");
    a.run("design.pageFill", params).unwrap();
    let (got, fill_type) = page_picture_bytes(&a).expect("page picture set");
    assert_eq!(got, bytes);
    assert!(fill_type.eq_ignore_ascii_case("frame"), "Picture tab stretches: {fill_type}");
    a.run("edit.undo", json!({})).unwrap();
    assert!(a.session.doc.settings.page_picture.is_none(), "one undo step");
}

#[test]
fn a_picked_texture_tiles_the_page() {
    let mut a = app();
    let bytes = png([200, 180, 90, 255]);
    let draft = DraftFill::from_picked(&bytes, true).expect("a PNG is a picture");
    assert!(draft.is_texture());
    assert_eq!(draft.params()["tile"], true);
    a.run("design.pageFill", draft.params()).unwrap();
    let (got, fill_type) = page_picture_bytes(&a).expect("page picture set");
    assert_eq!(got, bytes);
    assert!(fill_type.eq_ignore_ascii_case("tile"), "Texture tab tiles: {fill_type}");
}

#[test]
fn a_file_that_is_not_a_picture_is_refused() {
    assert!(DraftFill::from_picked(b"just some text, not a picture", false).is_none());
    assert!(DraftFill::from_picked(b"", true).is_none());
}

#[test]
fn an_existing_texture_opens_on_the_texture_tab_and_applies_back_unchanged() {
    let mut a = app();
    let bytes = png([1, 2, 3, 255]);
    a.run("design.pageFill", DraftFill::from_picked(&bytes, true).unwrap().params()).unwrap();
    let before = a.session.doc.settings.page_picture.clone().unwrap();
    let media_count = a.session.doc.media.len();
    let draft = DraftFill::from_doc(&a.session.doc);
    assert!(draft.is_texture(), "a tiled page picture is a texture");
    a.run("design.pageFill", draft.params()).unwrap();
    let after = a.session.doc.settings.page_picture.clone().unwrap();
    assert_eq!(after.media, before.media, "the same media, not a copy");
    assert!(after.fill_type.eq_ignore_ascii_case("tile"));
    assert_eq!(a.session.doc.media.len(), media_count, "no second copy of the picture");
}

#[test]
fn an_existing_page_picture_opens_on_the_picture_tab_and_applies_back_unchanged() {
    let mut a = app();
    a.run("design.pageFill", DraftFill::from_picked(&png([9, 9, 9, 255]), false).unwrap().params()).unwrap();
    let before = a.session.doc.settings.page_picture.clone().unwrap();
    let draft = DraftFill::from_doc(&a.session.doc);
    assert!(!draft.is_texture());
    a.run("design.pageFill", draft.params()).unwrap();
    let after = a.session.doc.settings.page_picture.clone().unwrap();
    assert_eq!(after.media, before.media);
    assert!(after.fill_type.eq_ignore_ascii_case("frame"));
}

#[test]
fn a_picked_picture_changes_nothing_until_ok() {
    let a = app();
    let media_before = a.session.doc.media.len();
    let _draft = DraftFill::from_picked(&png([50, 60, 70, 255]), false).unwrap();
    assert!(a.session.doc.settings.page_picture.is_none());
    assert_eq!(a.session.doc.media.len(), media_before, "Cancel after a pick leaves the document as it was");
}
