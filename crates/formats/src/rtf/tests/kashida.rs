//! Kashida justification (`\qk0` low, `\qk10` medium, `\qk20` high, RTF 1.9.1: the share of the
//! line kashida take) is read into the paragraph's and the paragraph style's alignment and written
//! back; `\qj` stays plain justification.

use super::*;
use wordcraft_doc::props::{Kashida, ParaProps};

fn paras(rtf: &str) -> Vec<ParaProps> {
    let d = import(rtf.as_bytes()).unwrap();
    d.body.iter().filter_map(|b| b.as_para()).map(|p| p.props.clone()).collect()
}

const BODY: &str = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\pard\qk0 A\par\pard\qk10 B\par\pard\qk20 C\par\pard\qj D\par\pard\qk20\qc E\par}";

fn levels(p: &[ParaProps]) -> Vec<(Option<Align>, Option<Kashida>)> {
    p.iter().map(|p| (p.align, p.kashida.filter(|_| p.align == Some(Align::Justify)))).collect()
}

#[test]
fn kashida_levels_read_and_write_back() {
    let want = vec![
        (Some(Align::Justify), Some(Kashida::Low)),
        (Some(Align::Justify), Some(Kashida::Medium)),
        (Some(Align::Justify), Some(Kashida::High)),
        (Some(Align::Justify), None),
        (Some(Align::Center), None),
    ];
    let p = paras(BODY);
    assert_eq!(levels(&p), want);
    let exported = export(&import(BODY.as_bytes()).unwrap());
    for w in ["\\qk0", "\\qk10", "\\qk20", "\\qj"] {
        assert!(exported.contains(w), "{w} in: {exported}");
    }
    assert_eq!(levels(&paras(&exported)), want, "{exported}");
}

#[test]
fn a_styles_kashida_level_round_trips() {
    let rtf = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}{\stylesheet{\s0 Normal;}{\s15\qk10 Stretched;}}\pard\s15 A\par}";
    let d = import(rtf.as_bytes()).unwrap();
    let st = d.styles.find("Stretched").unwrap();
    assert_eq!((st.para.align, st.para.kashida), (Some(Align::Justify), Some(Kashida::Medium)));
    let again = import(export(&d).as_bytes()).unwrap();
    let st = again.styles.find("Stretched").unwrap();
    assert_eq!((st.para.align, st.para.kashida), (Some(Align::Justify), Some(Kashida::Medium)));
}
