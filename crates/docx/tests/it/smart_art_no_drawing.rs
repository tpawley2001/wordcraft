//! A SmartArt diagram saved with its data, layout, style and colour parts but no ready-made drawing
//! (`dsp:drawing`), as other programs write it, is laid out from its data with WordCraft's nearest
//! built-in layout (Word lays such a diagram out and draws it), stays read-only and is saved as read.

use std::io::Read;
use std::sync::Arc;

use wordcraft_doc::graphic::{Graphic, GraphicItem};
use wordcraft_doc::{Document, InlineObject};

use super::fixtures::zip;

const NS: &str = "http://schemas.openxmlformats.org/";

/// Node points `(model id, text)` and `parOf` connections `(parent, child, order)` under the doc point "0".
fn data_xml(nodes: &[(String, String)], cxns: &[(String, String, usize)], lo: &str) -> String {
    let mut pts = format!(
        r#"<dgm:pt modelId="0" type="doc"><dgm:prSet loTypeId="urn:microsoft.com/office/officeart/2005/8/layout/{lo}"/><dgm:spPr/><dgm:t><a:bodyPr/><a:p><a:endParaRPr/></a:p></dgm:t></dgm:pt>"#
    );
    for (id, text) in nodes {
        pts.push_str(&format!(r#"<dgm:pt modelId="{id}"><dgm:prSet/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>{text}</a:t></a:r></a:p></dgm:t></dgm:pt>"#));
        pts.push_str(&format!(r#"<dgm:pt modelId="p{id}" type="pres"><dgm:prSet presAssocID="{id}"/><dgm:spPr/></dgm:pt>"#));
    }
    let cx: String = cxns
        .iter()
        .enumerate()
        .map(|(i, (s, d, o))| format!(r#"<dgm:cxn modelId="c{i}" srcId="{s}" destId="{d}" srcOrd="{o}" destOrd="0"/>"#))
        .collect();
    format!(
        r#"<dgm:dataModel xmlns:dgm="{NS}drawingml/2006/diagram" xmlns:a="{NS}drawingml/2006/main"><dgm:ptLst>{pts}</dgm:ptLst><dgm:cxnLst>{cx}</dgm:cxnLst><dgm:bg/><dgm:whole/></dgm:dataModel>"#
    )
}

fn layout_xml(lo: &str) -> String {
    format!(
        r#"<dgm:layoutDef xmlns:dgm="{NS}drawingml/2006/diagram" uniqueId="urn:microsoft.com/office/officeart/2005/8/layout/{lo}"><dgm:layoutNode name="root"/></dgm:layoutDef>"#
    )
}

fn package(data: &str, lo: &str) -> Vec<u8> {
    let frame = format!(
        r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="5486400" cy="3200400"/><wp:docPr id="1" name="Diagram 1"/><a:graphic><a:graphicData uri="{NS}drawingml/2006/diagram"><dgm:relIds r:dm="rId1" r:lo="rId2" r:qs="rId3" r:cs="rId4"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    );
    let doc = format!(
        r#"<w:document xmlns:w="{NS}wordprocessingml/2006/main" xmlns:r="{NS}officeDocument/2006/relationships" xmlns:wp="{NS}drawingml/2006/wordprocessingDrawing" xmlns:a="{NS}drawingml/2006/main" xmlns:dgm="{NS}drawingml/2006/diagram"><w:body>{frame}<w:p><w:r><w:t>After</w:t></w:r></w:p><w:sectPr/></w:body></w:document>"#
    );
    let root = format!(
        r#"<Relationships xmlns="{NS}package/2006/relationships"><Relationship Id="main" Type="{NS}officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let r =
        |id: &str, t: &str, target: &str| format!(r#"<Relationship Id="{id}" Type="{NS}officeDocument/2006/relationships/{t}" Target="{target}"/>"#);
    let rels = format!(
        r#"<Relationships xmlns="{NS}package/2006/relationships">{}{}{}{}</Relationships>"#,
        r("rId1", "diagramData", "diagrams/data1.xml"),
        r("rId2", "diagramLayout", "diagrams/layout1.xml"),
        r("rId3", "diagramQuickStyle", "diagrams/quickStyle1.xml"),
        r("rId4", "diagramColors", "diagrams/colors1.xml"),
    );
    let qs =
        format!(r#"<dgm:styleDef xmlns:dgm="{NS}drawingml/2006/diagram" uniqueId="urn:microsoft.com/office/officeart/2005/8/quickstyle/simple1"/>"#);
    let cs =
        format!(r#"<dgm:colorsDef xmlns:dgm="{NS}drawingml/2006/diagram" uniqueId="urn:microsoft.com/office/officeart/2005/8/colors/accent1_2"/>"#);
    let layout = layout_xml(lo);
    zip(&[
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/diagrams/data1.xml", data.as_bytes()),
        ("word/diagrams/layout1.xml", layout.as_bytes()),
        ("word/diagrams/quickStyle1.xml", qs.as_bytes()),
        ("word/diagrams/colors1.xml", cs.as_bytes()),
    ])
}

/// word > docx, ppt > pptx, excel > xlsx: three level-0 items with one child each.
fn vlist5() -> String {
    let words = ["word", "docx", "ppt", "pptx", "excel", "xlsx"];
    let nodes: Vec<(String, String)> = words.iter().enumerate().map(|(i, w)| (format!("n{i}"), w.to_string())).collect();
    let mut cxns = Vec::new();
    for k in 0..3 {
        cxns.push(("0".to_string(), format!("n{}", 2 * k), k));
        cxns.push((format!("n{}", 2 * k), format!("n{}", 2 * k + 1), 0));
    }
    data_xml(&nodes, &cxns, "vList5")
}

fn diagram(doc: &Document) -> Arc<Graphic> {
    doc.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| &p.objects)
        .find_map(|o| match o {
            InlineObject::Graphic { graphic, .. } => Some(graphic.clone()),
            _ => None,
        })
        .expect("the diagram is read")
}

fn texts(g: &Graphic) -> Vec<String> {
    g.items.iter().filter_map(|i| if let GraphicItem::Text { text, .. } = i { Some(text.clone()) } else { None }).collect()
}

fn part(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut f = z.by_name(name).ok()?;
    let mut v = Vec::new();
    f.read_to_end(&mut v).unwrap();
    Some(v)
}

#[test]
fn a_diagram_without_its_drawing_is_laid_out_from_its_data() {
    let data = vlist5();
    let doc = wordcraft_docx::read(&package(&data, "vList5")).expect("read");
    let g = diagram(&doc);
    assert!(!g.items.is_empty(), "the diagram is drawn");
    let all = texts(&g).join(" ");
    for w in ["word", "docx", "ppt", "pptx", "excel", "xlsx"] {
        assert!(all.split_whitespace().any(|t| t == w), "{w} is drawn: {all:?}");
    }
    assert!(g.smart_art.is_none(), "a diagram another program wrote stays read-only");
}

#[test]
fn it_is_saved_as_it_was_read() {
    let data = vlist5();
    let doc = wordcraft_docx::read(&package(&data, "vList5")).expect("read");
    let saved = wordcraft_docx::write(&doc).expect("write");
    let names: Vec<String> = zip::ZipArchive::new(std::io::Cursor::new(&saved[..])).unwrap().file_names().map(str::to_string).collect();
    let data_name = names.iter().find(|n| n.starts_with("word/diagrams/data")).expect("data part kept");
    assert_eq!(part(&saved, data_name).as_deref(), Some(data.as_bytes()), "data part unchanged");
    assert!(!names.iter().any(|n| n.contains("diagrams/drawing")), "no drawing part is added: {names:?}");
    let again = wordcraft_docx::read(&saved).expect("reopen");
    assert!(!diagram(&again).items.is_empty(), "still drawn after a save and reopen");
}

#[test]
fn a_hierarchy_is_drawn_too() {
    let nodes: Vec<(String, String)> = (1..=6).map(|i| (format!("n{i}"), format!("top{i}"))).collect();
    let cxns = vec![
        ("0".to_string(), "n1".to_string(), 0),
        ("n1".to_string(), "n2".to_string(), 0),
        ("n1".to_string(), "n3".to_string(), 1),
        ("n2".to_string(), "n4".to_string(), 0),
        ("n2".to_string(), "n5".to_string(), 1),
        ("n3".to_string(), "n6".to_string(), 0),
    ];
    let doc = wordcraft_docx::read(&package(&data_xml(&nodes, &cxns, "hierarchy1"), "hierarchy1")).expect("read");
    let all = texts(&diagram(&doc)).join(" ");
    for i in 1..=6 {
        assert!(all.contains(&format!("top{i}")), "top{i} drawn: {all:?}");
    }
}

#[test]
fn a_huge_data_part_is_capped() {
    let nodes: Vec<(String, String)> = (0..10_000).map(|i| (format!("n{i}"), format!("x{i}"))).collect();
    let cxns: Vec<(String, String, usize)> = (0..10_000).map(|i| ("0".to_string(), format!("n{i}"), i)).collect();
    let doc = wordcraft_docx::read(&package(&data_xml(&nodes, &cxns, "default"), "default")).expect("read");
    let g = diagram(&doc);
    assert!(texts(&g).len() <= 2 * wordcraft_doc::smart_art::MAX_ITEMS, "{}", texts(&g).len());
}
