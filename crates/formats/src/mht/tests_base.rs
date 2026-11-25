//! #7249: pictures named relative to the page's `<base href>` (RFC 2557 §5; the base element
//! itself resolved against the page's `Content-Location`) are found among the message's parts.

use super::import;

const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

/// A message whose page (at `https://example.invalid/reports/index.html`) has `head` and the
/// body `<img src="{src}">`, with one picture at `https://example.invalid/assets/bands.png`.
fn message(head: &str, src: &str) -> String {
    format!(
        "MIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=b\r\n\r\n\
         --b\r\nContent-Location: https://example.invalid/reports/index.html\r\nContent-Type: text/html\r\n\r\n\
         <html><head>{head}</head><body><p>x <img src=\"{src}\" alt=\"Attachment\" width=\"10\" height=\"10\"></p></body></html>\r\n\
         --b\r\nContent-Location: https://example.invalid/assets/bands.png\r\nContent-Transfer-Encoding: base64\r\nContent-Type: image/png\r\n\r\n{PNG_1X1}\r\n--b--\r\n"
    )
}

fn pictures(head: &str, src: &str) -> usize {
    import(message(head, src).as_bytes()).media.len()
}

#[test]
fn an_absolute_base_href_resolves_relative_pictures() {
    assert_eq!(pictures(r#"<base href="https://example.invalid/assets/">"#, "bands.png"), 1);
    assert_eq!(pictures(r#"<base href="https://example.invalid/assets/index.html">"#, "bands.png"), 1, "base file name dropped");
    assert_eq!(pictures(r#"<base href="https://example.invalid/other/">"#, "../assets/bands.png"), 1);
}

#[test]
fn a_relative_base_href_resolves_against_the_page_location() {
    assert_eq!(pictures(r#"<base href="../assets/">"#, "bands.png"), 1);
    assert_eq!(pictures(r#"<base href="/assets/">"#, "bands.png"), 1);
}

#[test]
fn tag_and_attribute_case_and_quoting_do_not_matter() {
    assert_eq!(pictures("<BASE HREF='https://example.invalid/assets/'>", "bands.png"), 1);
    assert_eq!(pictures("<base href=https://example.invalid/assets/>", "bands.png"), 1);
    assert_eq!(pictures(r#"<base target="_blank" href="https://example.invalid/assets/" />"#, "bands.png"), 1);
}

#[test]
fn the_first_base_with_an_href_wins_and_comments_do_not_count() {
    let head = r#"<base target="_blank"><base href="https://example.invalid/assets/"><base href="https://example.invalid/other/">"#;
    assert_eq!(pictures(head, "bands.png"), 1);
    let head = r#"<!-- <base href="https://example.invalid/other/"> --><base href="https://example.invalid/assets/">"#;
    assert_eq!(pictures(head, "bands.png"), 1);
}

#[test]
fn without_a_base_the_page_location_is_used_as_before() {
    // The picture is in assets/, the page in reports/: a bare name there misses it.
    assert_eq!(pictures("", "bands.png"), 0);
    assert_eq!(pictures("", "../assets/bands.png"), 1);
    // An absolute source ignores the base.
    assert_eq!(pictures(r#"<base href="https://example.invalid/other/">"#, "https://example.invalid/assets/bands.png"), 1);
}

#[test]
fn many_base_tags_without_href_stay_fast() {
    let head = "<base target=x>".repeat(200_000);
    let started = std::time::Instant::now();
    assert_eq!(pictures(&head, "bands.png"), 0);
    assert!(started.elapsed() < std::time::Duration::from_secs(20), "{:?}", started.elapsed());
}
