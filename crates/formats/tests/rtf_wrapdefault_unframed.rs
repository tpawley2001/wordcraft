//! RTF import: `\wrapdefault` on its own (Word writes it on almost every paragraph) doesn't frame a
//! paragraph; a position or size word does (RTF 1.9.1, Positioned Objects and Frames).

use wordcraft_doc::{Block, Document, Paragraph};
use wordcraft_formats::rtf::import;

fn doc(body: &str) -> Document {
    let rtf = format!("{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0\\froman Times New Roman;}}}}{body}}}");
    import(rtf.as_bytes()).expect("imports")
}

fn body_paras(d: &Document) -> Vec<&Paragraph> {
    d.body.iter().filter_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None }).collect()
}

fn para_with<'a>(d: &'a Document, text: &str) -> &'a Paragraph {
    body_paras(d).into_iter().find(|p| p.plain_text() == text).unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

#[test]
fn wrapdefault_alone_leaves_a_body_paragraph_unframed() {
    let d = doc(r"\pard\plain\ltrpar\ql\li0\ri0\widctlpar\wrapdefault\aspalpha\aspnum\faauto\adjustright\rin0\lin0\itap0 Text\par");
    assert_eq!(para_with(&d, "Text").props.frame, None);
}

#[test]
fn wrapdefault_alone_leaves_a_table_cell_paragraph_unframed() {
    let d = doc(r"\pard\plain BEFORE\par\trowd\cellx2000\cellx4000\pard\intbl\wrapdefault A\cell B\cell\row\pard\plain AFTER\par");
    let t = d.body.iter().find_map(|b| if let Block::Table(t) = &**b { Some(t) } else { None }).expect("a table");
    let cell = &t.rows[0].cells[0];
    let p = cell.blocks.iter().find_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None }).expect("a cell paragraph");
    assert_eq!(p.plain_text(), "A");
    assert_eq!(p.props.frame, None);
    assert_eq!(para_with(&d, "BEFORE").props.frame, None);
}

#[test]
fn a_placed_paragraph_is_still_framed_whichever_order_the_words_come() {
    for body in [r"\pard\wrapdefault\phmrg\pvpara\posx1440\absw2880 F\par", r"\pard\phmrg\pvpara\posx1440\absw2880\wrapdefault F\par"] {
        let d = doc(body);
        let f = para_with(&d, "F").props.frame.clone().unwrap_or_else(|| panic!("framed: {body}"));
        assert_eq!(&*f.wrap, "auto", "{body}");
        assert_eq!(f.w, Some(144.0), "{body}");
    }
}

#[test]
fn other_wrap_words_on_a_placed_paragraph_are_kept() {
    let d = doc(r"\pard\phmrg\pvpara\posx1440\absw2880\wraparound F\par");
    let f = para_with(&d, "F").props.frame.clone().expect("framed");
    assert_eq!(&*f.wrap, "around");
}
