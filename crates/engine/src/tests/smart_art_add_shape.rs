//! SmartArt Design › Add Shape After / Before / Above / Below and Add Bullet, placed as in Word.

use serde_json::{Value, json};
use wordcraft_doc::smart_art::{MAX_ITEMS, MAX_LEVEL};

use crate::{Session, cmd};

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A graphic with the items A0 B1 C2 D1 E0 (text and level).
fn graphic() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "insert.smartArt", json!({"layout": "hierarchy"}));
    run(&mut s, "smartArt.items", json!({"items": [
        {"text": "A", "level": 0}, {"text": "B", "level": 1}, {"text": "C", "level": 2},
        {"text": "D", "level": 1}, {"text": "E", "level": 0}
    ]}));
    s
}

/// The items as "A0 B1 …".
fn items(s: &Session) -> String {
    let g = cmd::smart_art::selected_smart_art(s).expect("a SmartArt graphic is selected");
    g.items.iter().map(|i| format!("{}{}", i.text, i.level)).collect::<Vec<_>>().join(" ")
}

#[test]
fn add_shape_positions_place_the_new_item_as_word_does() {
    let cases: [(&str, Value, &str); 10] = [
        ("smartArt.addShape", json!({"index": 1, "position": "after", "text": "N"}), "A0 B1 C2 N1 D1 E0"),
        ("smartArt.addShape", json!({"index": 1, "position": "before", "text": "N"}), "A0 N1 B1 C2 D1 E0"),
        ("smartArt.addShape", json!({"index": 1, "position": "above", "text": "N"}), "A0 N1 B2 C3 D1 E0"),
        ("smartArt.addShape", json!({"index": 1, "position": "below", "text": "N"}), "A0 B1 C2 N2 D1 E0"),
        ("smartArt.addBullet", json!({"index": 1, "text": "N"}), "A0 B1 C2 N2 D1 E0"),
        ("smartArt.addShape", json!({"index": 4, "position": "below", "text": "N"}), "A0 B1 C2 D1 E0 N1"),
        ("smartArt.addShape", json!({"index": 0, "position": "above", "text": "N"}), "N0 A1 B2 C3 D2 E0"),
        ("smartArt.addShape", json!({"index": 0, "position": "before", "text": "N"}), "N0 A0 B1 C2 D1 E0"),
        ("smartArt.addShape", json!({"after": 1, "text": "N"}), "A0 B1 C2 N1 D1 E0"),
        ("smartArt.addShape", json!({"after": 1, "below": true, "text": "N"}), "A0 B1 C2 N2 D1 E0"),
    ];
    for (id, params, want) in cases {
        let mut s = graphic();
        run(&mut s, id, params.clone());
        assert_eq!(items(&s), want, "{id} {params}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(items(&s), "A0 B1 C2 D1 E0", "{id} {params} is one undo step");
    }
}

#[test]
fn add_shape_defaults_to_after_the_last_item() {
    let mut s = graphic();
    run(&mut s, "smartArt.addShape", json!({"text": "N"}));
    assert_eq!(items(&s), "A0 B1 C2 D1 E0 N0");
    let mut s = graphic();
    run(&mut s, "smartArt.addBullet", json!({"text": "N"}));
    assert_eq!(items(&s), "A0 B1 C2 D1 E0 N1");
}

#[test]
fn add_shape_rejects_bad_positions_and_limits_without_changing_the_graphic() {
    let mut s = graphic();
    assert!(s.run("smartArt.addShape", &json!({"index": 1, "position": "sideways"})).is_err());
    assert_eq!(items(&s), "A0 B1 C2 D1 E0");

    // A chain 0..=MAX_LEVEL: nothing fits below the deepest item, and nothing above the top one.
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "insert.smartArt", json!({"layout": "hierarchy"}));
    let chain: Vec<Value> = (0..=MAX_LEVEL).map(|l| json!({"text": format!("L{l}"), "level": l})).collect();
    run(&mut s, "smartArt.items", json!({"items": chain}));
    let before = items(&s);
    let last = usize::from(MAX_LEVEL);
    assert!(s.run("smartArt.addShape", &json!({"index": last, "position": "below"})).is_err());
    assert!(s.run("smartArt.addBullet", &json!({"index": last})).is_err());
    assert!(s.run("smartArt.addShape", &json!({"index": 0, "position": "above"})).is_err());
    assert_eq!(items(&s), before);
    run(&mut s, "smartArt.addShape", json!({"index": last, "position": "before", "text": "N"}));

    // A full graphic takes no more items in any position.
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "insert.smartArt", json!({"layout": "basicList"}));
    let full: Vec<Value> = (0..MAX_ITEMS).map(|i| json!(format!("I{i}"))).collect();
    run(&mut s, "smartArt.items", json!({"items": full}));
    for pos in ["after", "before", "above", "below"] {
        assert!(s.run("smartArt.addShape", &json!({"index": 0, "position": pos})).is_err(), "{pos}");
    }
    assert!(s.run("smartArt.addBullet", &json!({"index": 0})).is_err());
}

#[test]
fn add_bullet_is_offered_only_with_a_graphic_selected() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    assert!(s.run("smartArt.addBullet", &json!({})).is_err());
}
