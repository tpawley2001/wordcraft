//! A small "flow" model every text format maps to and from: paragraphs with a kind (heading,
//! quote, code…), list membership, alignment and formatted inline spans; tables of cells holding
//! blocks. [`to_doc`] and [`from_doc`] convert between it and the full [`Document`].

use std::sync::Arc;

use wordcraft_doc::numbering::{AbstractNum, Level, ListKind, Num, levels_for};
use wordcraft_doc::para::{InlineObject, OBJ, PAGE_BREAK, RubyAlign, Run, ruby_raise};
use wordcraft_doc::props::{
    Border, BorderStyle, Borders, CellProps, CharProps, NumRef, ParaProps, PropChange, RowProps, TextColor, Underline, VAlign, VMerge, VertAlign,
};
use wordcraft_doc::section::NumFormat;
use wordcraft_doc::styles::{Style, StyleKind};
use wordcraft_doc::{Align, Block, Blocks, Document, Paragraph, Revision, RevisionKind, Rgb, Table, para_block};

mod color;
mod from_doc;
mod media;
pub mod odf_object;
pub(crate) mod ole_object;
mod to_doc;
mod types;

pub use color::parse_color;
pub use from_doc::{
    ListCounter, count_list_para, flow_paras, flow_paras_with, from_doc, from_doc_counting_from, from_doc_counting_with, from_doc_tracked,
    from_doc_with, is_custom_char_style, is_custom_style, is_fixed_char_style, is_fixed_style, is_mono, para_kind, part_flow, style_look,
    tabs_from_indent,
};
pub use media::{base64_decode, base64_encode, data_uri, decode_bounded, image_px, make_img, mime_of, percent_decode, sized_img, sniff_image};
pub use to_doc::{OUTLINE_PENDING, char_props, format_revision, part_blocks, to_doc, to_doc_in};
pub use types::{
    Affix, BoxLook, CODE_STYLE, Cell, CellPic, Chain, Chart, Conn, ExplicitList, FBlock, FComment, FTable, Flow, FlowOpts, Fmt, FmtChange, Group,
    Img, Inline, Kind, Label, LabelChr, LabelFont, ListInfo, MAX_DEPTH, MAX_FONT_NAME, MAX_GROUP_DEPTH, MAX_LINK, MAX_STYLE_ID, MONO_FONT, Member,
    Meta, ObjRev, OdfObject, OleObject, Para, RUBY_BASE_SIZE, RevMark, RowGap, Spacing, TableExtra, clean_text, equations_as_text, flatten_tables,
    kept_font, kept_link, ranged_anchors, ruby_as_text, ruby_object, shows_nothing, style_id,
};
pub(crate) use types::{Dropped, begin_import, dropped, ruby_default_size};

thread_local! {
    /// The kinds of [`Dropped`] already reported for the document being imported on this thread.
    /// Per thread because a document is parsed and built on one, and the parsers drop things
    /// from places that have no log of their own to hand.
    static REPORTED: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ASK and SET show nothing (layout shows no result for them): no text export writes the
    /// result they hold, from the document or from a flow with fields; ODT keeps it.
    #[test]
    fn ask_and_set_fields_export_no_text() {
        let mut doc = wordcraft_doc::Document::from_text("Before after");
        if let Ok(p) = doc.para_mut(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)) {
            for instr in ["SET name other", "ASK other \"Prompt\""] {
                let field = wordcraft_doc::para::InlineObject::Field {
                    instr: instr.into(),
                    result: "SECRETVALUE".into(),
                    locked: false,
                    dirty: false,
                    code: false,
                    form: String::new(),
                    code_paras: None,
                };
                p.insert_object(7, field, &Default::default()).unwrap();
            }
        }
        for (name, out) in [
            ("markdown", crate::markdown::export(&doc)),
            ("html", crate::html::export(&doc)),
            ("latex", crate::latex::export(&doc)),
            ("rtf", crate::rtf::export(&doc)),
        ] {
            assert!(out.contains("Before"), "{name}: {out}");
            assert!(!out.contains("SECRETVALUE"), "{name}: {out}");
        }
        let flow = from_doc_with(&doc, FlowOpts { fields: true, ..Default::default() });
        assert!(!crate::html::export_flow(&flow, "en").contains("SECRETVALUE"));
        // The flow keeps the result for ODT.
        let kept = flow
            .blocks
            .iter()
            .any(|b| matches!(b, FBlock::Para(p) if p.inlines.iter().any(|i| matches!(i, Inline::Field { result, .. } if result == "SECRETVALUE"))));
        assert!(kept);
    }

    /// A chart WordCraft can't edit but whose data was read becomes a chart in the ODT flow
    /// (written as an ODF chart object), and stays out of other formats' flows (#7236).
    #[test]
    fn a_chart_with_only_its_data_becomes_a_chart_for_odt() {
        use wordcraft_doc::chart::{ChartSpec, ChartType};
        use wordcraft_doc::graphic::{Graphic, GraphicKind};
        let data = std::sync::Arc::new(ChartSpec::sample(ChartType::Column));
        let graphic = Graphic { kind: GraphicKind::Chart, w: 300.0, h: 200.0, chart_data: Some(data.clone()), ..Default::default() };
        let obj = wordcraft_doc::para::InlineObject::Graphic {
            w: 300.0,
            h: 200.0,
            alt: String::new(),
            float: Default::default(),
            graphic: std::sync::Arc::new(graphic),
        };
        let mut doc = wordcraft_doc::Document::from_text("Chart");
        doc.insert_object(&wordcraft_doc::Pos::body(0, 0), obj, &Default::default()).unwrap();
        let charts = |opts: FlowOpts| {
            from_doc_with(&doc, opts)
                .blocks
                .iter()
                .flat_map(|b| match b {
                    FBlock::Para(p) => p.inlines.iter().filter_map(|i| if let Inline::Chart(c) = i { Some(c.spec.clone()) } else { None }).collect(),
                    _ => Vec::new(),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(charts(FlowOpts { paras: true, boxes: true, ..Default::default() }), [data]);
        assert!(charts(FlowOpts::tracked()).is_empty(), "RTF's flow");
        assert!(charts(FlowOpts { boxes: true, ..Default::default() }).is_empty(), "plain text's flow");
    }

    #[test]
    fn percent_decode_requires_hex_digits() {
        assert_eq!(percent_decode("%+A"), b"%+A".to_vec());
        assert_eq!(percent_decode("%-A"), b"%-A".to_vec());
        assert_eq!(percent_decode("%G1"), b"%G1".to_vec());
        assert_eq!(percent_decode("%41"), b"A".to_vec());
    }

    #[test]
    fn insert_covered_is_bounded_on_hostile_rowspan() {
        // Many rows each carrying the maximum rowspan would be O(rows × rowspan) covered cells;
        // the work cap must keep insertion bounded (and quick) instead of exhausting memory.
        let mut t = FTable {
            rows: (0..20_000).map(|_| vec![Cell { rowspan: 1000, ..Default::default() }]).collect(),
            widths: Vec::new(),
            borderless: false,
            extra: None,
            kept: None,
            wrap: None,
        };
        t.insert_covered();
        assert!(t.rows.iter().all(|r| r.len() <= 64), "a row grew past the column cap");
    }

    #[test]
    fn base64_round_trip() {
        for data in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0, 255, 128, 7]] {
            let e = base64_encode(data);
            assert_eq!(base64_decode(&e).unwrap(), data, "{e}");
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert!(base64_decode("@@").is_none());
        assert_eq!(data_uri("data:text/plain,a%20b").unwrap(), b"a b");
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#f00"), Some(Rgb(255, 0, 0)));
        assert_eq!(parse_color("#f00f"), Some(Rgb(255, 0, 0)));
        assert_eq!(parse_color("#0080FF"), Some(Rgb(0, 128, 255)));
        assert_eq!(parse_color("#0080FFff"), Some(Rgb(0, 128, 255)));
        // A colour with alpha is composited over the white page it lands on (#0080ff at 50%).
        assert_eq!(parse_color("#0080ff80"), Some(Rgb(127, 191, 255)));
        assert_eq!(parse_color("rgb(1, 2, 3)"), Some(Rgb(1, 2, 3)));
        assert_eq!(parse_color("rgb(1 2 3)"), Some(Rgb(1, 2, 3)));
        assert_eq!(parse_color("rgb(1 2 3 / 50%)"), Some(Rgb(128, 129, 129)));
        assert_eq!(parse_color("hsl(0, 100%, 50%)"), Some(Rgb(255, 0, 0)));
        assert_eq!(parse_color("hsl(120deg 100% 50%)"), Some(Rgb(0, 255, 0)));
        assert_eq!(parse_color("hsla(240, 100%, 50%, 0.8)"), Some(Rgb(51, 51, 255)));
        assert_eq!(parse_color("navy"), Some(Rgb(0, 0, 128)));
        assert_eq!(parse_color("#zz"), None);
        assert_eq!(parse_color("rgb(1)"), None);
    }

    #[test]
    fn list_labels() {
        let mut c = ListCounter::default();
        let o = |level| ListInfo { ordered: true, level, start: 1, ..Default::default() };
        assert_eq!(c.label(o(0)), "1.");
        assert_eq!(c.label(o(1)), "a.");
        assert_eq!(c.label(o(1)), "b.");
        assert_eq!(c.label(o(0)), "2.");
        assert_eq!(c.label(ListInfo { ordered: false, level: 0, start: 1, ..Default::default() }), "•");
    }

    #[test]
    fn covered_cells_inserted() {
        let mut t = FTable {
            rows: vec![vec![Cell { rowspan: 2, ..Default::default() }, Cell::default()], vec![Cell::default()]],
            widths: vec![],
            borderless: false,
            extra: None,
            kept: None,
            wrap: None,
        };
        t.insert_covered();
        assert_eq!(t.rows[1].len(), 2);
        assert!(t.rows[1][0].covered);
    }

    #[test]
    fn trim_drops_a_long_run_of_blank_spans_in_linear_time() {
        // Separately formatted line breaks don't merge; each used to be removed with
        // `Vec::remove(0)`, shifting all the rest (quadratic).
        let mut p = Para::default();
        let (b, i) = (Fmt { bold: true, ..Default::default() }, Fmt { italic: true, ..Default::default() });
        for _ in 0..200_000 {
            p.push_text("\n", &b);
            p.push_text(" ", &i);
        }
        p.push_text("  x ", &Fmt::default());
        let t = std::time::Instant::now();
        p.trim();
        // A fraction of a second; `Vec::remove(0)` per span ran past 6 minutes.
        assert!(t.elapsed() < std::time::Duration::from_secs(10), "{:?}", t.elapsed());
        assert_eq!(p.inlines, vec![Inline::Text("x".into(), Fmt::default())]);
        // The first span left keeps its formatting and loses only its leading blanks.
        let mut p = Para::default();
        p.push_text(" \t", &b);
        p.push_text(" a ", &i);
        p.push_text("b ", &b);
        p.trim();
        assert_eq!(p.inlines, vec![Inline::Text("a ".into(), i), Inline::Text("b".into(), b)]);
    }
}
