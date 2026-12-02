//! File › Info (#8296): `file.info` reports the stored Total Editing Time (docProps/app.xml
//! `TotalTime`, whole minutes), the template and Last Modified By, and the Comments property
//! (`dc:description`) is set through `file.properties` and kept on save, as in Word.
//
// Note for the implementer (remove when done): this file was written before the feature. If a
// helper name or type here doesn't match the engine, fix only that; never change what an
// assertion checks.

use std::io::{Read, Write};

use serde_json::json;

use super::{run, s};

/// Saves a one-paragraph document to `dir/name.docx`, then rewrites its docProps/app.xml to `app`.
fn saved_docx_with_app_xml(dir: &std::path::Path, name: &str, app: &str) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("{name}.docx"));
    let mut t = s();
    run(&mut t, "text.insert", json!({"text": "Hello"}));
    run(&mut t, "file.saveAs", json!({"path": path.to_str().unwrap()}));
    let bytes = std::fs::read(&path).unwrap();
    let mut src = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    let mut saw_app = false;
    for i in 0..src.len() {
        let mut f = src.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if name == "docProps/app.xml" {
            saw_app = true;
            data = app.as_bytes().to_vec();
        }
        out.start_file(name, opts).unwrap();
        out.write_all(&data).unwrap();
    }
    assert!(saw_app, "a saved .docx has docProps/app.xml");
    std::fs::write(&path, out.finish().unwrap().into_inner()).unwrap();
    path
}

const APP_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">"#;

#[test]
fn info_reports_the_stored_total_editing_time_and_template() {
    let dir = std::env::temp_dir().join(format!("wc-info-props-{}", std::process::id()));
    let path = saved_docx_with_app_xml(&dir, "twelve", &format!("{APP_HEAD}<Template>Normal.dotm</Template><TotalTime>12</TotalTime></Properties>"));
    let mut t = s();
    run(&mut t, "file.open", json!({"path": path.to_str().unwrap()}));
    let info = run(&mut t, "file.info", json!({}));
    assert_eq!(info["totalEditingMinutes"], 12, "{info}");
    assert_eq!(info["template"], "Normal.dotm", "{info}");
    assert!(info["lastModifiedBy"].is_string(), "{info}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn info_reports_zero_minutes_for_a_bad_or_missing_total_time() {
    let dir = std::env::temp_dir().join(format!("wc-info-props-bad-{}", std::process::id()));
    let path = saved_docx_with_app_xml(&dir, "bad", &format!("{APP_HEAD}<TotalTime>abc</TotalTime></Properties>"));
    let mut t = s();
    run(&mut t, "file.open", json!({"path": path.to_str().unwrap()}));
    assert_eq!(run(&mut t, "file.info", json!({}))["totalEditingMinutes"], 0);
    let _ = std::fs::remove_dir_all(&dir);

    // A new blank document: nothing stored.
    let mut t = s();
    let info = run(&mut t, "file.info", json!({}));
    assert_eq!(info["totalEditingMinutes"], 0, "{info}");
    assert_eq!(info["template"], "", "{info}");
    assert_eq!(info["lastModifiedBy"], "", "{info}");
}

#[test]
fn comments_property_is_kept_on_save_and_reopen() {
    let dir = std::env::temp_dir().join(format!("wc-info-props-comments-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("c.docx");
    let mut t = s();
    run(&mut t, "text.insert", json!({"text": "Hello"}));
    run(&mut t, "file.properties", json!({"comments": "Line one\nLine two"}));
    assert_eq!(t.doc.core.description, "Line one\nLine two");
    run(&mut t, "file.saveAs", json!({"path": path.to_str().unwrap()}));
    let mut u = s();
    run(&mut u, "file.open", json!({"path": path.to_str().unwrap()}));
    assert_eq!(u.doc.core.description, "Line one\nLine two");
    let _ = std::fs::remove_dir_all(&dir);
}
