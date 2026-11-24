//! Embedded OLE objects (RTF 1.9.1 "Objects": `\object\objemb`, `\objclass`, `\objdata` holding an OLE 1.0
//! object stream whose native data is the object's compound file) and equations (RTF 1.9.1 "Math":
//! `\mmath`, one control word per OMML element) are kept on open and save (#7429, #7231).

use wordcraft_doc::math::{MNode, parse_linear, to_linear};

use super::*;

/// A compound file as far as the reader needs to know: its signature, then any bytes.
fn compound(tag: u8) -> Vec<u8> {
    let mut v = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    v.extend((0..504u32).map(|i| (i as u8).wrapping_mul(7) ^ tag));
    v
}

fn lpas(s: &str, out: &mut Vec<u8>) {
    if s.is_empty() {
        out.extend(0u32.to_le_bytes());
    } else {
        out.extend((s.len() as u32 + 1).to_le_bytes());
        out.extend(s.as_bytes());
        out.push(0);
    }
}

/// An OLE 1.0 object stream: version, format id, class/topic/item names, native data.
fn ole1(format: u32, class: &str, native: &[u8], declared: Option<u32>) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend(0x0000_0501u32.to_le_bytes());
    v.extend(format.to_le_bytes());
    lpas(class, &mut v);
    lpas("", &mut v);
    lpas("", &mut v);
    v.extend(declared.unwrap_or(native.len() as u32).to_le_bytes());
    v.extend(native);
    v
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    let digits: Vec<u8> = s.bytes().filter(u8::is_ascii_hexdigit).collect();
    digits.chunks(2).filter(|c| c.len() == 2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect()
}

fn png() -> Vec<u8> {
    let pixels = image::RgbaImage::from_pixel(1, 1, image::Rgba([40, 80, 160, 255]));
    let mut png = Vec::new();
    pixels.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png
}

fn object(kind: &str, data: &[u8]) -> String {
    format!(
        "{{\\object{kind}\\objw1440\\objh720{{\\*\\objclass Excel.Sheet.8}}{{\\*\\objdata {}}}{{\\result{{\\pict\\pngblip\\picwgoal1440\\pichgoal720 {}}}}}}}",
        hex(data),
        hex(&png())
    )
}

fn objects(d: &Document) -> Vec<InlineObject> {
    let mut v = Vec::new();
    d.objects_in_reading_order(&mut |o| v.push(o.clone()));
    v
}

/// The kept OLE object of each picture: its `w:object` markup and its embedding's bytes.
fn ole_objects(d: &Document) -> Vec<(String, Vec<u8>)> {
    objects(d)
        .into_iter()
        .filter_map(|o| match o {
            InlineObject::Image { ole: Some(e), .. } if e.xml.trim_start().starts_with("<w:object") => {
                let r = e.refs.iter().find(|r| r.kind.ends_with("/oleObject")).expect("the object names its embedding part");
                let bytes = d.passthrough.get(&r.target).expect("the embedding part is kept").as_ref().clone();
                Some((e.xml.clone(), bytes))
            }
            _ => None,
        })
        .collect()
}

fn pictures(d: &Document) -> Vec<Vec<u8>> {
    objects(d)
        .into_iter()
        .filter_map(|o| match o {
            InlineObject::Image { media, .. } => d.media.get(&media).map(|m| m.as_ref().clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_embedded_worksheet_is_kept_as_an_ole_object() {
    let c = compound(1);
    let rtf = format!("{{\\rtf1\\ansi Before{}After\\par}}", object("\\objemb", &ole1(2, "Excel.Sheet.8", &c, None)));
    let d = import(rtf.as_bytes()).unwrap();
    assert_eq!(pictures(&d), [png()], "the result picture is still shown");
    let kept = ole_objects(&d);
    assert_eq!(kept.len(), 1, "the worksheet is kept");
    let (xml, bytes) = &kept[0];
    assert!(xml.contains("ProgID=\"Excel.Sheet.8\""), "{xml}");
    assert!(xml.contains("Type=\"Embed\""), "{xml}");
    assert!(xml.contains("w:dxaOrig=\"1440\""), "{xml}");
    assert_eq!(bytes, &c, "the embedding is the compound file from \\objdata");
    assert!(d.passthrough.contains_key("word/embeddings/oleObject1.bin"));
    assert_eq!(texts(&parse(rtf.as_bytes()).unwrap()), ["Normal:BeforeAfter"]);
}

#[test]
fn two_objects_keep_their_own_embeddings() {
    let (a, b) = (compound(1), compound(2));
    let rtf = format!(
        "{{\\rtf1\\ansi {}x{}\\par}}",
        object("\\objemb", &ole1(2, "Excel.Sheet.8", &a, None)),
        object("\\objemb", &ole1(2, "Excel.Sheet.8", &b, None))
    );
    let d = import(rtf.as_bytes()).unwrap();
    let kept: Vec<Vec<u8>> = ole_objects(&d).into_iter().map(|(_, b)| b).collect();
    assert_eq!(kept, [a, b]);
    assert!(d.passthrough.contains_key("word/embeddings/oleObject1.bin"));
    assert!(d.passthrough.contains_key("word/embeddings/oleObject2.bin"));
}

#[test]
fn objects_that_cannot_be_kept_stay_pictures() {
    let c = compound(3);
    let not_compound = vec![0x50, 0x4B, 0x03, 0x04, 1, 2, 3, 4];
    for (what, obj) in [
        ("linked", object("\\objlink", &ole1(1, "Excel.Sheet.8", &c, None))),
        ("not a compound file", object("\\objemb", &ole1(2, "Excel.Sheet.8", &not_compound, None))),
        ("truncated", object("\\objemb", &ole1(2, "Excel.Sheet.8", &c, Some(100_000)))),
        ("too short", object("\\objemb", &[1, 5, 0])),
    ] {
        let rtf = format!("{{\\rtf1\\ansi Before{obj}After\\par}}");
        let d = import(rtf.as_bytes()).unwrap();
        assert_eq!(pictures(&d), [png()], "{what}: the picture is shown");
        assert!(ole_objects(&d).is_empty(), "{what}: no object is kept");
    }
}

#[test]
fn saving_writes_the_object_back() {
    let c = compound(4);
    let rtf = format!("{{\\rtf1\\ansi Before{}After\\par}}", object("\\objemb", &ole1(2, "Excel.Sheet.8", &c, None)));
    let out = export(&import(rtf.as_bytes()).unwrap());
    assert!(out.contains("\\object\\objemb"), "{out}");
    assert!(out.contains("{\\*\\objclass Excel.Sheet.8}"), "{out}");
    assert!(out.contains("\\result"), "{out}");
    let at = out.find("\\objdata").expect("objdata written") + "\\objdata".len();
    let data = unhex(&out[at..at + out[at..].find('}').unwrap()]);
    assert_eq!(u32::from_le_bytes(data[4..8].try_into().unwrap()), 2, "an embedded object");
    let again = import(out.as_bytes()).unwrap();
    assert_eq!(ole_objects(&again).into_iter().map(|(_, b)| b).collect::<Vec<_>>(), [c], "the same compound file");
    assert_eq!(pictures(&again), [png()], "the same picture");
}

fn png_pict() -> String {
    format!("{{\\pict\\pngblip\\picwgoal600\\pichgoal400 {}}}", hex(&png()))
}

fn equations(f: &Flow) -> Vec<(String, bool)> {
    f.blocks
        .iter()
        .filter_map(|b| match b {
            FBlock::Para(p) => Some(&p.inlines),
            FBlock::Table(_) => None,
        })
        .flatten()
        .filter_map(|i| match i {
            Inline::Equation { linear, display } => Some((linear.clone(), *display)),
            _ => None,
        })
        .collect()
}

fn images_in(f: &Flow) -> usize {
    f.blocks
        .iter()
        .filter_map(|b| match b {
            FBlock::Para(p) => Some(&p.inlines),
            FBlock::Table(_) => None,
        })
        .flatten()
        .filter(|i| matches!(i, Inline::Image(_)))
        .count()
}

fn run_text(a: &[MNode]) -> String {
    a.iter().map(|n| if let MNode::Run(r) = n { r.text.clone() } else { String::new() }).collect()
}

const FONTS: &str = "{\\fonttbl{\\f0 Times New Roman;}{\\f34 Cambria Math;}}";

#[test]
fn an_rtf_fraction_opens_as_an_editable_equation() {
    let pict = png_pict();
    for (what, rtf) in [
        ("picture after", format!("{{\\rtf1\\ansi{FONTS}\\pard Before {{\\mmath{{\\*\\moMath{{\\mf{{\\mfPr{{\\mctrlPr\\i\\f34 }}}}{{\\mnum{{\\mr\\i\\f34 p}}}}{{\\mden{{\\mr\\i\\f34 q}}}}}}}}}}{{\\*\\mmathPict{pict}}} after\\par}}")),
        ("picture inside, bare runs", format!("{{\\rtf1\\ansi{FONTS}\\pard Before {{\\mmath{{\\*\\moMath{{\\i\\f34 {{\\mf{{\\mfPr{{\\mctrlPr\\i\\f34 }}}}{{\\mnum{{\\i\\f34 p}}}}{{\\mden{{\\i\\f34 q}}}}}}}}}}{{\\*\\mmathPict{pict}}}}} after\\par}}")),
    ] {
        let f = parse(rtf.as_bytes()).unwrap();
        let eqs = equations(&f);
        assert_eq!(eqs.len(), 1, "{what}: one equation");
        assert!(!eqs[0].1, "{what}: inline");
        let nodes = parse_linear(&eqs[0].0);
        let [MNode::Frac { num, den, .. }] = nodes.as_slice() else { panic!("{what}: a fraction, got {nodes:?}") };
        assert_eq!((run_text(num).as_str(), run_text(den).as_str()), ("p", "q"), "{what}");
        assert_eq!(images_in(&f), 0, "{what}: the fallback picture is not shown");
        assert!(texts(&f)[0].starts_with("Normal:Before "), "{what}: {:?}", texts(&f));
        assert!(texts(&f)[0].ends_with(" after"), "{what}: {:?}", texts(&f));
    }
}

#[test]
fn display_radicals_and_scripts_open_as_equations() {
    let rad = "{\\rtf1\\ansi\\pard {\\mmath{\\*\\moMathPara{\\*\\moMath{\\mrad{\\mradPr{\\mdegHide on}}{\\mdeg}{\\me{\\mr x}}}}}}\\par}";
    let eqs = equations(&parse(rad.as_bytes()).unwrap());
    assert_eq!(eqs.len(), 1);
    assert!(eqs[0].1, "a display equation");
    let nodes = parse_linear(&eqs[0].0);
    let [MNode::Rad { deg, e, .. }] = nodes.as_slice() else { panic!("a radical, got {nodes:?}") };
    assert!(run_text(deg).is_empty(), "no degree shown");
    assert_eq!(run_text(e), "x");

    let sup = "{\\rtf1\\ansi\\pard {\\mmath{\\*\\moMath{\\msSup{\\me{\\mr x}}{\\msup{\\mr 2}}}}}\\par}";
    let eqs = equations(&parse(sup.as_bytes()).unwrap());
    assert_eq!(eqs.len(), 1);
    let nodes = parse_linear(&eqs[0].0);
    let [MNode::Script { base, sup, .. }] = nodes.as_slice() else { panic!("a superscript, got {nodes:?}") };
    assert_eq!((run_text(base).as_str(), run_text(sup).as_str()), ("x", "2"));
}

#[test]
fn an_empty_equation_shows_its_picture() {
    let rtf = format!("{{\\rtf1\\ansi\\pard A{{\\mmath{{\\*\\moMath}}}}{{\\*\\mmathPict{}}}B\\par}}", png_pict());
    let f = parse(rtf.as_bytes()).unwrap();
    assert!(equations(&f).is_empty());
    assert_eq!(images_in(&f), 1);
}

#[test]
fn equations_survive_an_rtf_round_trip() {
    for rtf in [
        "{\\rtf1\\ansi\\pard Before {\\mmath{\\*\\moMath{\\mf{\\mnum{\\mr p}}{\\mden{\\mr q}}}}} after\\par}",
        "{\\rtf1\\ansi\\pard {\\mmath{\\*\\moMathPara{\\*\\moMath{\\mrad{\\mradPr{\\mdegHide on}}{\\mdeg}{\\me{\\mr x}}}}}}\\par}",
        "{\\rtf1\\ansi\\pard {\\mmath{\\*\\moMath{\\msSup{\\me{\\mr x}}{\\msup{\\mr 2}}}}}\\par}",
    ] {
        let first = equations(&parse(rtf.as_bytes()).unwrap());
        assert_eq!(first.len(), 1, "{rtf}");
        let out = export(&import(rtf.as_bytes()).unwrap());
        assert!(out.contains("\\mmath"), "the equation is written: {out}");
        assert_eq!(equations(&parse(out.as_bytes()).unwrap()), first, "{out}");
        assert_eq!(to_linear(&parse_linear(&first[0].0)), first[0].0, "well-formed linear text");
    }
}
