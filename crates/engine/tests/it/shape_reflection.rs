//! Shape Format › Shape Effects › Reflection: `shape.effects {"reflection"}` sets Word's nine
//! Reflection Variations or removes them, and a shape's reflection survives a DOCX round trip.

use serde_json::{Value, json};
use wordcraft_engine::Session;

fn session_with_shape() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.shape", &json!({"kind": "rectangle", "width": 60, "height": 40})).unwrap();
    s
}

/// The `reflection` object of the first shape effects found in `v` (a serialized document).
fn find_reflection(v: &Value) -> Option<Value> {
    match v {
        Value::Object(m) => {
            if let Some(Value::Object(fx)) = m.get("effects")
                && let Some(r) = fx.get("reflection")
            {
                return Some(r.clone());
            }
            m.values().find_map(find_reflection)
        }
        Value::Array(a) => a.iter().find_map(find_reflection),
        _ => None,
    }
}

fn reflection(doc: &wordcraft_doc::Document) -> Option<Value> {
    find_reflection(&serde_json::to_value(doc).unwrap())
}

fn num(r: &Value, key: &str) -> f64 {
    r.get(key).and_then(Value::as_f64).unwrap_or_else(|| panic!("`{key}` in {r}"))
}

#[test]
fn presets_set_size_and_distance() {
    // id -> (size %, distance pt), transparency 50 %, blur 0.5 pt for all.
    let table = [
        ("tightTouching", 35.0, 0.0),
        ("tight4pt", 35.0, 4.0),
        ("tight8pt", 35.0, 8.0),
        ("halfTouching", 55.0, 0.0),
        ("half4pt", 55.0, 4.0),
        ("half8pt", 55.0, 8.0),
        ("fullTouching", 90.0, 0.0),
        ("full4pt", 90.0, 4.0),
        ("full8pt", 90.0, 8.0),
    ];
    for (id, size, dist) in table {
        let mut s = session_with_shape();
        s.run("shape.effects", &json!({"reflection": id})).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        let r = reflection(&s.doc).unwrap_or_else(|| panic!("{id}: a reflection"));
        assert!((num(&r, "size") - size).abs() < 1e-3, "{id}: {r}");
        assert!((num(&r, "distance") - dist).abs() < 1e-3, "{id}: {r}");
        assert!((num(&r, "transparency") - 50.0).abs() < 1e-3, "{id}: {r}");
        assert!((num(&r, "blur") - 0.5).abs() < 1e-3, "{id}: {r}");
    }
}

#[test]
fn no_reflection_removes_it_and_keeps_other_effects() {
    let mut s = session_with_shape();
    s.run("shape.effects", &json!({"glow": 8})).unwrap();
    s.run("shape.effects", &json!({"reflection": "half4pt"})).unwrap();
    assert!(reflection(&s.doc).is_some());
    s.run("shape.effects", &json!({"reflection": null})).unwrap();
    assert!(reflection(&s.doc).is_none());
    let v = serde_json::to_string(&s.doc).unwrap();
    assert!(v.contains("\"glow\""), "the glow stays");
    s.run("shape.effects", &json!({"reflection": "full8pt"})).unwrap();
    s.run("shape.effects", &json!({"reflection": "none"})).unwrap();
    assert!(reflection(&s.doc).is_none(), "\"none\" removes it too");
}

#[test]
fn unknown_preset_is_a_params_error() {
    let mut s = session_with_shape();
    assert!(s.run("shape.effects", &json!({"reflection": "madeUp"})).is_err());
    assert!(reflection(&s.doc).is_none());
}

#[test]
fn custom_values_are_taken() {
    let mut s = session_with_shape();
    s.run("shape.effects", &json!({"reflection": {"size": 70, "distance": 2, "transparency": 30, "blur": 1}})).unwrap();
    let r = reflection(&s.doc).expect("a reflection");
    assert_eq!((num(&r, "size"), num(&r, "distance"), num(&r, "transparency"), num(&r, "blur")), (70.0, 2.0, 30.0, 1.0));
}

#[test]
fn reflection_round_trips_through_docx_as_a_reflection_effect() {
    let mut s = session_with_shape();
    s.run("shape.effects", &json!({"reflection": "half4pt"})).unwrap();
    let bytes = wordcraft_docx::write(&s.doc).unwrap();
    // The XML carries a:reflection with Word's encoding: endPos 55000, dist 4 pt = 50800 EMU.
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    let at = xml.find("<a:reflection").expect("an a:reflection element");
    let el = &xml[at..at + xml[at..].find('>').unwrap()];
    for attr in ["endPos=\"55000\"", "dist=\"50800\"", "stA=\"50000\"", "blurRad=\"6350\"", "dir=\"5400000\"", "sy=\"-100000\""] {
        assert!(el.contains(attr), "{attr} in {el}");
    }
    let back = wordcraft_docx::read(&bytes).unwrap();
    let r = reflection(&back).expect("the reflection reads back");
    assert!((num(&r, "size") - 55.0).abs() < 1e-3 && (num(&r, "distance") - 4.0).abs() < 1e-3, "{r}");
}

#[test]
fn shapes_without_reflection_write_no_reflection_element() {
    let s = session_with_shape();
    let bytes = wordcraft_docx::write(&s.doc).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    assert!(!xml.contains("a:reflection"));
}
