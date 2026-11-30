//! An East Asian theme slot (`majorEastAsia` / `minorEastAsia`, ECMA-376 Part 1 §17.3.2.26,
//! §17.18.96) named in `w:asciiTheme` / `w:hAnsiTheme` draws the run's Latin text in the theme's
//! East Asian font, not its Latin one. Measured in Microsoft 365 Word (theme Latin fonts Courier
//! New): the theme font for the script of `w:themeFontLang/@w:eastAsia` (§17.15.1.88), else the
//! theme's `a:ea`, else SimHei for the major slot with a Chinese (Hans) language; with no East Asian
//! language in the settings, Times New Roman.

use std::io::Write;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The scripts of the usual Office theme, ASCII names so the test file stays ASCII.
const SCRIPTS: &[(&str, &str)] = &[("Jpan", "MS Gothic"), ("Hans", "SimSun"), ("Hang", "Malgun Gothic")];

/// A theme whose major and minor fonts are both Latin Courier New, East Asian `ea`, per-script `scripts`.
fn theme(ea: &str, scripts: &[(&str, &str)]) -> String {
    let fs: String = scripts.iter().map(|(s, t)| format!(r#"<a:font script="{s}" typeface="{t}"/>"#)).collect();
    let f = format!(r#"<a:latin typeface="Courier New"/><a:ea typeface="{ea}"/><a:cs typeface=""/>{fs}"#);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="T"><a:themeElements><a:fontScheme name="F"><a:majorFont>{f}</a:majorFont><a:minorFont>{f}</a:minorFont></a:fontScheme></a:themeElements></a:theme>"#
    )
}

/// A package whose one run has `w:rFonts {rfonts}`, the settings' `w:themeFontLang` attributes
/// `font_lang` (no element when `None`) and the theme `theme`.
fn package(rfonts: &str, font_lang: Option<&str>, theme: &str) -> Vec<u8> {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {W_NS}><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#
    );
    let font_lang = font_lang.map(|l| format!("<w:themeFontLang {l}/>")).unwrap_or_default();
    let settings = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {W_NS}>{font_lang}</w:settings>"#);
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W_NS}><w:body><w:p><w:r><w:rPr><w:rFonts {rfonts}/></w:rPr><w:t>Hello world</w:t></w:r></w:p></w:body></w:document>"#
    );
    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{REL}/settings" Target="settings.xml"/><Relationship Id="rId3" Type="{REL}/theme" Target="theme/theme1.xml"/></Relationships>"#
    );
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let parts = [
        ("_rels/.rels", root),
        ("word/document.xml", doc),
        ("word/_rels/document.xml.rels", rels),
        ("word/styles.xml", styles),
        ("word/settings.xml", settings),
        ("word/theme/theme1.xml", theme.to_string()),
    ];
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in &parts {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// The Latin (ASCII) font of the first run, after style resolution.
fn latin_font(bytes: &[u8]) -> String {
    let d = wordcraft_docx::read(bytes).unwrap();
    let p = d.body[0].as_para().unwrap();
    d.styles.resolve_char(p.props.style.as_deref(), &p.runs[0].props).font
}

fn slot(s: &str) -> String {
    format!(r#"w:asciiTheme="{s}" w:hAnsiTheme="{s}""#)
}

const ZH_CN: Option<&str> = Some(r#"w:val="en-US" w:eastAsia="zh-CN""#);

/// p1: the theme's font for the settings' East Asian script.
#[test]
fn the_east_asian_script_font_of_the_theme_language() {
    assert_eq!(latin_font(&package(&slot("majorEastAsia"), ZH_CN, &theme("", SCRIPTS))), "SimSun");
}

/// p5: the minor slot, Korean.
#[test]
fn the_minor_slot_takes_the_minor_script_font() {
    let ko = Some(r#"w:val="en-US" w:eastAsia="ko-KR""#);
    assert_eq!(latin_font(&package(&slot("minorEastAsia"), ko, &theme("", SCRIPTS))), "Malgun Gothic");
}

/// p3: no font for the script: the theme's `a:ea`.
#[test]
fn the_theme_ea_font_stands_in_for_a_missing_script() {
    assert_eq!(latin_font(&package(&slot("majorEastAsia"), ZH_CN, &theme("Arial", &[("Jpan", "MS Gothic")]))), "Arial");
}

/// p4: no script font and an empty `a:ea`, Chinese, major slot: SimHei.
#[test]
fn chinese_major_slot_with_nothing_in_the_theme_is_simhei() {
    assert_eq!(latin_font(&package(&slot("majorEastAsia"), ZH_CN, &theme("", &[("Jpan", "MS Gothic")]))), "SimHei");
}

/// p2: no East Asian language in the settings: Times New Roman, not the Japanese font.
#[test]
fn no_east_asian_language_is_times_new_roman() {
    assert_eq!(latin_font(&package(&slot("majorEastAsia"), None, &theme("", SCRIPTS))), "Times New Roman");
}

/// Unchanged: a Latin slot names the theme's Latin font.
#[test]
fn a_latin_slot_still_names_the_latin_font() {
    assert_eq!(latin_font(&package(&slot("majorHAnsi"), ZH_CN, &theme("", SCRIPTS))), "Courier New");
    assert_eq!(latin_font(&package(&slot("minorHAnsi"), None, &theme("", SCRIPTS))), "Courier New");
}
