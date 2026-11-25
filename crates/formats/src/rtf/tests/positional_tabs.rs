//! Positional (alignment) tabs in RTF (#7294): an optional leader word (`\ptablnone`, `\ptabldot`,
//! `\ptablminus`, `\ptabluscore`, `\ptablmdot`) followed by one alignment word (`\pmartabql/qc/qr`
//! relative to the margins, `\pindtabql/qc/qr` relative to the indents), which is the tab itself.

use super::*;
use wordcraft_doc::Document;
use wordcraft_doc::para::{InlineObject, PTabAlign, PTabBase};
use wordcraft_doc::props::TabLeader;

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap()
}

type Tab = (PTabAlign, PTabBase, TabLeader);

/// Every positional tab of the body paragraphs, in order.
fn tabs(d: &Document) -> Vec<Tab> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| &p.objects)
        .filter_map(|o| match o {
            InlineObject::PositionalTab { align, relative_to, leader } => Some((*align, *relative_to, *leader)),
            _ => None,
        })
        .collect()
}

fn first_text(d: &Document) -> String {
    d.body.iter().find_map(|b| b.as_para()).unwrap().plain_text()
}

#[test]
fn dotted_right_margin_tab_opens_as_a_positional_tab() {
    let d = open(r"\pard Name\ptabldot\pmartabqr Page 7\par");
    assert_eq!(tabs(&d), [(PTabAlign::Right, PTabBase::Margin, TabLeader::Dot)]);
    assert_eq!(first_text(&d), "Name\tPage 7");
}

#[test]
fn all_six_alignment_words() {
    let d = open(r"\pard a\pmartabql b\pmartabqc c\pmartabqr d\pindtabql e\pindtabqc f\pindtabqr g\par");
    use PTabAlign::*;
    use PTabBase::*;
    let none = TabLeader::None;
    assert_eq!(
        tabs(&d),
        [(Left, Margin, none), (Center, Margin, none), (Right, Margin, none), (Left, Indent, none), (Center, Indent, none), (Right, Indent, none)]
    );
    assert_eq!(first_text(&d), "a\tb\tc\td\te\tf\tg");
}

#[test]
fn every_leader_word_and_leader_applies_to_the_next_tab_only() {
    let d = open(
        r"\pard a\ptablnone\pmartabqr b\ptabldot\pmartabqr c\ptablminus\pmartabqr d\ptabluscore\pmartabqr e\ptablmdot\pmartabqr f\pmartabqr g\par",
    );
    let leaders: Vec<TabLeader> = tabs(&d).into_iter().map(|t| t.2).collect();
    use TabLeader::*;
    assert_eq!(leaders, [None, Dot, Hyphen, Underscore, MiddleDot, None]);
}

#[test]
fn round_trip_keeps_every_tab() {
    let src = r"\pard x\ptabldot\pmartabqr y\ptablmdot\pindtabqc z\pmartabql w\par";
    let d = open(src);
    assert_eq!(tabs(&d).len(), 3);
    let out = export(&d);
    assert!(out.contains(r"\ptabldot\pmartabqr"), "{out}");
    assert!(out.contains(r"\ptablmdot\pindtabqc"), "{out}");
    assert!(out.contains(r"\pmartabql"), "{out}");
    assert!(!out.contains(r"\tab "), "a positional tab is not also written as an ordinary tab: {out}");
    let again = import(out.as_bytes()).unwrap();
    assert_eq!(tabs(&again), tabs(&d));
    assert_eq!(first_text(&again), "x\ty\tz\tw");
}
