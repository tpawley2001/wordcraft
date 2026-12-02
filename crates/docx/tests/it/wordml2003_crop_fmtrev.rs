//! Word 2003 XML keeps picture crops (`v:imagedata` cropleft/croptop/cropright/cropbottom, #7360,
//! and the same attributes in DOCX legacy pictures, #7246) and tracked formatting changes
//! (`aml:annotation w:type="Word.Formatting"`, #7363).

use std::sync::Arc;

use wordcraft_doc::props::{Align, CharProps, PropChange};
use wordcraft_doc::table::{Cell, Table};
use wordcraft_doc::{Block, Document, InlineObject, Paragraph, Revision, RevisionKind, para_block};
use wordcraft_docx::{read_xml, write_wordml2003};

fn tiny_png() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(4, 3, |x, y| image::Rgba([x as u8 * 60, y as u8 * 90, 200, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn picture_doc(crops: &[[f32; 4]]) -> Document {
    let mut d = Document::new();
    let key = d.add_media(tiny_png(), "png");
    d.body = crops
        .iter()
        .map(|crop| {
            let mut p = Paragraph::new();
            let pic = InlineObject::Image {
                media: key.clone(),
                w: 40.0,
                h: 30.0,
                alt: "bands".into(),
                float: Default::default(),
                crop: *crop,
                fx: Default::default(),
                ole: None,
            };
            p.insert_object(0, pic, &CharProps::default()).unwrap();
            para_block(p)
        })
        .collect();
    d
}

fn crops(doc: &Document) -> Vec<[f32; 4]> {
    doc.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| if let InlineObject::Image { crop, .. } = o { Some(*crop) } else { None })
        .collect()
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
}

/// The `v:imagedata` elements of a written file, in order.
fn imagedata(xml: &str) -> Vec<String> {
    xml.match_indices("<v:imagedata").map(|(i, _)| xml[i..].split_once("/>").map(|(a, _)| a.to_string()).unwrap_or_default()).collect()
}

#[test]
fn picture_crop_is_written_as_vml_crop_attributes() {
    let d = picture_doc(&[[0.125, 0.05, 0.25, 0.1], [0.0, 0.0, 0.5, 0.0], [0.0; 4]]);
    let xml = String::from_utf8(write_wordml2003(&d).expect("write")).unwrap();
    let data = imagedata(&xml);
    assert_eq!(data.len(), 3, "{xml}");
    for want in [r#"cropleft="8192f""#, r#"croptop="3277f""#, r#"cropright="16384f""#, r#"cropbottom="6554f""#] {
        assert!(data[0].contains(want), "first picture lacks {want}: {}", data[0]);
    }
    assert!(data[1].contains(r#"cropright="32768f""#), "{}", data[1]);
    for side in ["cropleft", "croptop", "cropbottom"] {
        assert!(!data[1].contains(side), "zero side {side} written: {}", data[1]);
    }
    assert!(!data[2].contains("crop"), "uncropped picture got crop attributes: {}", data[2]);
}

#[test]
fn picture_crop_round_trips_through_2003_xml() {
    let want = [[0.125, 0.05, 0.25, 0.1], [0.0, 0.0, 0.5, 0.0], [0.0; 4]];
    let xml = write_wordml2003(&picture_doc(&want)).expect("write");
    let got = crops(&read_xml(&xml).expect("read"));
    assert_eq!(got.len(), 3);
    for (g, w) in got.iter().zip(want) {
        assert!(near(*g, w), "{g:?} vs {w:?}");
    }
}

#[test]
fn vml_crop_attributes_are_read_in_both_notations_and_clamped() {
    // A 2003 file is read through the DOCX reader's VML path: the same code reads DOCX legacy pictures (#7246).
    let base = String::from_utf8(write_wordml2003(&picture_doc(&[[0.0; 4], [0.0; 4], [0.0; 4]])).unwrap()).unwrap();
    let sets = [
        r#"cropleft="8192f" cropright="16384f" croptop="3277f" cropbottom="6554f" "#,
        r#"cropleft="0.25" "#,
        r#"cropleft="9999999f" croptop="junk" "#,
    ];
    let mut out = String::new();
    let mut rest = base.as_str();
    for s in sets {
        let (head, tail) = rest.split_once("<v:imagedata ").expect("three pictures");
        out.push_str(head);
        out.push_str("<v:imagedata ");
        out.push_str(s);
        rest = tail;
    }
    out.push_str(rest);
    let got = crops(&read_xml(out.as_bytes()).expect("read"));
    let want = [[0.125, 0.05, 0.25, 0.1], [0.25, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]];
    assert_eq!(got.len(), 3);
    for (g, w) in got.iter().zip(want) {
        assert!(near(*g, w), "{g:?} vs {w:?}");
    }
}

fn fmt_doc() -> Document {
    let mut d = Document::new();
    for (who, date) in [("Ann", "2024-01-02T03:04:00Z"), ("Bo", "2024-02-03T04:05:00Z"), ("Cy", "2024-03-04T05:06:00Z")] {
        d.revisions.push(Revision { kind: RevisionKind::Format, author: who.into(), date: date.into(), move_name: None, date_utc: None });
    }
    let run = CharProps {
        bold: Some(true),
        fmt_change: PropChange::boxed(0, CharProps { italic: Some(true), ..Default::default() }),
        ..Default::default()
    };
    let mut p = Paragraph::with_text("Changed words", run);
    p.props.align = Some(Align::Center);
    let mut old = p.props.clone();
    old.align = Some(Align::Right);
    old.fmt_change = None;
    p.props.fmt_change = PropChange::boxed(1, old);
    let mut t = Table::new(1, 2, 200.0);
    t.rows[0].cells[0] = Cell::with_text("A1");
    t.rows[0].cells[1] = Cell::with_text("B1");
    let mut old_row = t.rows[0].props.clone();
    old_row.cant_split = true;
    t.rows[0].props.fmt_change = PropChange::boxed(2, old_row);
    d.body = vec![para_block(p), Arc::new(Block::Table(t)), para_block(Paragraph::new())];
    d
}

/// The `aml:annotation` elements of type Word.Formatting, whole (with their content).
fn formatting_annotations(xml: &str) -> Vec<String> {
    xml.match_indices("<aml:annotation")
        .filter_map(|(i, _)| {
            let rest = &xml[i..];
            let head = &rest[..rest.find('>')?];
            if !head.contains(r#"w:type="Word.Formatting""#) {
                return None;
            }
            let end = if head.ends_with('/') { head.len() + 1 } else { rest.find("</aml:annotation>")? + "</aml:annotation>".len() };
            Some(rest[..end].to_string())
        })
        .collect()
}

#[test]
fn tracked_formatting_changes_are_written_as_formatting_annotations() {
    let xml = String::from_utf8(write_wordml2003(&fmt_doc()).expect("write")).unwrap();
    assert!(!xml.contains("PrChange"), "ECMA-376 change elements are not 2003 vocabulary");
    let anns = formatting_annotations(&xml);
    assert_eq!(anns.len(), 3, "{xml}");
    let run = anns.iter().find(|a| a.contains(r#"aml:author="Ann""#)).expect("run change");
    assert!(run.contains(r#"aml:createdate="2024-01-02T03:04:00Z""#), "{run}");
    assert!(run.contains("<aml:content><w:rPr><w:i"), "old run formatting in the content: {run}");
    let para = anns.iter().find(|a| a.contains(r#"aml:author="Bo""#)).expect("paragraph change");
    assert!(para.contains("<w:pPr>") && para.contains(r#"<w:jc w:val="right"/>"#), "{para}");
    assert!(anns.iter().any(|a| a.contains(r#"aml:author="Cy""#)), "row change");
    // Each annotation sits inside the property element it revises.
    let at = |needle: &str| xml.find(needle).unwrap();
    let ann_ann = at(r#"aml:author="Ann""#);
    assert!(xml[..ann_ann].rfind("<w:rPr>") > xml[..ann_ann].rfind("</w:rPr>"), "run change inside w:rPr");
    let ann_bo = at(r#"aml:author="Bo""#);
    assert!(xml[..ann_bo].rfind("<w:pPr>") > xml[..ann_bo].rfind("</w:pPr>"), "paragraph change inside w:pPr");
    let ann_cy = at(r#"aml:author="Cy""#);
    assert!(xml[..ann_cy].rfind("<w:trPr>") > xml[..ann_cy].rfind("</w:trPr>"), "row change inside w:trPr");
}

#[test]
fn tracked_formatting_changes_round_trip_through_2003_xml() {
    let back = read_xml(&write_wordml2003(&fmt_doc()).expect("write")).expect("read");
    let p = back.body.iter().find_map(|b| b.as_para()).expect("paragraph");
    let run = p.props_at(0);
    assert_eq!(run.bold, Some(true));
    let ch = run.fmt_change.as_ref().expect("run change kept");
    assert_eq!(ch.old.italic, Some(true));
    let rev = &back.revisions[ch.rev as usize];
    assert_eq!((rev.kind, rev.author.as_str(), rev.date.as_str()), (RevisionKind::Format, "Ann", "2024-01-02T03:04:00Z"));
    let pch = p.props.fmt_change.as_ref().expect("paragraph change kept");
    assert_eq!(pch.old.align, Some(Align::Right));
    assert_eq!(back.revisions[pch.rev as usize].author, "Bo");
    let t = back.body.iter().find_map(|b| if let Block::Table(t) = b.as_ref() { Some(t) } else { None }).expect("table");
    let rch = t.rows[0].props.fmt_change.as_ref().expect("row change kept");
    assert!(rch.old.cant_split);
    assert_eq!(back.revisions[rch.rev as usize].author, "Cy");
}

#[test]
fn a_formatting_annotation_without_content_reads_as_a_change_from_nothing() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:wordDocument xmlns:w="http://schemas.microsoft.com/office/word/2003/wordml" xmlns:aml="http://schemas.microsoft.com/aml/2001/core">
<w:body><w:p><w:r><w:rPr><w:b/><aml:annotation aml:id="5" w:type="Word.Formatting" aml:author="Di"/></w:rPr><w:t>Bold now</w:t></w:r></w:p></w:body>
</w:wordDocument>"#;
    let d = read_xml(xml.as_bytes()).expect("read");
    let p = d.body.iter().find_map(|b| b.as_para()).expect("paragraph");
    let run = p.props_at(0);
    assert_eq!(run.bold, Some(true));
    let ch = run.fmt_change.as_ref().expect("change kept");
    assert_eq!(ch.old.bold, None);
    assert_eq!(d.revisions[ch.rev as usize].author, "Di");
}
