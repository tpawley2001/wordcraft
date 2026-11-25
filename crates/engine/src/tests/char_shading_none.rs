//! Character Shading > No Color over shading from the paragraph style (#4777): the text ends up
//! unshaded through an explicit "no shading" override, and Undo brings the style's shading back.
//! Removing a direct colour where no style shades the text writes no override.

use serde_json::{Value, json};
use wordcraft_doc::props::{CharProps, Rgb, Shade};

use crate::Session;

fn run(s: &mut Session, cmd: &str, v: Value) -> Value {
    s.run(cmd, &v).unwrap_or_else(|e| panic!("{cmd} {v}: {e:?}"))
}

const YELLOW: Rgb = Rgb(0xFF, 0xFF, 0x00);

/// One paragraph of text; with `style_shade`, in a paragraph style whose text is shaded that colour.
fn session(style_shade: Option<Rgb>) -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "text.insert", json!({"text": "Shade me"}));
    if let Some(c) = style_shade {
        let mut st = s.doc.styles.get("Normal").cloned().unwrap();
        st.id = "Shaded".into();
        st.name = "Shaded".into();
        st.based_on = Some("Normal".into());
        st.chr = CharProps { shading: Some(Shade::Color(c)), ..CharProps::default() };
        std::sync::Arc::make_mut(&mut s.doc.styles).upsert(st);
        s.doc.para_mut(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap().props.style = Some("Shaded".into());
    }
    run(&mut s, "select.all", json!({}));
    s
}

/// Each run's own shading and its resolved shading.
fn shading(s: &Session) -> Vec<(Option<Shade>, Option<Rgb>)> {
    let p = s.doc.body.first().and_then(|b| b.as_para()).unwrap();
    p.runs.iter().map(|r| (r.props.shading, s.doc.styles.resolve_char(p.props.style.as_deref(), &r.props).shading)).collect()
}

#[test]
fn no_color_over_style_shading_unshades_and_undo_restores_it() {
    let mut s = session(Some(YELLOW));
    assert!(shading(&s).iter().all(|(_, r)| *r == Some(YELLOW)));
    run(&mut s, "format.shading", json!({"color": null}));
    assert!(shading(&s).iter().all(|(own, r)| *own == Some(Shade::None) && r.is_none()), "{:?}", shading(&s));
    run(&mut s, "edit.undo", json!({}));
    assert!(shading(&s).iter().all(|(_, r)| *r == Some(YELLOW)));
}

#[test]
fn no_color_on_direct_shading_removes_the_direct_colour() {
    // Over a shaded style: the text shows no shading.
    let mut s = session(Some(YELLOW));
    run(&mut s, "format.shading", json!({"color": "00FFFF"}));
    assert!(shading(&s).iter().all(|(_, r)| *r == Some(Rgb(0, 0xFF, 0xFF))));
    run(&mut s, "format.shading", json!({"color": null}));
    assert!(shading(&s).iter().all(|(_, r)| r.is_none()), "{:?}", shading(&s));
    // With no style shading: the direct value goes, and no override is left behind.
    let mut s = session(None);
    run(&mut s, "format.shading", json!({"color": "00FFFF"}));
    run(&mut s, "format.shading", json!({"color": null}));
    assert!(shading(&s).iter().all(|(own, r)| own.is_none() && r.is_none()), "{:?}", shading(&s));
}
