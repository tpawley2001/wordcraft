//! Pasting a picture from the system clipboard (#45).
//!
//! egui's paste event only carries text, so a clipboard holding just a picture (a screenshot, a
//! browser's Copy Image) or a copied picture file used to paste nothing. The host reads the
//! clipboard through [`crate::Services::clipboard_picture`]; this module checks what it got — the
//! clipboard comes from other programs, so sizes are hostile — and inserts it with
//! `insert.picture`, one undoable step like any inserted picture.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::WordApp;

/// What the host found on the system clipboard.
pub enum ClipboardPicture {
    /// Straight (not premultiplied) RGBA8 pixels, row by row.
    Pixels { width: usize, height: usize, rgba: Vec<u8> },
    /// An encoded picture (PNG, JPEG, GIF, WebP, BMP) as another program offered it.
    Encoded(Vec<u8>),
    /// Copied files (a file manager's Copy); the pictures among them are inserted.
    Files(Vec<PathBuf>),
    /// A picture the host couldn't read, and why (its format isn't supported, the clipboard
    /// couldn't be reached) — said instead of "the clipboard is empty" (#833).
    Unreadable(String),
}

/// Longest side of a pasted picture, in pixels.
pub const MAX_SIDE: usize = 16_000;
/// Most pixels in a pasted picture (200 MB of RGBA).
pub const MAX_PIXELS: usize = 50_000_000;
/// Largest picture file pasted (as `insert.picture` allows).
pub const MAX_FILE_BYTES: u64 = 200 << 20;
/// Most picture files one paste inserts.
const MAX_FILES: usize = 20;
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "wmf", "emf"];

/// PNG bytes for clipboard pixels, or why they can't be pasted.
pub fn png_from_rgba(width: usize, height: usize, rgba: Vec<u8>) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("the clipboard picture is empty".into());
    }
    let pixels = width.checked_mul(height).filter(|&n| width <= MAX_SIDE && height <= MAX_SIDE && n <= MAX_PIXELS);
    let Some(pixels) = pixels else {
        return Err(format!("the clipboard picture is too large to paste ({width} × {height} pixels)"));
    };
    if Some(rgba.len()) != pixels.checked_mul(4) {
        return Err("the clipboard picture is damaged (its size doesn't match its pixels)".into());
    }
    let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else {
        return Err("the clipboard picture is too large to paste".into());
    };
    let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("the clipboard picture is damaged")?;
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| format!("couldn't read the clipboard picture: {e}"))?;
    Ok(png)
}

/// Whether a paste takes a `width` × `height` picture: the sides and pixels [`png_from_rgba`]
/// allows.
fn pastes(width: u32, height: u32) -> bool {
    let (w, h) = (width as usize, height as usize);
    w <= MAX_SIDE && h <= MAX_SIDE && w.checked_mul(h).is_some_and(|n| n <= MAX_PIXELS)
}

fn too_large_to_paste(width: u32, height: u32) -> ClipboardPicture {
    ClipboardPicture::Unreadable(format!("the clipboard picture is too large to paste ({width} × {height} pixels)"))
}

/// Whether the renderer can decode `bytes` within its budget (a 16-bit picture takes more than its pixel count says).
fn probe_fits(bytes: &[u8]) -> bool {
    wordcraft_geom::picture::probe(bytes).is_ok_and(|p| p.fits(wordcraft_geom::MAX_DECODED_BYTES))
}

/// An encoded picture the host read from the clipboard (the Windows "PNG" format), refused from
/// its header when a paste can't take its size, before anything decodes it (#3623).
pub fn encoded_picture(bytes: Vec<u8>) -> ClipboardPicture {
    match wordcraft_geom::picture::probe(&bytes).map(|p| (p.width, p.height)) {
        Ok((w, h)) if pastes(w, h) && probe_fits(&bytes) => ClipboardPicture::Encoded(bytes),
        Ok((w, h)) => too_large_to_paste(w, h),
        Err(e) => ClipboardPicture::Unreadable(e.to_string()),
    }
}

/// A DIB from the Windows clipboard (`CF_DIBV5`, `CF_DIB`) as pixels: its size is checked from
/// its header, then it is decoded within the decode budget. arboard decoded it with no limits
/// before anything was checked (#3623).
pub fn dib_picture(dib: Vec<u8>) -> ClipboardPicture {
    let p = match wordcraft_geom::picture::probe_dib(dib) {
        Ok(p) => p,
        Err(e) => return ClipboardPicture::Unreadable(e.to_string()),
    };
    if !pastes(p.width, p.height) {
        return too_large_to_paste(p.width, p.height);
    }
    match p.decode(wordcraft_geom::MAX_DECODED_BYTES) {
        Ok(img) => {
            let rgba = img.into_rgba8();
            ClipboardPicture::Pixels { width: rgba.width() as usize, height: rgba.height() as usize, rgba: rgba.into_raw() }
        }
        Err(e) => ClipboardPicture::Unreadable(e.to_string()),
    }
}

fn is_picture_file(path: &Path) -> bool {
    path.extension().and_then(std::ffi::OsStr::to_str).is_some_and(|e| IMAGE_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Pasted text that is only paths or `file://` addresses of picture files — what file managers
/// put on the clipboard as text when files are copied.
pub fn names_picture_files(text: &str) -> bool {
    if text.len() > 64 << 10 {
        return false;
    }
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).peekable();
    lines.peek().is_some()
        && lines.take(MAX_FILES + 1).enumerate().all(|(i, l)| {
            let path = l.strip_prefix("file://").unwrap_or(l);
            i < MAX_FILES && (l.starts_with("file://") || Path::new(path).is_absolute()) && is_picture_file(Path::new(path))
        })
}

/// Paste the picture on the system clipboard. `None` when there is none (or no clipboard
/// service): the caller pastes as usual.
pub(crate) fn paste(app: &mut WordApp) -> Option<Result<Value, String>> {
    insert(app, read(app)?)
}

/// Pictures copied as files (a file manager's Copy), pasted ahead of the text that copy also
/// leaves on the clipboard: Finder puts the file's *name* there, and pasting that name into the
/// document is not what Copy meant. `None` when the clipboard holds no copied files, or
/// none of them is a picture — so text that only looks like a file name still pastes as text.
pub(crate) fn paste_copied_files(app: &mut WordApp) -> Option<Result<Value, String>> {
    match read(app)? {
        picture @ ClipboardPicture::Files(_) => insert(app, picture),
        ClipboardPicture::Pixels { .. } | ClipboardPicture::Encoded(_) | ClipboardPicture::Unreadable(_) => None,
    }
}

/// Paste the clipboard's picture when it is one image (pixels or an encoded picture); `None`
/// for copied files, pixels or a picture that can't be read, or none: the caller pastes as usual.
pub(crate) fn paste_image(app: &mut WordApp) -> Option<Result<Value, String>> {
    let picture = match read(app)? {
        ClipboardPicture::Pixels { width, height, rgba } => ClipboardPicture::Encoded(png_from_rgba(width, height, rgba).ok()?),
        picture @ ClipboardPicture::Encoded(_) => picture,
        ClipboardPicture::Files(_) | ClipboardPicture::Unreadable(_) => return None,
    };
    insert(app, picture)
}

/// What the host reads from the clipboard, when it has a clipboard service at all.
fn read(app: &WordApp) -> Option<ClipboardPicture> {
    app.services.clipboard_picture.as_ref()?()
}

/// Insert `picture` (see [`paste`]): `None` when it holds nothing to insert.
fn insert(app: &mut WordApp, picture: ClipboardPicture) -> Option<Result<Value, String>> {
    let files = matches!(picture, ClipboardPicture::Files(_));
    let r = match picture {
        ClipboardPicture::Pixels { width, height, rgba } => match png_from_rgba(width, height, rgba) {
            Ok(png) => app.execute("insert.picture", json!({"data": wordcraft_engine::cmd::insert::base64_encode(&png)})),
            Err(e) => {
                log::warn!("clipboard picture: {e}");
                app.status(e.clone());
                Err(e)
            }
        },
        ClipboardPicture::Encoded(bytes) if bytes.len() as u64 > MAX_FILE_BYTES => {
            let e = "the clipboard picture is larger than 200 MB".to_string();
            app.status(e.clone());
            Err(e)
        }
        ClipboardPicture::Encoded(bytes) => app.execute("insert.picture", json!({"data": wordcraft_engine::cmd::insert::base64_encode(&bytes)})),
        ClipboardPicture::Unreadable(why) => {
            let e = format!("the picture on the clipboard couldn't be read: {why}");
            log::warn!("clipboard picture: {e}");
            app.status(e.clone());
            Err(e)
        }
        ClipboardPicture::Files(files) => {
            let files: Vec<PathBuf> = files.into_iter().filter(|p| is_picture_file(p)).take(MAX_FILES).collect();
            if files.is_empty() {
                return None;
            }
            let mut r = Err(String::new());
            for path in files {
                // A clipboard path can name a pipe or device that reports no length and never ends.
                let md = std::fs::metadata(&path).ok();
                let size = md.as_ref().map_or(0, |m| m.len());
                r = if md.as_ref().is_some_and(|m| !m.is_file()) {
                    let e = format!("{} is not a regular file", path.display());
                    app.status(e.clone());
                    Err(e)
                } else if size > MAX_FILE_BYTES {
                    let e = format!("{} is larger than 200 MB", path.display());
                    app.status(e.clone());
                    Err(e)
                } else {
                    app.execute("insert.picture", json!({"path": path.to_string_lossy()}))
                };
                app.wrap_inserted_picture(&r);
                if r.is_err() {
                    break;
                }
            }
            r
        }
    };
    // Each copied file took the setting as it went in; pixels are one picture.
    if !files {
        app.wrap_inserted_picture(&r);
    }
    // Selected once, after the last picture: a selected picture is replaced by the next insert.
    app.select_inserted_picture(&r);
    Some(r)
}

/// The picture on the system clipboard as PNG (or the first copied picture file's bytes), for
/// Paste Special to offer. `None` when there is none, or it is too large or unreadable.
pub(crate) fn clipboard_png(app: &WordApp) -> Option<Vec<u8>> {
    match app.services.clipboard_picture.as_ref()?()? {
        ClipboardPicture::Pixels { width, height, rgba } => png_from_rgba(width, height, rgba).ok(),
        ClipboardPicture::Encoded(bytes) => Some(bytes),
        ClipboardPicture::Files(files) => {
            let path = files.into_iter().take(MAX_FILES).find(|p| is_picture_file(p))?;
            read_picture_file(&path, MAX_FILE_BYTES.min(wordcraft_engine::cmd::paste::MAX_PICTURE_BYTES as u64 / 4 * 3))
        }
        ClipboardPicture::Unreadable(_) => None,
    }
}

/// The bytes of the regular file at `path` when it holds at most `limit` of them; `None` for
/// anything else, such as a device like `/dev/zero` that never ends (#3692). A file that says it
/// is larger is refused before any of it is read.
fn read_picture_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    wordcraft_engine::io::read_regular_file_within(path, limit)
}

/// Paste text naming copied picture files: insert the pictures when the clipboard holds those
/// files. False leaves the text to the usual paste.
pub(crate) fn paste_named_files(app: &mut WordApp, text: &str) -> bool {
    names_picture_files(text) && paste(app).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use wordcraft_engine::Session;

    fn app_with(picture: impl Fn() -> Option<ClipboardPicture> + 'static) -> WordApp {
        let services = Services { clipboard_picture: Some(Box::new(picture)), ..Default::default() };
        WordApp::new(Session::new(wordcraft_doc::Document::new()), services)
    }

    fn pictures(a: &mut WordApp) -> usize {
        a.session.run("arrange.selectionPane", &json!({})).unwrap().as_array().map(|x| x.len()).unwrap_or(0)
    }

    /// An app whose clipboard holds `text`, `html` and `rtf` (each when given) and `picture`.
    fn app_offering(text: Option<&str>, html: Option<&str>, rtf: Option<&str>, picture: impl Fn() -> Option<ClipboardPicture> + 'static) -> WordApp {
        let owned = |t: Option<&str>| t.map(str::to_string);
        let (text, html, rtf) = (owned(text), owned(html), owned(rtf));
        let services = Services {
            clipboard_text: Some(Box::new(move || text.clone())),
            clipboard_html: Some(Box::new(move || html.clone())),
            clipboard_rtf: Some(Box::new(move || rtf.clone())),
            clipboard_picture: Some(Box::new(picture)),
            ..Default::default()
        };
        let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), services);
        a.run("file.options", json!({"smartCutPaste": false})).unwrap();
        a
    }

    fn pixels() -> Option<ClipboardPicture> {
        Some(ClipboardPicture::Pixels { width: 4, height: 4, rgba: vec![200; 4 * 4 * 4] })
    }

    /// Pixels whose size doesn't match their bytes.
    fn malformed() -> Option<ClipboardPicture> {
        Some(ClipboardPicture::Pixels { width: 1, height: 1, rgba: vec![1, 0, 0, 0, 1, 0, 0, 0] })
    }

    fn body(a: &WordApp) -> String {
        a.session.doc.plain_text(wordcraft_doc::StoryRef::Body)
    }

    /// Rich formats that hold nothing to paste (an `img` linking to the web, an empty RTF) leave
    /// the clipboard's pixels to paste, one undo step.
    #[test]
    fn ordinary_paste_falls_back_to_pixels_when_rich_formats_have_no_content() {
        let linked_image = r#"<a href="https://example.test/"><img src="https://example.test/picture.png"></a>"#;
        for (html, rtf) in [(Some(linked_image), None), (None, Some(r"{\rtf1\ansi}"))] {
            let mut app = app_offering(None, html, rtf, pixels);
            let before = app.session.undo_depth();
            app.run("edit.paste", json!({})).unwrap();
            assert_eq!(pictures(&mut app), 1);
            assert_eq!(wordcraft_render::image_size(app.session.doc.media.values().next().unwrap()), Some((4, 4)));
            assert_eq!(app.session.undo_depth(), before + 1);
            app.run("edit.undo", json!({})).unwrap();
            assert_eq!(pictures(&mut app), 0);
            assert_eq!(app.session.undo_depth(), before);
        }
    }

    #[test]
    fn empty_rich_paste_distinguishes_unreadable_and_absent_bitmaps() {
        let empty_rtf = Some(r"{\rtf1\ansi}");
        let mut absent = app_offering(None, None, empty_rtf, || None);
        let before = absent.session.undo_depth();
        let nothing = crate::system_clipboard::nothing_to_paste(&absent);
        assert_eq!(absent.run("edit.paste", json!({})).unwrap_err(), nothing);
        assert_eq!(absent.session.undo_depth(), before);

        let mut unreadable = app_offering(None, None, empty_rtf, || Some(ClipboardPicture::Unreadable("malformed bitmap".into())));
        let before = unreadable.session.undo_depth();
        let error = unreadable.run("edit.paste", json!({})).unwrap_err();
        assert!(error.contains("malformed bitmap"), "{error}");
        assert_eq!(unreadable.status_msg.as_ref().map(|(m, _)| m.as_str()), Some(error.as_str()));
        assert_eq!(unreadable.session.undo_depth(), before);
        assert_eq!(pictures(&mut unreadable), 0);

        let mut with_text = app_offering(Some("usable text"), None, empty_rtf, || Some(ClipboardPicture::Unreadable("malformed bitmap".into())));
        with_text.run("edit.paste", json!({})).unwrap();
        assert_eq!(body(&with_text), "usable text");
        assert_eq!(pictures(&mut with_text), 0);
    }

    #[test]
    fn fallback_pixels_do_not_override_a_refused_paste() {
        let empty_rtf = Some(r"{\rtf1\ansi}");
        let mut app = app_offering(None, None, empty_rtf, pixels);
        app.session.doc.settings.protection = Some("readOnly".into());
        let err = app.run("edit.paste", json!({})).unwrap_err();
        assert!(err.contains("read only"), "{err}");
        assert_eq!(pictures(&mut app), 0);

        let mut app = app_offering(None, None, empty_rtf, pixels);
        app.run("insert.equation", json!({"linear": "abc"})).unwrap();
        assert!(app.session.math.is_some());
        assert!(app.run("edit.paste", json!({})).is_err());
        assert_eq!(pictures(&mut app), 0);
    }

    /// A browser's Copy Image: markup holding just the `img` and, as text, its address, alt
    /// text, title or a `srcset` address. The pixels paste, not the text.
    #[test]
    fn ordinary_paste_prefers_pixels_for_a_single_image_offer() {
        let url = "https://example.test/picture.png";
        let html = format!(r#"<meta http-equiv="content-type" content="text/html; charset=utf-8"><img src="{url}" alt="A &amp; B">"#);
        let url_and_alt = format!("{url}\r\nA & B");
        let title = "Picture title";
        let srcset_url = "https://example.test/picture-2x.png";
        let comma_srcset_url = "https://example.test/a,b.png";
        // A srcset URL with a space that is not ASCII whitespace is read whole (#8940).
        let nbsp_srcset_url = "https://example.test/a\u{a0}b.png";
        let offers = [
            (url, html.clone()),
            ("A & B", html.clone()),
            (&url_and_alt, html.clone()),
            (title, format!(r#"<img src="{url}" title="{title}">"#)),
            (srcset_url, format!(r#"<img src="{url}" srcset="{srcset_url} 2x">"#)),
            (comma_srcset_url, format!(r#"<img src="{url}" srcset="{comma_srcset_url} 2x">"#)),
            (nbsp_srcset_url, format!(r#"<img src="{url}" srcset="https://example.test/a&nbsp;b.png">"#)),
            // A srcset URL that ends with a non-breaking space, like the clipboard text beside it.
            ("https://example.test/a\u{a0}", format!(r#"<img src="{url}" srcset="https://example.test/a&nbsp; 2x">"#)),
        ];
        for (text, html) in offers {
            let mut app = app_offering(Some(text), Some(&html), None, pixels);
            app.run("edit.paste", json!({})).unwrap();
            assert_eq!(pictures(&mut app), 1, "clipboard text {text:?}");
            assert!(!body(&app).contains(text));
            app.run("edit.undo", json!({})).unwrap();
            assert_eq!(pictures(&mut app), 0);
        }

        let false_match = "b.png";
        let html = format!(r#"<img src="{url}" srcset="{comma_srcset_url} 2x">"#);
        let mut app = app_offering(Some(false_match), Some(&html), None, pixels);
        app.run("edit.paste", json!({})).unwrap();
        assert_eq!(pictures(&mut app), 0);
        assert_eq!(body(&app), false_match);
    }

    #[test]
    fn single_image_offer_with_rtf_prefers_readable_pixels() {
        let url = "https://example.test/picture.png";
        let html = format!(r#"<img src="{url}">"#);
        let rtf = r"{\rtf1\ansi Image fallback}";
        let mut app = app_offering(Some(url), Some(&html), Some(rtf), pixels);
        app.run("edit.paste", json!({})).unwrap();
        assert_eq!(pictures(&mut app), 1);

        let mut app = app_offering(Some(url), Some(&html), Some(rtf), malformed);
        app.run("edit.paste", json!({})).unwrap();
        assert_eq!(pictures(&mut app), 0);
        assert_eq!(body(&app), "Image fallback");
    }

    #[test]
    fn ordinary_paste_preserves_urls_rich_selections_and_unreadable_images() {
        let url = "https://example.test/picture.png";
        let img = format!(r#"<img src="{url}">"#);
        let rich = format!("<p><strong>Caption</strong>{img}</p>");
        let bad = malformed as fn() -> Option<ClipboardPicture>;
        let good = pixels as fn() -> Option<ClipboardPicture>;
        for (markup, bitmap, text, expected) in
            [(None, good, url, url), (Some(rich.as_str()), good, "Caption", "Caption"), (Some(img.as_str()), bad, url, url)]
        {
            let mut app = app_offering(Some(text), markup, None, bitmap);
            app.run("edit.paste", json!({})).unwrap();
            assert_eq!(pictures(&mut app), 0);
            assert_eq!(body(&app), expected);
        }
    }

    /// Paste with only a picture on the clipboard inserts it at its natural size, one undo step.
    #[test]
    fn paste_inserts_clipboard_pixels() {
        let mut a = app_with(|| Some(ClipboardPicture::Pixels { width: 40, height: 20, rgba: vec![200; 40 * 20 * 4] }));
        let r = a.run("edit.paste", json!({})).unwrap();
        // 96 ppi: 40 × 20 px is 30 × 15 pt.
        assert_eq!((r["width"].as_f64(), r["height"].as_f64()), (Some(30.0), Some(15.0)));
        assert_eq!(pictures(&mut a), 1);
        let media = a.session.doc.media.values().next().unwrap();
        assert_eq!(wordcraft_render::image_size(media), Some((40, 20)));
        a.run("edit.undo", json!({})).unwrap();
        assert_eq!(pictures(&mut a), 0);
        // Pasted text that names picture files only becomes pictures when files were copied.
        // `/tmp/…` has no drive, so it isn't absolute on Windows.
        let abs = if cfg!(windows) { r"C:\tmp\b.JPG" } else { "/tmp/b.JPG" };
        assert!(names_picture_files(&format!("file:///home/me/shot%201.png\n{abs}\n")));
        assert!(!names_picture_files("see /tmp/b.png") && !names_picture_files("notes.txt") && !names_picture_files(""));
    }

    /// A BITMAPV5HEADER DIB of 32-bit `BI_RGB` pixels (bottom-up) with an alpha mask, as Windows
    /// programs put one on the clipboard.
    fn dib(w: i32, h: i32, pixels: &[[u8; 4]]) -> Vec<u8> {
        let mut d = vec![0u8; 124];
        d[0..4].copy_from_slice(&124u32.to_le_bytes());
        d[4..8].copy_from_slice(&w.to_le_bytes());
        d[8..12].copy_from_slice(&h.to_le_bytes());
        d[12..14].copy_from_slice(&1u16.to_le_bytes());
        d[14..16].copy_from_slice(&32u16.to_le_bytes());
        d[52..56].copy_from_slice(&0xFF00_0000u32.to_le_bytes());
        d.extend(pixels.iter().flatten());
        d
    }

    /// #3623: what the Windows clipboard holds is checked from its header before it is decoded.
    #[test]
    fn windows_clipboard_pictures_are_checked_from_their_headers() {
        let mut png = Vec::new();
        image::RgbaImage::new(3, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert!(matches!(encoded_picture(png.clone()), ClipboardPicture::Encoded(b) if b == png));
        let mut wide = Vec::new();
        image::GrayImage::new(20_000, 1).write_to(&mut std::io::Cursor::new(&mut wide), image::ImageFormat::Png).unwrap();
        assert!(matches!(encoded_picture(wide), ClipboardPicture::Unreadable(e) if e.contains("too large")));
        assert!(matches!(encoded_picture(b"not a picture".to_vec()), ClipboardPicture::Unreadable(_)));
        // 8000 × 6000 passes the pixel limits, but 16-bit RGBA needs 12 bytes a pixel to decode.
        let mut big = Vec::new();
        image::DynamicImage::ImageRgba16(image::ImageBuffer::new(1, 1))
            .write_to(&mut std::io::Cursor::new(&mut big), image::ImageFormat::Png)
            .unwrap();
        big[16..20].copy_from_slice(&8000u32.to_be_bytes());
        big[20..24].copy_from_slice(&6000u32.to_be_bytes());
        let mut crc = 0xFFFF_FFFFu32;
        for &b in &big[12..29] {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 == 1 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
            }
        }
        big[29..33].copy_from_slice(&(!crc).to_be_bytes());
        assert!(matches!(encoded_picture(big), ClipboardPicture::Unreadable(e) if e.contains("too large")));
        // BGRA in memory: a half-transparent red pixel and an opaque blue one.
        let ClipboardPicture::Pixels { width, height, rgba } = dib_picture(dib(2, 1, &[[0, 0, 255, 128], [255, 0, 0, 255]])) else {
            panic!("pixels")
        };
        assert_eq!((width, height, rgba), (2, 1, vec![255, 0, 0, 128, 0, 0, 255, 255]));
        // A header claiming 60000 × 60000 over no pixels is refused unread.
        assert!(matches!(dib_picture(dib(60_000, 60_000, &[])), ClipboardPicture::Unreadable(e) if e.contains("too large")));
        assert!(matches!(dib_picture(vec![0; 10]), ClipboardPicture::Unreadable(_)));
        // And a DIB pastes as a picture.
        let mut a = app_with(|| Some(dib_picture(dib(2, 2, &[[9, 9, 9, 255]; 4]))));
        a.run("edit.paste", json!({})).unwrap();
        assert_eq!(pictures(&mut a), 1);
    }

    /// Hostile clipboard sizes are refused without inserting anything (or allocating for them).
    #[test]
    fn hostile_clipboard_pictures_are_refused() {
        assert!(png_from_rgba(100_000, 1, vec![0; 400_000]).is_err());
        assert!(png_from_rgba(usize::MAX, 2, Vec::new()).is_err());
        assert!(png_from_rgba(10_000, 10_000, Vec::new()).is_err());
        assert!(png_from_rgba(4, 4, vec![0; 63]).is_err());
        assert!(png_from_rgba(0, 4, Vec::new()).is_err());
        let mut a = app_with(|| Some(ClipboardPicture::Pixels { width: 1 << 40, height: 1 << 40, rgba: Vec::new() }));
        assert!(a.run("edit.paste", json!({})).is_err());
        assert_eq!(pictures(&mut a), 0);
        // Copied files that aren't pictures leave Paste to the usual clipboard.
        let mut a = app_with(|| Some(ClipboardPicture::Files(vec![PathBuf::from("/tmp/notes.txt")])));
        assert_eq!(a.run("edit.paste", json!({})).unwrap_err(), "the clipboard is empty");
    }

    /// The ribbon and context-menu Paste commands send no text; the system clipboard's text is
    /// pasted, as Ctrl+V pastes it, even with a picture copied alongside (#584).
    #[test]
    fn paste_without_text_reads_the_system_clipboard() {
        let services = Services {
            clipboard_text: Some(Box::new(|| Some("outside".to_string()))),
            clipboard_picture: Some(Box::new(|| Some(ClipboardPicture::Pixels { width: 4, height: 4, rgba: vec![200; 4 * 4 * 4] }))),
            ..Default::default()
        };
        let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), services);
        // Pastes land against other words; smart cut and paste spacing has its own tests.
        a.run("file.options", json!({"smartCutPaste": false})).unwrap();
        a.run("edit.paste", json!({})).unwrap();
        a.run("edit.pasteText", json!({})).unwrap();
        a.run("edit.pasteMerge", json!({})).unwrap();
        assert_eq!(pictures(&mut a), 0);
        let focus = a.session.sel.focus.clone();
        assert_eq!(a.session.doc.para_at(&focus).map(|p| p.text.clone()), Some("outside".repeat(3)));
        // Paste Special offers the clipboard's text too.
        let r = a.run("edit.pasteSpecial", json!({})).unwrap();
        assert!(r["formats"].as_array().is_some_and(|f| f.iter().any(|x| x["id"] == "text")), "{r}");
    }

    /// Ribbon Paste after copying a picture file in a file manager inserts the picture, not its
    /// path, as Ctrl+V does.
    #[test]
    fn ribbon_paste_of_copied_picture_files_inserts_them() {
        let path = std::env::temp_dir().join(format!("wc-ribbon-paste-{}.png", std::process::id()));
        std::fs::write(&path, png_from_rgba(4, 4, vec![200; 4 * 4 * 4]).unwrap()).unwrap();
        let (text, file) = (path.to_string_lossy().into_owned(), path.clone());
        let services = Services {
            clipboard_text: Some(Box::new(move || Some(text.clone()))),
            clipboard_picture: Some(Box::new(move || Some(ClipboardPicture::Files(vec![file.clone()])))),
            ..Default::default()
        };
        let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), services);
        let r = a.run("edit.paste", json!({}));
        let _ = std::fs::remove_file(&path);
        r.unwrap();
        assert_eq!(pictures(&mut a), 1);
        let focus = a.session.sel.focus.clone();
        assert_eq!(a.session.doc.para_at(&focus).map(|p| p.text.contains("wc-ribbon-paste")), Some(false));
    }

    /// A pasted picture is selected, with handles, as one inserted from Insert › Pictures is
    /// (#965); pasting several copied picture files keeps them all and selects the last.
    #[test]
    fn pasted_pictures_are_selected() {
        let mut a = app_with(|| Some(ClipboardPicture::Pixels { width: 4, height: 4, rgba: vec![200; 4 * 4 * 4] }));
        a.run("edit.paste", json!({})).unwrap();
        assert!(!a.session.sel.is_collapsed() && crate::objects::selected(&a).is_some(), "pixels: the pasted picture is selected");
        let dir = std::env::temp_dir().join(format!("wc-paste-965-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<PathBuf> = (0..2).map(|i| dir.join(format!("{i}.png"))).collect();
        for f in &files {
            std::fs::write(f, png_from_rgba(4, 4, vec![200; 4 * 4 * 4]).unwrap()).unwrap();
        }
        let mut a = app_with(move || Some(ClipboardPicture::Files(files.clone())));
        let r = a.run("edit.paste", json!({}));
        let _ = std::fs::remove_dir_all(&dir);
        r.unwrap();
        assert_eq!(pictures(&mut a), 2, "files: both pictures are kept");
        assert!(!a.session.sel.is_collapsed() && crate::objects::selected(&a).is_some(), "files: the last picture is selected");
    }

    /// Paste Special reads a copied picture file only when it is a regular file within the limit:
    /// a folder, a device such as `/dev/zero` (length 0, never ends) or an oversized file offers
    /// nothing instead of reading to end of file (#3692).
    #[test]
    fn paste_special_reads_only_regular_picture_files() {
        let dir = std::env::temp_dir().join(format!("wc-paste-special-3692-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("folder.png")).unwrap();
        let png = png_from_rgba(4, 4, vec![200; 4 * 4 * 4]).unwrap();
        std::fs::write(dir.join("ok.png"), &png).unwrap();
        let big = std::fs::File::create(dir.join("big.png")).unwrap();
        big.set_len(MAX_FILE_BYTES + 1).unwrap();
        drop(big);
        #[cfg(unix)]
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero.png")).unwrap();
        let offered = |name: &str| {
            let path = dir.join(name);
            clipboard_png(&app_with(move || Some(ClipboardPicture::Files(vec![path.clone()]))))
        };
        assert_eq!(offered("ok.png"), Some(png.clone()));
        assert_eq!(offered("folder.png"), None);
        assert_eq!(offered("big.png"), None);
        #[cfg(unix)]
        assert_eq!(offered("zero.png"), None);
        assert_eq!(read_picture_file(&dir.join("ok.png"), png.len() as u64 - 1), None, "one byte over the limit");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
