//! Home › Font Color › Gradient, as in Word: No Gradient, nine Light Variations (a tint of the font
//! colour half-way to white -> the colour) and nine Dark Variations (the colour -> half-way to black),
//! eight linear directions and From Center (radial), kept through a DOCX round trip.

use serde_json::{Value, json};
use wordcraft_doc::wordart::{GradStop, TextFill};
use wordcraft_doc::{Document, Pos, Rgb};
use wordcraft_engine::Session;

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.run(id, &params).unwrap_or_else(|e| panic!("{id} {params}: {e:?}"))
}

/// "Gradient text" all selected, coloured `color` (None = Automatic).
fn session(color: Option<&str>) -> Session {
    let mut s = Session::new(Document::from_text("Gradient text"));
    s.view.proofing = false;
    run(&mut s, "select.all", json!({}));
    if let Some(c) = color {
        run(&mut s, "format.color", json!({"color": c}));
    }
    s
}

fn fill(doc: &Document) -> Option<TextFill> {
    let p = doc.para_at(&Pos::body(0, 0)).expect("a paragraph");
    p.runs[0].props.text_effects.as_ref().and_then(|fx| fx.fill.clone())
}

fn stops(f: &Option<TextFill>) -> Vec<(f32, Rgb)> {
    match f {
        Some(TextFill::Gradient { stops, .. }) => stops.iter().map(|GradStop { pos, color, .. }| (*pos, *color)).collect(),
        other => panic!("a gradient fill, got {other:?}"),
    }
}

fn angle(f: &Option<TextFill>) -> f32 {
    match f {
        Some(TextFill::Gradient { angle, .. }) => *angle,
        other => panic!("a gradient fill, got {other:?}"),
    }
}

fn rgb(hex: &str) -> Rgb {
    Rgb::parse(hex).unwrap()
}

#[test]
fn light_and_dark_variations_come_from_the_font_colour() {
    // C00000: half-way to white = (223.5, 127.5, 127.5) -> E08080; half-way to black = 600000.
    for (variation, want) in [("light", [(0.0, "E08080"), (100.0, "C00000")]), ("dark", [(0.0, "C00000"), (100.0, "600000")])] {
        let mut s = session(Some("C00000"));
        run(&mut s, "format.fontGradient", json!({"variation": variation, "direction": "down"}));
        let got = stops(&fill(&s.doc));
        let want: Vec<(f32, Rgb)> = want.iter().map(|(p, h)| (*p, rgb(h))).collect();
        assert_eq!(got, want, "{variation}");
    }
}

#[test]
fn automatic_text_counts_as_black_and_a_color_param_wins() {
    let mut s = session(None);
    run(&mut s, "format.fontGradient", json!({"variation": "light", "direction": "right"}));
    assert_eq!(stops(&fill(&s.doc)), vec![(0.0, rgb("808080")), (100.0, rgb("000000"))]);

    let mut s = session(Some("C00000"));
    // 0070C0 -> dark end (0, 56, 96) = 003860.
    run(&mut s, "format.fontGradient", json!({"variation": "dark", "direction": "right", "color": "0070C0"}));
    assert_eq!(stops(&fill(&s.doc)), vec![(0.0, rgb("0070C0")), (100.0, rgb("003860"))]);
}

#[test]
fn each_linear_direction_has_its_angle() {
    let table = [
        ("diagonalTopLeft", 45.0),
        ("down", 90.0),
        ("diagonalTopRight", 135.0),
        ("right", 0.0),
        ("left", 180.0),
        ("diagonalBottomLeft", 315.0),
        ("up", 270.0),
        ("diagonalBottomRight", 225.0),
    ];
    for (direction, want) in table {
        let mut s = session(Some("C00000"));
        run(&mut s, "format.fontGradient", json!({"variation": "dark", "direction": direction}));
        assert_eq!(angle(&fill(&s.doc)), want, "{direction}");
    }
}

#[test]
fn from_center_is_radial_and_survives_docx() {
    let mut s = session(Some("C00000"));
    run(&mut s, "format.fontGradient", json!({"variation": "light", "direction": "fromCenter"}));
    let radial = fill(&s.doc);
    assert_eq!(stops(&radial), vec![(0.0, rgb("E08080")), (100.0, rgb("C00000"))]);

    let mut lin = session(Some("C00000"));
    run(&mut lin, "format.fontGradient", json!({"variation": "light", "direction": "down"}));
    assert_ne!(radial, fill(&lin.doc), "From Center is not a linear gradient");

    let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    assert_eq!(fill(&back), radial, "radial gradient after a DOCX round trip");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&lin.doc).unwrap()).unwrap();
    assert_eq!(fill(&back), fill(&lin.doc), "linear gradient after a DOCX round trip");
}

#[test]
fn no_gradient_clears_only_the_gradient_and_one_undo_step() {
    let mut s = session(Some("C00000"));
    run(&mut s, "format.textEffects", json!({"glow": 5}));
    run(&mut s, "format.fontGradient", json!({"variation": "dark", "direction": "up"}));
    assert!(matches!(fill(&s.doc), Some(TextFill::Gradient { .. })));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(fill(&s.doc), None, "one undo step takes the gradient away");
    run(&mut s, "edit.redo", json!({}));
    run(&mut s, "format.fontGradient", json!({"variation": "none"}));
    assert_eq!(fill(&s.doc), None);
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    assert!(p.runs[0].props.text_effects.as_ref().is_some_and(|fx| fx.glow.is_some()), "the glow stays");

    // A solid text fill is not a gradient: No Gradient leaves it alone.
    let mut s = session(None);
    run(&mut s, "format.textEffects", json!({"fill": "00B050"}));
    run(&mut s, "format.fontGradient", json!({"variation": "none"}));
    assert!(matches!(fill(&s.doc), Some(TextFill::Solid { .. })));
}

#[test]
fn bad_params_are_refused() {
    let mut s = session(None);
    assert!(s.run("format.fontGradient", &json!({"variation": "medium", "direction": "down"})).is_err());
    assert!(s.run("format.fontGradient", &json!({"variation": "light", "direction": "sideways"})).is_err());
    assert!(s.run("format.fontGradient", &json!({"variation": "light"})).is_err());
}
