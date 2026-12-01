//! Settings a save used to drop: `word/settings.xml` is merged into the file's original, so
//! settings the model doesn't hold (compatibility options, rsids, document variables, proofing
//! state, "remove personal information"…) survive, and owned ones follow the model. Hand-written
//! fixtures (from the spec), no files produced by Word.

use std::collections::BTreeMap;
use std::io::{Read, Write};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        assert!(out.insert(f.name().to_string(), b).is_none(), "duplicate part {}", f.name());
    }
    out
}

fn text(files: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8(files.get(name).unwrap_or_else(|| panic!("no {name} in {:?}", files.keys())).clone()).unwrap()
}

fn rels(list: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut s =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (id, ty, target) in list {
        s.push_str(&format!(r#"<Relationship Id="{id}" Type="{ty}" Target="{target}"/>"#));
    }
    s.push_str("</Relationships>");
    s.into_bytes()
}

/// A package: `body`, document relationships, root relationships after the main document's,
/// and extra parts.
fn package(body: &str, doc_rels: &[(&str, &str, &str)], root_rels: &[(&str, &str, &str)], extra: &[(&str, &str)]) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}" xmlns:r="{R_NS}" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:body>{body}</w:body></w:document>"#
    );
    let mut root = vec![("rIdMain", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument", "word/document.xml")];
    root.extend_from_slice(root_rels);
    let mut entries: Vec<(&str, Vec<u8>)> =
        vec![("_rels/.rels", rels(&root)), ("word/document.xml", doc.into_bytes()), ("word/_rels/document.xml.rels", rels(doc_rels))];
    for (p, c) in extra {
        entries.push((p, c.as_bytes().to_vec()));
    }
    zip(&entries)
}

fn save(doc: &wordcraft_doc::Document) -> BTreeMap<String, Vec<u8>> {
    unzip(&wordcraft_docx::write(doc).expect("write"))
}

const SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" mc:Ignorable="w14 w15"><w:zoom w:percent="120"/><w:removePersonalInformation/><w:removeDateAndTime/><w:proofState w:spelling="clean" w:grammar="clean"/><w:mailMerge><w:mainDocumentType w:val="formLetters"/><w:dataSource r:id="rId9"/></w:mailMerge><w:trackRevisions/><w:defaultTabStop w:val="708"/><w:hyphenationZone w:val="425"/><w:characterSpacingControl w:val="doNotCompress"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/><w:compatSetting w:name="overrideTableStyleFontSizeAndJustification" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/><w:compatSetting w:name="enableOpenTypeFeatures" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/></w:compat><w:docVars><w:docVar w:name="ClauseSet" w:val="B"/></w:docVars><w:rsids><w:rsidRoot w:val="00A1B2C3"/><w:rsid w:val="00A1B2C3"/></w:rsids><m:mathPr><m:mathFont m:val="Cambria Math"/><m:smallFrac m:val="0"/></m:mathPr><w:themeFontLang w:val="pl-PL"/><w:decimalSymbol w:val=","/><w:listSeparator w:val=";"/><w14:docId w14:val="1A2B3C4D"/></w:settings>"#;

fn with_settings(settings: &str) -> Vec<u8> {
    let sources = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="{REL}/mailMergeSource" Target="file:///__wordcraft_missing_source__/letters.xlsx" TargetMode="External"/></Relationships>"#
    );
    package(
        "<w:p><w:r><w:t>Text</w:t></w:r></w:p>",
        &[("rId1", &format!("{REL}/settings"), "settings.xml")],
        &[],
        &[("word/settings.xml", settings), ("word/_rels/settings.xml.rels", &sources)],
    )
}

fn pos(s: &str, needle: &str) -> usize {
    s.find(needle).unwrap_or_else(|| panic!("{needle} missing from {s}"))
}

#[test]
fn unmodelled_settings_survive_a_save_and_owned_ones_follow_the_model() {
    let mut doc = wordcraft_docx::read(&with_settings(SETTINGS)).unwrap();
    assert!(doc.settings.track_changes);
    doc.settings.track_changes = false;
    let files = save(&doc);
    let s = text(&files, "word/settings.xml");
    // Kept byte for byte: everything the model doesn't hold, the original root and zoom.
    for kept in [
        r#"<w:zoom w:percent="120"/>"#,
        r#"<w:proofState w:spelling="clean" w:grammar="clean"/>"#,
        r#"w:name="overrideTableStyleFontSizeAndJustification""#,
        r#"w:name="enableOpenTypeFeatures""#,
        r#"<w:docVar w:name="ClauseSet" w:val="B"/>"#,
        r#"<w:rsidRoot w:val="00A1B2C3"/>"#,
        r#"<m:mathFont m:val="Cambria Math"/>"#,
        r#"<w:themeFontLang w:val="pl-PL"/>"#,
        r#"<w:decimalSymbol w:val=","/>"#,
        r#"<w:listSeparator w:val=";"/>"#,
        r#"<w14:docId w14:val="1A2B3C4D"/>"#,
        r#"mc:Ignorable="w14 w15""#,
    ] {
        assert!(s.contains(kept), "{kept} lost: {s}");
    }
    // Owned: Track Changes was turned off; one compatibility mode. Mail merge now carries its
    // source with newly allocated relationship IDs rather than leaving dangling references.
    assert!(!s.contains("trackRevisions"), "{s}");
    assert_eq!(s.matches("compatibilityMode").count(), 1, "{s}");
    assert!(s.contains("mailMerge"), "{s}");
    let rel_id = s
        .split("<w:dataSource")
        .nth(1)
        .and_then(|after| after.split("r:id=\"").nth(1))
        .and_then(|after| after.split('"').next())
        .expect("dataSource r:id");
    let rels = text(&files, "word/_rels/settings.xml.rels");
    let expected_rel = format!(
        r#"<Relationship Id="{rel_id}" Type="{REL}/mailMergeSource" Target="file:///__wordcraft_missing_source__/letters.xlsx" TargetMode="External"/>"#
    );
    assert!(rels.contains(&expected_rel), "missing matching relationship for {rel_id}: {rels}");
    // The privacy options are the model's (#1062): written once each, and gone when turned off.
    assert_eq!(s.matches("removePersonalInformation").count(), 1, "{s}");
    assert_eq!(s.matches("removeDateAndTime").count(), 1, "{s}");
    // CT_Settings order holds for kept and owned children.
    assert!(pos(&s, "removePersonalInformation") < pos(&s, "defaultTabStop"));
    assert!(pos(&s, "defaultTabStop") < pos(&s, "<w:compat>"));
    assert!(pos(&s, "<w:compat>") < pos(&s, "<w:rsids>"));
    // Turning Track Changes back on inserts it at its place.
    doc.settings.track_changes = true;
    let s = text(&save(&doc), "word/settings.xml");
    assert!(pos(&s, "proofState") < pos(&s, "<w:trackRevisions/>") && pos(&s, "<w:trackRevisions/>") < pos(&s, "defaultTabStop"), "{s}");
    let mut private = doc.clone();
    private.settings.remove_personal_info = false;
    private.settings.remove_date_time = false;
    let p = text(&save(&private), "word/settings.xml");
    assert!(!p.contains("removePersonalInformation") && !p.contains("removeDateAndTime"), "{p}");
    // A second generation is identical.
    let again = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
    assert_eq!(text(&save(&again), "word/settings.xml"), s);
}

#[test]
fn changed_zoom_survives_merged_settings_and_reads_back_as_page_width() {
    let old_zoom = r#"<w:zoom w:percent="120"/>"#;
    let updated_zoom = r#"<w:zoom w:val="bestFit" w:percent="145"/>"#;
    for original in [SETTINGS.to_string(), SETTINGS.replace(old_zoom, "")] {
        let mut doc = wordcraft_docx::read(&with_settings(&original)).unwrap();
        assert!(doc.passthrough.contains_key("wordcraft:settings.orig"));
        doc.settings.zoom = Some(wordcraft_doc::Zoom { percent: 145, fit: Some(wordcraft_doc::ZoomFit::PageWidth) });
        let bytes = wordcraft_docx::write(&doc).unwrap();
        let settings = text(&unzip(&bytes), "word/settings.xml");
        assert_eq!(settings.matches("<w:zoom ").count(), 1, "{settings}");
        assert!(settings.contains(updated_zoom), "{settings}");
        // The retained root and unrelated child bytes still belong to the original file.
        let root_end = original.find("><w:").unwrap() + 1;
        assert!(settings.starts_with(&original[..root_end]), "{settings}");
        for kept in [
            r#"<w:proofState w:spelling="clean" w:grammar="clean"/>"#,
            r#"<w:docVars><w:docVar w:name="ClauseSet" w:val="B"/></w:docVars>"#,
            r#"<w:rsids><w:rsidRoot w:val="00A1B2C3"/><w:rsid w:val="00A1B2C3"/></w:rsids>"#,
        ] {
            assert!(settings.contains(kept), "{kept} lost: {settings}");
        }
        assert!(pos(&settings, "<w:zoom ") < pos(&settings, "<w:proofState"));
        let again = wordcraft_docx::read(&bytes).unwrap();
        let zoom = again.settings.zoom.unwrap();
        assert_eq!(zoom.percent, 145);
        assert!(matches!(zoom.fit, Some(wordcraft_doc::ZoomFit::PageWidth)));
        assert_eq!(text(&save(&again), "word/settings.xml"), settings);
    }
}

#[test]
fn settings_written_by_wordcraft_keep_no_original() {
    let doc = wordcraft_doc::Document::new();
    let back = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
    assert!(!back.passthrough.contains_key("wordcraft:settings.orig"), "{:?}", back.passthrough.keys());
    assert_eq!(text(&save(&back), "word/settings.xml"), text(&save(&doc), "word/settings.xml"));
}

/// Gap #5: `w:doNotTrackMoves` (ECMA-376 §17.15.1.29) turns Track moves off; it is read, written
/// back right after `w:trackRevisions` (in a merged part and a generated one), and left out
/// while moves are tracked.
#[test]
fn do_not_track_moves_round_trips() {
    let original = SETTINGS.replace("<w:trackRevisions/>", "<w:trackRevisions/><w:doNotTrackMoves/>");
    let mut doc = wordcraft_docx::read(&with_settings(&original)).unwrap();
    assert!(!doc.settings.track_moves);
    let s = text(&save(&doc), "word/settings.xml");
    assert_eq!(s.matches("<w:doNotTrackMoves/>").count(), 1, "{s}");
    assert!(pos(&s, "<w:trackRevisions/>") < pos(&s, "<w:doNotTrackMoves/>") && pos(&s, "<w:doNotTrackMoves/>") < pos(&s, "<w:defaultTabStop"));
    assert!(s.contains("ClauseSet"), "a merged part: {s}");
    doc.settings.track_moves = true;
    let s = text(&save(&doc), "word/settings.xml");
    assert!(!s.contains("doNotTrackMoves"), "{s}");

    // `w:val="false"` keeps moves tracked.
    let off = SETTINGS.replace("<w:trackRevisions/>", r#"<w:trackRevisions/><w:doNotTrackMoves w:val="false"/>"#);
    assert!(wordcraft_docx::read(&with_settings(&off)).unwrap().settings.track_moves);

    // A document of our own: absent by default, written when off, and read back.
    let mut doc = wordcraft_doc::Document::new();
    assert!(doc.settings.track_moves);
    assert!(!text(&save(&doc), "word/settings.xml").contains("doNotTrackMoves"));
    doc.settings.track_moves = false;
    let s = text(&save(&doc), "word/settings.xml");
    assert!(s.contains("<w:doNotTrackMoves/>"), "{s}");
    assert!(!wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap().settings.track_moves);
}

/// `w:captions` (ECMA-376 §17.15.1.18): caption labels and AutoCaption are read into the model,
/// every attribute survives a save, it is written once (not also kept from the original) at its
/// CT_Settings place, unknown attribute values are ignored, and a document without any writes none.
#[test]
fn caption_labels_and_autocaption_round_trip() {
    use wordcraft_doc::{AutoCaption, CaptionLabel, CaptionSep};
    let captions = r#"<w:captions><w:caption w:name="Exhibit" w:pos="above" w:numFmt="upperLetter" w:chapNum="1" w:heading="2" w:sep="emDash" w:noLabel="1"/><w:caption w:name="Plate" w:pos="sideways" w:numFmt="bogus" w:heading="12" w:sep="tilde"/><w:caption w:pos="above"/><w:autoCaptions><w:autoCaption w:name="Microsoft Word Table" w:caption="Exhibit"/><w:autoCaption w:name="Microsoft Equation"/></w:autoCaptions></w:captions>"#;
    let settings = SETTINGS.replace(r#"<w:decimalSymbol"#, &format!("{captions}<w:decimalSymbol"));
    let doc = wordcraft_docx::read(&with_settings(&settings)).unwrap();
    let c = &doc.settings.captions;
    let exhibit = CaptionLabel {
        name: "Exhibit".into(),
        above: true,
        num_fmt: "upperLetter".into(),
        chapter: true,
        heading: 2,
        separator: CaptionSep::EmDash,
        no_label: true,
    };
    assert_eq!(c.labels, vec![exhibit, CaptionLabel::new("Plate")], "unknown values ignored, nameless entry skipped");
    assert_eq!(c.auto, vec![AutoCaption { object: "Microsoft Word Table".into(), label: "Exhibit".into() }]);

    let s = text(&save(&doc), "word/settings.xml");
    assert_eq!(s.matches("<w:captions>").count(), 1, "{s}");
    assert!(pos(&s, "m:mathPr") < pos(&s, "<w:captions>") && pos(&s, "<w:captions>") < pos(&s, "w:decimalSymbol"), "{s}");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
    assert_eq!(back.settings.captions, doc.settings.captions);

    // A generated part (no original) carries them too, and a document without any has none.
    let mut fresh = wordcraft_doc::Document::new();
    assert!(!text(&save(&fresh), "word/settings.xml").contains("w:captions"));
    fresh.settings.captions = doc.settings.captions.clone();
    let back = wordcraft_docx::read(&wordcraft_docx::write(&fresh).unwrap()).unwrap();
    assert_eq!(back.settings.captions, doc.settings.captions);
}

#[test]
fn formatting_switch_locks_follow_the_model_and_settings_order() {
    let xml = format!(
        r#"<w:settings xmlns:w="{W}"><w:documentProtection w:formatting="1" w:enforcement="1"/><w:autoFormatOverride/><w:styleLockTheme/><w:styleLockQFSet/><w:defaultTabStop w:val="720"/></w:settings>"#
    );
    let mut doc = wordcraft_docx::read(&with_settings(&xml)).unwrap();
    assert!(doc.settings.auto_format_override && doc.settings.style_lock_theme && doc.settings.style_lock_qf_set);
    for merged in [true, false] {
        let d = if merged {
            doc.clone()
        } else {
            let mut fresh = wordcraft_doc::Document::new();
            fresh.settings = doc.settings.clone();
            fresh
        };
        let files = save(&d);
        let xml = text(&files, "word/settings.xml");
        let positions: Vec<_> = ["w:documentProtection", "w:autoFormatOverride", "w:styleLockTheme", "w:styleLockQFSet", "w:defaultTabStop"]
            .iter()
            .map(|name| xml.find(name).unwrap())
            .collect();
        assert!(positions.windows(2).all(|p| p[0] < p[1]), "{xml}");
        let again = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
        assert!(again.settings.auto_format_override && again.settings.style_lock_theme && again.settings.style_lock_qf_set);
    }
    doc.settings.style_lock_theme = false;
    assert!(!text(&save(&doc), "word/settings.xml").contains("w:styleLockTheme"));
    let off = xml.replace("<w:styleLockTheme/>", "<w:styleLockTheme w:val=\"off\"/>");
    assert!(!wordcraft_docx::read(&with_settings(&off)).unwrap().settings.style_lock_theme);
}

#[test]
fn numbering_tab_option_reads_on_off_and_merges_once() {
    for (element, enabled) in [
        ("<w:doNotUseIndentAsNumberingTabStop/>", true),
        (r#"<w:doNotUseIndentAsNumberingTabStop w:val="true"/>"#, true),
        (r#"<w:doNotUseIndentAsNumberingTabStop w:val="0"/>"#, false),
        (r#"<w:doNotUseIndentAsNumberingTabStop w:val="false"/>"#, false),
        ("", false),
    ] {
        let settings = SETTINGS.replace("<w:compat>", &format!("<w:compat>{element}"));
        let mut doc = wordcraft_docx::read(&with_settings(&settings)).unwrap();
        assert_eq!(doc.settings.dont_use_indent_as_numbering_tab, enabled);
        for wanted in [true, false, true] {
            doc.settings.dont_use_indent_as_numbering_tab = wanted;
            let bytes = wordcraft_docx::write(&doc).unwrap();
            let xml = text(&unzip(&bytes), "word/settings.xml");
            assert_eq!(xml.matches("<w:doNotUseIndentAsNumberingTabStop").count(), usize::from(wanted));
            doc = wordcraft_docx::read(&bytes).unwrap();
            assert_eq!(doc.settings.dont_use_indent_as_numbering_tab, wanted);
        }
    }
}

#[test]
fn numbering_tab_option_writes_from_a_new_document() {
    let mut doc = wordcraft_doc::Document::new();
    doc.settings.compat_mode = 11;
    doc.settings.dont_use_indent_as_numbering_tab = true;
    let back = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
    assert!(back.settings.dont_use_indent_as_numbering_tab);
    assert_eq!(back.settings.compat_mode, 11);
}

/// `xml` with every self-closed element written in expanded form (`<a x="1"/>` →
/// `<a x="1"></a>`), as Word writes `w:compatSetting`. The fixtures hold no `/>` in values.
fn expand_empty(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(i) = rest.find("/>") {
        let head = &rest[..i];
        let lt = head.rfind('<').unwrap();
        let name: String = head[lt + 1..].chars().take_while(|c| !c.is_whitespace()).collect();
        out.push_str(head);
        out.push_str(&format!("></{name}>"));
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

/// One start tag as `<name a="v" …>`, attributes sorted.
fn open_tag(e: &quick_xml::events::BytesStart) -> String {
    let mut attrs: Vec<String> = e
        .attributes()
        .map(|a| {
            let a = a.unwrap();
            format!("{}=\"{}\"", String::from_utf8_lossy(a.key.as_ref()), String::from_utf8_lossy(&a.value))
        })
        .collect();
    attrs.sort();
    format!("<{} {}>", String::from_utf8_lossy(e.name().as_ref()), attrs.join(" "))
}

/// The element structure of `xml`, with a self-closed element and its expanded form alike
/// (`<a>`, `</a>`). Panics when `xml` is not well-formed (mismatched or stray end tags).
fn element_events(xml: &str) -> Vec<String> {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_str(xml);
    let mut out = Vec::new();
    loop {
        match r.read_event() {
            Err(e) => panic!("not well-formed XML near byte {}: {e}\n{xml}", r.buffer_position()),
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => out.push(open_tag(&e)),
            Ok(Event::Empty(e)) => {
                out.push(open_tag(&e));
                out.push(format!("</{}>", String::from_utf8_lossy(e.name().as_ref())));
            }
            Ok(Event::End(e)) => out.push(format!("</{}>", String::from_utf8_lossy(e.name().as_ref()))),
            Ok(_) => {}
        }
    }
    out
}

/// #6125: Word writes `w:compatSetting` (and other empty settings) in expanded form,
/// `<w:compatSetting …></w:compatSetting>`. Saving such a file (an identity compare does) spliced
/// the generated, self-closed `compatibilityMode` over the original's start tag only, leaving the
/// original's end tag behind: `<w:compatSetting …/></w:compatSetting>`, a part Word refuses to
/// open. Every element of the settings part is expanded here, so the check covers more than
/// `w:compat`: the saved part must be well-formed, the same as for the self-closed original, and
/// keep every element and attribute of the original.
#[test]
fn expanded_empty_settings_save_as_well_formed_xml() {
    let expanded = expand_empty(SETTINGS);
    assert!(!expanded.contains("/>"), "{expanded}");
    assert_eq!(expanded.matches("></w:compatSetting>").count(), 3, "{expanded}");
    assert!(expanded.contains(r#"<w:zoom w:percent="120"></w:zoom>"#), "{expanded}");
    assert_eq!(element_events(&expanded), element_events(SETTINGS), "the helper only changes the form");

    let saved = |settings: &str| text(&save(&wordcraft_docx::read(&with_settings(settings)).unwrap()), "word/settings.xml");
    let out = saved(&expanded);
    let events = element_events(&out);
    // Saved like the self-closed original, which keeps its bytes as before.
    assert_eq!(events, element_events(&saved(SETTINGS)), "{out}");
    // All three compatibility settings, once each, with their attributes.
    for name in ["compatibilityMode", "overrideTableStyleFontSizeAndJustification", "enableOpenTypeFeatures"] {
        let n = events.iter().filter(|e| e.starts_with("<w:compatSetting ") && e.contains(&format!("w:name=\"{name}\""))).count();
        assert_eq!(n, 1, "{name}: {out}");
    }
    assert_eq!(events.iter().filter(|e| *e == "</w:compatSetting>").count(), 3, "{out}");
    // Every element of the original survives with its attributes, except the mail merge (its
    // data source is a relationship that isn't carried).
    let input = element_events(&expanded);
    let dropped = ["<w:mailMerge ", "<w:mainDocumentType ", "<w:dataSource "];
    for tag in input.iter().filter(|e| !e.starts_with("</") && !dropped.iter().any(|d| e.starts_with(d))) {
        let want = input.iter().filter(|e| *e == tag).count();
        let got = events.iter().filter(|e| *e == tag).count();
        assert!(got >= want, "{tag} lost: {out}");
    }
}

/// Whether `xml` is well-formed (matching tags), by reading it through.
fn well_formed(xml: &str) -> Result<(), String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Eof) => return Ok(()),
            Ok(_) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// #6125: Word writes `w:compatSetting` with a separate end tag. A save that replaced the
/// compatibility mode left that end tag behind the generated self-closed element, and the part
/// was not well-formed XML (Word refused the file). A plain open and save did it, with no edit.
#[test]
fn expanded_compat_settings_are_saved_well_formed() {
    let expanded = SETTINGS
        .replace(r#"w:val="15"/>"#, r#"w:val="15"></w:compatSetting>"#)
        .replace(r#"w:val="1"/><w:compatSetting"#, r#"w:val="1"></w:compatSetting><w:compatSetting"#)
        .replace(r#"w:val="1"/></w:compat>"#, r#"w:val="1"></w:compatSetting></w:compat>"#);
    assert_eq!(expanded.matches("</w:compatSetting>").count(), 3, "the fixture is the expanded form");
    well_formed(&expanded).unwrap();
    let mut doc = wordcraft_docx::read(&with_settings(&expanded)).unwrap();
    for generation in 0..2 {
        let s = text(&save(&doc), "word/settings.xml");
        well_formed(&s).unwrap_or_else(|e| panic!("generation {generation} is not well-formed ({e}): {s}"));
        assert_eq!(s.matches("compatibilityMode").count(), 1, "{s}");
        assert!(s.contains(r#"w:name="overrideTableStyleFontSizeAndJustification""#) && s.contains(r#"w:name="enableOpenTypeFeatures""#), "{s}");
        doc = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
    }
}
