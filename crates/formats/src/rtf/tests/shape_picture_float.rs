//! A floating picture as Word saves it (storytold/wordcraft#6221, from #6259): a `\shp` whose
//! `\shpinst` places and wraps it and whose `\shprslt` holds the picture. It opens floating, in the
//! paragraph it is anchored to, which it no longer splits.

use super::*;
use wordcraft_doc::para::{Anchor, Float, FloatAlign, InlineObject, Wrap, WrapText};

fn png_hex() -> String {
    let pixels = image::RgbaImage::from_pixel(1, 1, image::Rgba([40, 80, 160, 255]));
    let mut png = Vec::new();
    pixels.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png.iter().map(|b| format!("{b:02x}")).collect()
}

fn wmf_pict() -> String {
    let wmf: Vec<u8> = [1u16, 9, 0x300, 12, 0, 0, 3, 0, 0, 3, 0, 0].iter().flat_map(|w| w.to_le_bytes()).collect();
    let hex: String = wmf.iter().map(|b| format!("{b:02x}")).collect();
    format!("{{\\pict\\picscalex67\\picscaley67\\picw7939\\pich7939\\picwgoal4501\\pichgoal4501\\wmetafile8 {hex}}}")
}

/// "Before ", a 1-inch PNG picture frame with `words` in its `\shpinst` and `props` among its
/// properties, then " after.", as Word writes it.
fn floating(words: &str, props: &str) -> String {
    let pict = format!("{{\\pict\\pngblip\\picwgoal1440\\pichgoal1440 {}}}", png_hex());
    format!(
        "{{\\rtf1\\ansi\\pard Before {{\\shp{{\\*\\shpinst\\shpleft1440\\shptop720\\shpright2880\\shpbottom2160\\shpbxcolumn\\shpbypara{words}{props}{{\\sp{{\\sn pib}}{{\\sv {pict}}}}}}}{{\\shprslt\\par\\pard{pict}\\par}}}} after.\\par}}"
    )
}

const PICTURE_FRAME: &str = "{\\sp{\\sn shapeType}{\\sv 75}}";

/// The body paragraphs' text without object marks, and the floats of every picture.
fn read(rtf: &str) -> (Vec<String>, Vec<(f32, f32, Float)>) {
    let doc = import(rtf.as_bytes()).unwrap();
    let paras: Vec<_> = doc.body.iter().filter_map(|b| b.as_para()).collect();
    let texts = paras.iter().map(|p| p.plain_text().replace('\u{FFFC}', "")).collect();
    let pictures = paras
        .iter()
        .flat_map(|p| &p.objects)
        .filter_map(|o| match o {
            InlineObject::Image { w, h, float, .. } => Some((*w, *h, float.clone())),
            _ => None,
        })
        .collect();
    (texts, pictures)
}

fn one_float(rtf: &str) -> Float {
    let (texts, pictures) = read(rtf);
    assert_eq!(texts, ["Before  after."], "the picture stays in its paragraph");
    let [(_, _, float)] = pictures.as_slice() else { panic!("{} pictures", pictures.len()) };
    float.clone()
}

#[test]
fn picture_frame_floats_in_its_paragraph() {
    let (texts, pictures) = read(&floating("\\shpwr2\\shpwrk0\\shpfblwtxt0", PICTURE_FRAME));
    assert_eq!(texts, ["Before  after."]);
    let [(w, h, float)] = pictures.as_slice() else { panic!("{} pictures: the pib copy is not read again", pictures.len()) };
    assert_eq!((*w, *h), (72.0, 72.0));
    assert_eq!(float.wrap, Wrap::Square);
    assert_eq!(float.wrap_text, WrapText::BothSides);
    assert_eq!((float.h_rel, float.v_rel), (Anchor::Column, Anchor::Paragraph));
    assert_eq!((float.x, float.y), (72.0, 36.0));
}

#[test]
fn wrapping_words_map_to_the_model() {
    for (words, wrap) in [
        ("\\shpwr1", Wrap::TopAndBottom),
        ("\\shpwr3", Wrap::InFrontOfText),
        ("\\shpwr3\\shpfblwtxt1", Wrap::BehindText),
        ("\\shpwr4", Wrap::Tight),
        ("\\shpwr5", Wrap::Through),
    ] {
        assert_eq!(one_float(&floating(words, PICTURE_FRAME)).wrap, wrap, "{words}");
    }
    for (words, side) in [("\\shpwrk1", WrapText::Left), ("\\shpwrk2", WrapText::Right), ("\\shpwrk3", WrapText::Largest)] {
        let float = one_float(&floating(&format!("\\shpwr2{words}"), PICTURE_FRAME));
        assert_eq!((float.wrap, float.wrap_text), (Wrap::Square, side), "{words}");
    }
}

#[test]
fn shape_without_a_type_is_a_picture_frame() {
    assert_eq!(one_float(&floating("\\shpwr2", "")).wrap, Wrap::Square);
}

#[test]
fn floating_picture_shape_keeps_its_wrapping_and_anchor() -> Result<(), String> {
    let pict = wmf_pict();
    let rtf = format!(
        "{{\\rtf1\\ansi{{\\shp{{\\*\\shpinst\\shpleft6000\\shptop0\\shpright9000\\shpbottom3000\\shpbxmargin\\shpbxignore\\shpbypara\\shpbyignore\\shpwr2\\shpwrk0\\shpfblwtxt0{{\\sp{{\\sn shapeType}}{{\\sv 75}}}}{{\\sp{{\\sn posrelh}}{{\\sv 0}}}}}}{{\\shprslt\\par\\pard{pict}\\par}}}}Paragraph beside the picture.\\par}}"
    );
    let doc = import(rtf.as_bytes())?;
    assert_eq!(doc.body.len(), 1, "the picture stays in its anchor paragraph instead of splitting it");
    let p = doc.body[0].as_para().ok_or("expected paragraph")?;
    assert_eq!(p.plain_text().replace('\u{FFFC}', ""), "Paragraph beside the picture.");
    let Some(InlineObject::Image { float, .. }) = p.objects.first() else {
        return Err(format!("expected floating image, got {:?}", p.objects));
    };
    assert_eq!(float.wrap, Wrap::Square);
    assert_eq!((float.h_rel, float.v_rel), (Anchor::Margin, Anchor::Paragraph));
    assert_eq!((float.x, float.y), (300.0, 0.0));

    // Placement words on `\shp` before `\shpinst`, `dxWrapDistRight` only, `posrelh` 5 (right
    // margin) and `posh` with no anchor word.
    let outer_rtf = format!(
        "{{\\rtf1\\ansi{{\\shp\\shpleft0\\shptop0\\shpbxignore\\shpwr2{{\\*\\shpinst{{\\sp{{\\sn shapeType}}{{\\sv 75}}}}{{\\sp{{\\sn posrelh}}{{\\sv 5}}}}{{\\sp{{\\sn posrelv}}{{\\sv 4}}}}{{\\sp{{\\sn posh}}{{\\sv 3}}}}{{\\sp{{\\sn dxWrapDistRight}}{{\\sv 254000}}}}}}{{\\shprslt{pict}}}}}After\\par}}"
    );
    let outer = import(outer_rtf.as_bytes())?;
    let Some(InlineObject::Image { float, .. }) = outer.body[0].as_para().and_then(|p| p.objects.first()) else {
        return Err("expected floating image from outer \\shp".into());
    };
    assert_eq!(float.wrap, Wrap::Square);
    assert_eq!((float.h_rel, float.v_rel), (Anchor::RightMargin, Anchor::TopMargin));
    assert_eq!(float.h_align, Some(FloatAlign::End));
    assert!((float.dist - 20.0).abs() < 0.01, "{}", float.dist);

    let align_only_rtf = format!(
        "{{\\rtf1\\ansi{{\\shp{{\\*\\shpinst{{\\sp{{\\sn shapeType}}{{\\sv 75}}}}{{\\sp{{\\sn posh}}{{\\sv 2}}}}}}{{\\shprslt{pict}}}}}Text\\par}}"
    );
    let align_only = import(align_only_rtf.as_bytes())?;
    let Some(InlineObject::Image { float, .. }) = align_only.body[0].as_para().and_then(|p| p.objects.first()) else {
        return Err("expected floating image with posh alone".into());
    };
    assert_eq!(float.wrap, Wrap::InFrontOfText);
    assert_eq!(float.h_align, Some(FloatAlign::Center));

    // A shape result that is not a picture keeps its paragraph breaks (a shape with no geometry
    // of its own: a text-less preset such as a rectangle is drawn instead of its result).
    let non_pic_rtf = r"{\rtf1\ansi{\shp{\*\shpinst{\sp{\sn shapeType}{\sv 0}}}{\shprslt First\par Second}}\par}";
    let non_pic = import(non_pic_rtf.as_bytes())?;
    assert_eq!(non_pic.plain_text(wordcraft_doc::StoryRef::Body).trim(), "First\nSecond");
    Ok(())
}

#[test]
fn text_box_result_keeps_its_paragraphs() {
    let rtf = r"{\rtf1\ansi\pard Before {\shp{\*\shpinst\shpleft0\shptop0\shpright2000\shpbottom600\shpwr2{\sp{\sn shapeType}{\sv 202}}}{\shprslt\par\pard Fallback\par}} after.\par}";
    let (texts, pictures) = read(rtf);
    assert!(pictures.is_empty());
    assert_eq!(texts, ["Before ", "Fallback", " after."]);
}
