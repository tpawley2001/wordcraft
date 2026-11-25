//! `convert x.docx x.odt` writes a chart Word made (one WordCraft can't edit) as an ODF chart
//! object holding its data (ODF 1.3 Part 1 §10.4.3 `draw:object`, Part 3 §11 `office:chart`),
//! not as drawing shapes, and that ODT converts back to a DOCX chart part (#7236). DOCX to DOCX
//! keeps the chart part and its workbook as they were read.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";

const CATS: [&str; 4] = ["Category 1", "Category 2", "Category 3", "Category 4"];
/// Word's sample data for a new clustered column chart.
const SERIES: [(&str, [&str; 4]); 3] =
    [("Series 1", ["4.3", "2.5", "3.5", "4.5"]), ("Series 2", ["2.4", "4.4", "1.8", "2.8"]), ("Series 3", ["2", "2", "3", "5"])];
const COLS: [&str; 3] = ["B", "C", "D"];
const FILLS: [&str; 3] = ["accent1", "accent2", "accent3"];
const WORKBOOK: &[u8] = b"PK\x05\x06not a real workbook, kept as bytes\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";

fn dir(sub: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("wc-cli-chart-odt-{}", std::process::id())).join(sub);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn str_cache(cells: &str, vals: &[&str]) -> String {
    let pts: String = vals.iter().enumerate().map(|(i, v)| format!(r#"<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>"#)).collect();
    format!(r#"<c:strRef><c:f>{cells}</c:f><c:strCache><c:ptCount val="{}"/>{pts}</c:strCache></c:strRef>"#, vals.len())
}

/// A chart part as Word writes a clustered column chart: references with caches, fills, a rich
/// title, a bottom legend and an embedded workbook (`plot` replaces the `c:barChart` element when
/// given).
fn chart_part(plot: Option<&str>) -> String {
    let sers: String = SERIES
        .iter()
        .enumerate()
        .map(|(i, (name, vals))| {
            let col = COLS[i];
            let pts: String = vals.iter().enumerate().map(|(j, v)| format!(r#"<c:pt idx="{j}"><c:v>{v}</c:v></c:pt>"#)).collect();
            format!(
                r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx>{}</c:tx><c:spPr><a:solidFill><a:schemeClr val="{}"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr><c:invertIfNegative val="0"/><c:cat>{}</c:cat><c:val><c:numRef><c:f>Sheet1!${col}$2:${col}$5</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="4"/>{pts}</c:numCache></c:numRef></c:val></c:ser>"#,
                str_cache(&format!("Sheet1!${col}$1"), &[name]),
                FILLS[i],
                str_cache("Sheet1!$A$2:$A$5", &CATS),
            )
        })
        .collect();
    let bar = format!(
        r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{sers}<c:dLbls><c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls><c:gapWidth val="219"/><c:overlap val="-27"/><c:axId val="111"/><c:axId val="222"/></c:barChart>"#
    );
    let plot = plot.map(str::to_string).unwrap_or(bar);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="{C}" xmlns:a="{A}" xmlns:r="{R}"><c:date1904 val="0"/><c:lang val="en-US"/><c:roundedCorners val="0"/><c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="1400" b="0"/></a:pPr><a:r><a:rPr lang="en-US"/><a:t>Editable chart </a:t></a:r><a:r><a:rPr lang="en-US"/><a:t>control</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title><c:autoTitleDeleted val="0"/><c:plotArea><c:layout/>{plot}<c:catAx><c:axId val="111"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="222"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/></c:catAx><c:valAx><c:axId val="222"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines><c:spPr><a:ln w="9525"><a:solidFill><a:schemeClr val="tx1"><a:lumMod val="15000"/><a:lumOff val="85000"/></a:schemeClr></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="111"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx><c:spPr><a:noFill/></c:spPr></c:plotArea><c:legend><c:legendPos val="b"/><c:overlay val="0"/></c:legend><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:spPr><a:solidFill><a:schemeClr val="bg1"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr><c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#
    )
}

/// A DOCX holding one inline 5.4 in × 3.15 in chart (part `chart`) after a line of text.
fn docx(chart: &str) -> Vec<u8> {
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:wp="{WP}" xmlns:a="{A}" xmlns:c="{C}"><w:body><w:p><w:r><w:t>Before the chart</w:t></w:r></w:p><w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="4937760" cy="2880360"/><wp:docPr id="1" name="Chart 1"/><a:graphic><a:graphicData uri="{C}"><c:chart r:id="rId9"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let drels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="{REL}/chart" Target="charts/chart1.xml"/></Relationships>"#
    );
    let crels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/package" Target="../embeddings/Microsoft_Excel_Worksheet.xlsx"/></Relationships>"#
    );
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let parts: [(&str, &[u8]); 7] = [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", drels.as_bytes()),
        ("word/charts/chart1.xml", chart.as_bytes()),
        ("word/charts/_rels/chart1.xml.rels", crels.as_bytes()),
        ("word/embeddings/Microsoft_Excel_Worksheet.xlsx", WORKBOOK),
    ];
    for (name, bytes) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn convert(input: &Path, out: &Path) {
    let run = Command::new(env!("CARGO_BIN_EXE_wordcraft-cli")).arg("convert").arg(input).arg(out).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
}

/// Every part of the zip package at `path`, by name.
fn parts(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = Vec::new();
            f.read_to_end(&mut b).unwrap();
            (f.name().to_string(), b)
        })
        .collect()
}

fn text(parts: &[(String, Vec<u8>)], name: &str) -> String {
    let (_, b) =
        parts.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no part {name}: {:?}", parts.iter().map(|p| &p.0).collect::<Vec<_>>()));
    String::from_utf8(b.clone()).unwrap()
}

/// The `draw:frame` elements of `content` (start tag to end tag), in order.
fn frames(content: &str) -> Vec<&str> {
    content
        .match_indices("<draw:frame")
        .map(|(i, _)| &content[i..i + content[i..].find("</draw:frame>").map_or(content.len() - i, |e| e + 13)])
        .collect()
}

/// `input.docx` converted to ODT under `sub`: its parts.
fn to_odt(sub: &str, chart: &str) -> (PathBuf, Vec<(String, Vec<u8>)>) {
    let d = dir(sub);
    let input = d.join("chart.docx");
    std::fs::write(&input, docx(chart)).unwrap();
    let out = d.join("chart.odt");
    convert(&input, &out);
    let p = parts(&out);
    (out, p)
}

#[test]
fn word_chart_becomes_an_odf_chart_object_with_its_data() {
    let (_, p) = to_odt("odt", &chart_part(None));
    let content = text(&p, "content.xml");
    // One frame, holding an embedded object, not a drawing made of the chart's shapes.
    let objects: Vec<&str> = frames(&content).into_iter().filter(|f| f.contains("<draw:object")).collect();
    assert_eq!(objects.len(), 1, "one chart object in {content}");
    for shape in ["<draw:g", "<draw:custom-shape", "<draw:rect", "<draw:text-box"] {
        assert!(!content.contains(shape), "the chart was written as shapes ({shape}): {content}");
    }
    let href = objects[0].split("xlink:href=\"").nth(1).and_then(|s| s.split('"').next()).unwrap();
    let dir = href.trim_start_matches("./").to_string();
    let chart = text(&p, &format!("{dir}/content.xml"));
    assert!(chart.contains("chart:class=\"chart:bar\""), "{chart}");
    assert!(chart.contains("Editable chart control"), "title kept: {chart}");
    assert_eq!(chart.matches("<chart:series").count(), 3, "{chart}");
    // The chart's own data table holds every name, category and value.
    let table = &chart[chart.find("<table:table").expect("a data table")..];
    for (name, vals) in SERIES {
        assert!(table.contains(&format!("<text:p>{name}</text:p>")), "{name} in {table}");
        for v in vals {
            assert!(table.contains(&format!("office:value=\"{v}\"")), "{name} value {v} in {table}");
        }
    }
    for c in CATS {
        assert!(table.contains(&format!("<text:p>{c}</text:p>")), "{c} in {table}");
    }
    let manifest = text(&p, "META-INF/manifest.xml");
    assert!(
        manifest.contains(&format!("manifest:full-path=\"{dir}/\"")) && manifest.contains("application/vnd.oasis.opendocument.chart"),
        "{manifest}"
    );
}

#[test]
fn the_odt_chart_converts_back_to_a_docx_chart_part() {
    let (odt, _) = to_odt("back", &chart_part(None));
    let back = odt.with_file_name("back.docx");
    convert(&odt, &back);
    let p = parts(&back);
    let charts: Vec<String> = p
        .iter()
        .filter(|(n, _)| n.starts_with("word/charts/") && n.ends_with(".xml") && !n.contains("_rels"))
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .filter(|x| x.contains("c:chartSpace"))
        .collect();
    assert_eq!(charts.len(), 1, "one chart part: {:?}", p.iter().map(|x| &x.0).collect::<Vec<_>>());
    assert!(charts[0].contains("<c:barChart"), "{}", charts[0]);
    assert_eq!(charts[0].matches("<c:ser>").count(), 3, "{}", charts[0]);
    assert!(charts[0].contains("Series 3") && charts[0].contains("Category 4"), "{}", charts[0]);
}

#[test]
fn docx_to_docx_keeps_the_chart_part_and_workbook_as_read() {
    let d = dir("docx");
    let input = d.join("chart.docx");
    let part = chart_part(None);
    std::fs::write(&input, docx(&part)).unwrap();
    let out = d.join("saved.docx");
    convert(&input, &out);
    let p = parts(&out);
    let chart = p.iter().find(|(_, b)| b.as_slice() == part.as_bytes());
    assert!(chart.is_some(), "the chart part is written back unchanged: {:?}", p.iter().map(|x| &x.0).collect::<Vec<_>>());
    assert!(p.iter().any(|(_, b)| b.as_slice() == WORKBOOK), "the workbook is kept");
}

#[test]
fn a_stock_chart_is_not_turned_into_another_kind() {
    // Stock charts have no place in WordCraft's chart model: no data snapshot, so no chart object
    // of some other kind is made from it (what is written instead is today's behaviour).
    let sers: String = SERIES
        .iter()
        .enumerate()
        .map(|(i, (name, vals))| {
            let pts: String = vals.iter().enumerate().map(|(j, v)| format!(r#"<c:pt idx="{j}"><c:v>{v}</c:v></c:pt>"#)).collect();
            format!(
                r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx>{}</c:tx><c:cat>{}</c:cat><c:val><c:numRef><c:f>Sheet1!${c}$2:${c}$5</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="4"/>{pts}</c:numCache></c:numRef></c:val></c:ser>"#,
                str_cache(&format!("Sheet1!${}$1", COLS[i]), &[name]),
                str_cache("Sheet1!$A$2:$A$5", &CATS),
                c = COLS[i],
            )
        })
        .collect();
    let stock = format!(r#"<c:stockChart>{sers}<c:hiLowLines/><c:axId val="111"/><c:axId val="222"/></c:stockChart>"#);
    let (_, p) = to_odt("stock", &chart_part(Some(&stock)));
    for (name, b) in &p {
        if name.ends_with("content.xml") && name != "content.xml" {
            let x = String::from_utf8_lossy(b);
            assert!(!x.contains("chart:class=\"chart:bar\"") && !x.contains("chart:class=\"chart:line\""), "{name}: {x}");
        }
    }
}
