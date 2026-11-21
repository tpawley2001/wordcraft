//! Update Fields work as the number of textual REF fields and their bookmarks grows (#3620).

use super::update_fields;
use crate::Session;
use wordcraft_doc::{Block, InlineObject, Paragraph, props::CharProps};

/// A body of `n` bookmarked target paragraphs followed by `n` stale REF fields, one per target.
fn session(n: usize) -> Session {
    let props = CharProps::default();
    let mut doc = wordcraft_doc::Document::new();
    doc.body.clear();
    for i in 0..n {
        let name = format!("Target{i}");
        let mut p = Paragraph::new();
        p.insert_text(0, &format!("Target text {i}"), &props).unwrap();
        p.insert_object(0, InlineObject::BookmarkStart { name: name.clone() }, &props).unwrap();
        p.insert_object(p.len(), InlineObject::BookmarkEnd { name }, &props).unwrap();
        doc.body.push(Block::Para(p).into());
    }
    for i in 0..n {
        let mut p = Paragraph::default();
        let field = InlineObject::Field {
            instr: format!("REF Target{i}"),
            result: "stale".into(),
            locked: false,
            dirty: true,
            code: false,
            form: String::new(),
            code_paras: None,
        };
        p.insert_object(0, field, &props).unwrap();
        doc.body.push(Block::Para(p).into());
    }
    Session::new(doc)
}

/// The thread's CPU time so far, in nanoseconds, where the system reports it.
fn cpu_ns() -> Option<u64> {
    std::fs::read_to_string("/proc/thread-self/schedstat").ok()?.split_whitespace().next()?.parse().ok()
}

/// 8x the bookmarks and REF fields take about 8x the CPU, not 64x: each REF finds its bookmark
/// without listing every bookmark in the document again. Compares CPU time of two sizes, so a
/// loaded machine slows both alike.
#[test]
fn many_ref_bookmarks_scale_linearly() {
    let measure = |n: usize| {
        let mut s = session(n);
        let before = cpu_ns();
        update_fields(&mut s).unwrap();
        let after = cpu_ns();
        let results: Vec<String> = s
            .doc
            .body
            .iter()
            .skip(n)
            .filter_map(|b| match &**b {
                Block::Para(p) => p.objects.iter().find_map(|o| match o {
                    InlineObject::Field { result, .. } => Some(result.clone()),
                    _ => None,
                }),
                _ => None,
            })
            .collect();
        assert_eq!(results.len(), n);
        for (i, r) in results.iter().enumerate() {
            assert_eq!(r, &format!("Target text {i}"));
        }
        match (before, after) {
            (Some(a), Some(b)) if b > a => Some((b - a) as f64 * 1e-9),
            _ => None,
        }
    };
    let (Some(small), Some(big)) = (measure(500), measure(4_000)) else {
        eprintln!("Many REF bookmarks: CPU counter unavailable; results checked, scaling not measured");
        return;
    };
    eprintln!("Many REF bookmarks: small={small:.6}s big={big:.6}s ratio={:.2}", big / small);
    assert!(big < small * 24.0 + 0.005, "8x REF fields must not list every bookmark per field: {small:.6}s -> {big:.6}s");
}
