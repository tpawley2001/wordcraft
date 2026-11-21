//! Finish & Merge walks a paragraph's objects once (#3614). The tests of storytold/wordcraft#4724,
//! with the field's `code_paras` and step counts in place of CPU time.
use super::*;
use wordcraft_doc::{
    para::{OBJ, Run},
    props::CharProps,
};

fn raw_paragraph(text: &str, props: CharProps) -> Paragraph {
    let mut p = Paragraph::new();
    p.text = text.into();
    p.runs = vec![Run { len: p.len(), props }];
    p
}

fn field(instr: &str) -> InlineObject {
    InlineObject::Field {
        instr: instr.into(),
        result: "cached".into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    }
}

fn recipients() -> Session {
    let mut s = Session::new(Document::new());
    s.run("mailings.recipients", &json!({"rows": [{"Name": "Ada"}, {"Name": "Bo"}]})).unwrap();
    s
}

#[test]
fn merge_discovery_scales_with_unrelated_markers() {
    let dense = |n| {
        let mut p = raw_paragraph(&format!("{OBJ}é{}漢", OBJ.to_string().repeat(n)), CharProps::default());
        p.objects = vec![field("MERGEFIELD Name")];
        p.objects.extend(vec![InlineObject::BookmarkStart { name: "Keep".into() }; n]);
        vec![para_block(p)]
    };
    let s = recipients();
    let (small, large) = (dense(2_000), dense(16_000));
    let measure = |input: &Blocks, n| {
        let mut blocks = input.clone();
        let mut row = 0;
        let steps = wordcraft_doc::work::count(|| assert!(merge_blocks(&s, &mut blocks, &mut row, 2, 1, 0)));
        let Block::Para(p) = &*blocks[0] else { panic!() };
        assert_eq!(p.text, format!("Adaé{}漢", OBJ.to_string().repeat(n)));
        assert_eq!(p.objects.len(), n);
        assert!(p.objects.iter().all(|o| matches!(o, InlineObject::BookmarkStart { name } if name == "Keep")));
        assert_eq!(row, 0);
        steps
    };
    let (short, long) = (measure(&small, 2_000), measure(&large, 16_000));
    // 8x the markers must cost about 8x the steps; a lookup per object would cost about 64x.
    assert!(long <= short.max(1) * 16, "merge object discovery: {short} -> {long} steps for 8x markers");
}

#[test]
fn merge_discovery_keeps_unicode_rules_and_mismatched_objects() {
    let s = recipients();
    let mut p = raw_paragraph(&format!("é{OBJ}|{OBJ}|{OBJ}|{OBJ}|{OBJ}|{OBJ}漢"), CharProps { bold: Some(true), ..Default::default() });
    p.objects = vec![
        InlineObject::BookmarkStart { name: "Keep".into() },
        field("MERGEFIELD Name"),
        field("NEXT"),
        field("MERGEFIELD Name"),
        InlineObject::FieldStart { instr: "MERGEFIELD Name".into(), locked: false, dirty: false },
        InlineObject::FieldEnd,
        field("SKIPIF { MERGEFIELD Name } = \"Bo\""),
    ];
    // The surplus SKIPIF has no text marker and must not run.
    let mut blocks = vec![para_block(p)];
    let mut row = 0;
    assert!(merge_blocks(&s, &mut blocks, &mut row, 2, 1, 0));
    let Block::Para(p) = &*blocks[0] else { panic!() };
    assert_eq!(p.text, format!("é{OBJ}|Ada||Bo|{OBJ}|{OBJ}漢"));
    assert_eq!(row, 1);
    assert_eq!(p.objects.len(), 4);
    assert!(p.runs.iter().all(|r| r.props.bold == Some(true)));
    assert!(matches!(p.objects.last(), Some(InlineObject::Field { instr, .. }) if instr.starts_with("SKIPIF")));

    let mut p = raw_paragraph(&format!("é{OBJ}漢{OBJ}"), CharProps::default());
    p.objects = vec![field("MERGEFIELD Name")];
    let mut blocks = vec![para_block(p)];
    assert!(merge_blocks(&s, &mut blocks, &mut 0, 2, 1, 0));
    let Block::Para(p) = &*blocks[0] else { panic!() };
    assert_eq!(p.text, format!("éAda漢{OBJ}"));
    assert!(p.objects.is_empty());
}
