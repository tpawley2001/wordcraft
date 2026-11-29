//! Text in a symbol font (`\fcharset2`: Wingdings, Symbol, Webdings…) reads as the font's own codes,
//! from 0x80 as U+F000 + the byte, the form a Word symbol character takes (`w:sym w:char="F093"`);
//! and each section's header and footer stories survive an RTF save (`\header`, `\headerl`,
//! `\headerr`, `\headerf` and the footer forms, `\facingp`), per the RTF 1.9.1 specification.

use super::*;
use wordcraft_doc::Block;

fn story_text(doc: &Document, id: Option<u32>) -> String {
    let part = id.and_then(|id| doc.parts.get(&id)).expect("story");
    part.blocks.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect::<Vec<_>>().join("|")
}

// --- #6014: symbol charset --------------------------------------------------------------------

/// A symbol font (`\fcharset2`) reads its bytes as its own codes, whatever the document's code
/// page. Read in Windows-1252, Wingdings' 0x93 became a quotation mark; read in Windows-1251, its
/// arrow and check mark became Cyrillic letters.
#[test]
fn a_symbol_font_reads_its_bytes_as_its_own_codes() {
    let f = parse(br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fnil\fcharset2 Wingdings;}}\f0 A{\f1 \'4a\'93\'d8\'fc}B\par}").unwrap();
    assert_eq!(texts(&f), ["Normal:AJ\u{F093}\u{F0D8}\u{F0FC}B"]);
    let f = parse(
        br"{\rtf1\ansi\ansicpg1251\deff0{\fonttbl{\f0\fcharset204 Arial;}{\f1\fnil\fcharset2 Wingdings;}}\f0 \'cc\'e8\'f0{\f1 \'d8\'e8\'fc}\par}",
    )
    .unwrap();
    assert_eq!(texts(&f), ["Normal:Мир\u{F0D8}\u{F0E8}\u{F0FC}"]);
    // The symbol character stays in its own font's run.
    let f = parse(br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fcharset2 Wingdings;}}{\f1 \'93}\par}").unwrap();
    let FBlock::Para(p) = &f.blocks[0] else { panic!() };
    assert!(p.inlines.iter().any(|i| matches!(i, Inline::Text(t, fmt) if t == "\u{F093}" && fmt.font.as_deref() == Some("Wingdings"))));
}

/// A symbol default font's page is for text set in it: the font table's names, and text in a font
/// selected with `\f` (a monospace one too), are read in the document's code page. An explicit
/// `\cpg` before `\fcharset2` stays the entry's code page, as one after it does.
#[test]
fn a_symbol_default_font_reads_only_its_own_text_as_codes() {
    let run_font = |f: &Flow, text: &str| {
        f.blocks.iter().find_map(|b| match b {
            FBlock::Para(p) => p.inlines.iter().find_map(|i| match i {
                Inline::Text(t, fmt) if t.trim() == text => Some(fmt.font.as_deref().map(str::to_string)),
                _ => None,
            }),
            FBlock::Table(_) => None,
        })
    };
    let f = parse(
        br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fnil\fcharset2 Symbol;}{\f1\fcharset0 Caf\'e9 Sans;}{\f2 Courier New;}}\'b7 {\f1 caf\'e9}{\f2 na\'efve}\par}",
    )
    .unwrap();
    assert_eq!(texts(&f), ["Normal:\u{F0B7} cafénaïve"]);
    assert_eq!(run_font(&f, "café"), Some(Some("Café Sans".to_string())));
    let f = parse(br"{\rtf1\ansi\deff1{\fonttbl{\f0 Arial;}{\f1\fcharset2 Symbol;}{\f2\fcharset0 Caf\'e9 Sans;}}\f2 caf\'e9\par}").unwrap();
    assert_eq!(texts(&f), ["Normal:café"]);
    assert_eq!(run_font(&f, "café"), Some(Some("Café Sans".to_string())));
    for rtf in [
        &br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\cpg1252\fcharset2 Odd;}}{\f1 \'93}\par}"[..],
        br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fcharset2\cpg1252 Odd;}}{\f1 \'93}\par}",
    ] {
        assert_eq!(texts(&parse(rtf).unwrap()), ["Normal:\u{201C}"]);
    }
}

/// A font's code page lasts as long as the font: `\pard` keeps both, and `\plain` makes the
/// default font and its page current again. The symbol page is for body text only, so a symbol
/// font selected before `\info` leaves the title in the document's code page.
#[test]
fn a_code_page_lasts_as_long_as_its_font() {
    for (rtf, want) in [
        (&br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fnil\fcharset2 Symbol;}{\f1\fcharset0 Arial;}}\f1\pard \'93\par}"[..], "\u{201C}"),
        (br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fnil\fcharset2 Wingdings;}}\f1\pard \'b7\par}", "\u{F0B7}"),
        (br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fnil\fcharset2 Wingdings;}}\f1\pard \'93\par}", "\u{F093}"),
        (br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fcharset204 Arial CYR;}}\f1\pard \'c4\par}", "Д"),
        (br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fnil\fcharset2 Wingdings;}}\f1 \'b7\plain \'b7\par}", "\u{F0B7}·"),
        (br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fnil\fcharset2 Wingdings;}}{\f1 \'93}\plain \'93\par}", "\u{F093}\u{201C}"),
        (br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fnil\fcharset2 Symbol;}{\f1\fcharset0 Arial;}}\f1 \'93\plain \'b7\par}", "\u{201C}\u{F0B7}"),
        (br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fcharset204 Arial CYR;}}\f1 \'c4\plain \'c4\par}", "ДÄ"),
    ] {
        assert_eq!(texts(&parse(rtf).unwrap()), [format!("Normal:{want}")]);
    }
    let f = parse(br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fnil\fcharset2 Symbol;}}\f1{\info{\title Caf\'e9}}\'b7\par}").unwrap();
    assert_eq!(f.meta.title, "Café");
    assert_eq!(texts(&f), ["Normal:\u{F0B7}"]);
}

/// A symbol character read from a symbol font is saved back in that font and reads back the same.
#[test]
fn a_symbol_font_character_round_trips() {
    let before = import(br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fcharset2 Wingdings;}}A{\f1 \'93\'d8}B\par}").unwrap();
    let after = import(export(&before).as_bytes()).unwrap();
    let runs = |d: &Document| {
        d.body
            .iter()
            .filter_map(|b| b.as_para())
            .flat_map(|p| {
                let text = p.plain_text();
                p.run_ranges().map(move |(r, cp)| (text.get(r).unwrap_or_default().to_string(), cp.font.clone())).collect::<Vec<_>>()
            })
            .filter(|(t, _)| t.contains('\u{F093}'))
            .collect::<Vec<_>>()
    };
    assert_eq!(runs(&before), [("\u{F093}\u{F0D8}".to_string(), Some("Wingdings".to_string()))]);
    assert_eq!(runs(&after), runs(&before));
}

// --- #4593: section headers and footers on save -----------------------------------------------

/// A section export must carry the stories named by its section properties.
#[test]
fn rtf_export_keeps_section_headers_and_footers() {
    let input = br"{\rtf1\ansi\sectd\titlepg
{\header \pard\qc TEST HEADER ONE\par}
{\headerf \pard TEST FIRST HEADER\par}
{\footer \pard TEST FOOTER ONE\par}
\pard TEST BODY ONE\sect
\sectd{\header \pard TEST HEADER TWO\par}
{\footer \pard TEST FOOTER TWO\par}
\pard TEST BODY TWO\par}";
    let before = import(input).unwrap();
    let after = import(export(&before).as_bytes()).unwrap();
    let stories = |d: &Document| {
        d.sections()
            .into_iter()
            .map(|(_, sec)| {
                [sec.headers.default, sec.headers.first, sec.footers.default].map(|id| {
                    id.and_then(|id| d.parts.get(&id))
                        .map(|part| part.blocks.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect::<Vec<_>>().join("|"))
                })
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(stories(&after), stories(&before));
    assert_eq!(model::from_doc(&after).blocks.len(), model::from_doc(&before).blocks.len());
}

/// All six section-story destinations retain their text, formatting and header tables.
#[test]
fn rtf_export_keeps_all_header_footer_destinations_and_shared_resources() {
    let input = br"{\rtf1\ansi\deff0
{\fonttbl{\f0 TEST BASE;}{\f1 TEST FONT;}}
{\colortbl;\red12\green34\blue56;}
\sectd\titlepg
{\header \pard\f1\cf1\b TEST HEADER\par
\trowd\cellx2000\pard\plain\intbl TEST CELL\cell\row}
{\headerf \pard TEST FIRST HEADER\par}
{\headerl \pard TEST EVEN HEADER\par}
{\footer \pard TEST FOOTER\par}
{\footerf \pard TEST FIRST FOOTER\par}
{\footerl \pard TEST EVEN FOOTER\par}
\pard\plain TEST BODY\par}";
    let mut before = import(input).unwrap();
    let original_header = before.parts.get(&before.last_section.headers.default.unwrap()).unwrap();
    assert!(original_header.blocks.iter().any(|b| matches!(&**b, Block::Table(_))), "synthetic input has a header table");
    before.settings.even_odd_headers = true;
    let encoded = export(&before);
    assert!(encoded.contains("\\facingp"), "even-page stories need the document flag: {encoded}");
    for destination in ["headerr", "headerf", "headerl", "footerr", "footerf", "footerl"] {
        assert!(encoded.contains(&format!("{{\\{destination} ")), "{destination}: {encoded}");
    }
    let after = import(encoded.as_bytes()).unwrap();
    let section = &after.last_section;
    for (id, expected) in [
        (section.headers.first, "TEST FIRST HEADER"),
        (section.headers.even, "TEST EVEN HEADER"),
        (section.footers.default, "TEST FOOTER"),
        (section.footers.first, "TEST FIRST FOOTER"),
        (section.footers.even, "TEST EVEN FOOTER"),
    ] {
        assert_eq!(story_text(&after, id), expected);
    }
    let part = after.parts.get(&section.headers.default.unwrap()).unwrap();
    let heading = part.blocks.iter().find_map(|b| b.as_para()).unwrap();
    assert!(heading.run_ranges().any(|(_, cp)| cp.bold == Some(true) && cp.font.as_deref() == Some("TEST FONT")));
    assert!(heading.run_ranges().any(|(_, cp)| cp.color == Some(wordcraft_doc::TextColor::Rgb(wordcraft_doc::Rgb(12, 34, 56)))));
    let table = part.blocks.iter().find_map(|b| if let Block::Table(t) = &**b { Some(t) } else { None }).unwrap();
    assert_eq!(table.rows[0].cells[0].blocks[0].as_para().unwrap().plain_text(), "TEST CELL");
    assert_eq!(after.body.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect::<Vec<_>>().join("|"), "TEST BODY");
}

/// Omitted headers remain linked, while explicit empty headers clear inherited content.
#[test]
fn rtf_export_distinguishes_linked_and_explicitly_empty_headers() {
    let input = br"{\rtf1\ansi\sectd
{\header \pard TEST HEADER\par}\pard TEST ONE\sect
\sectd\pard TEST TWO\sect
\sectd{\header }\pard TEST THREE\par}";
    let before = import(input).unwrap();
    let encoded = export(&before);
    let after = import(encoded.as_bytes()).unwrap();
    let sections = after.sections();
    assert_eq!(sections.len(), 3);
    assert!(sections[0].1.headers.default.is_some());
    assert!(sections[1].1.headers.default.is_none(), "an omitted destination stays linked");
    let empty = sections[2].1.headers.default.unwrap();
    assert!(
        after.parts.get(&empty).unwrap().blocks.iter().all(|b| b.as_para().is_some_and(|p| p.plain_text().is_empty())),
        "an empty destination clears the inherited story"
    );
}

/// Facing-page activation survives RTF round trips without enabling dormant even stories.
#[test]
fn rtf_roundtrip_keeps_even_odd_header_setting() {
    for (control, enabled) in [("", false), ("\\facingp", true), ("\\facingp1", true), ("\\facingp0", false), ("\\facingp\\facingp0", false)] {
        let input = format!(
            "{{\\rtf1\\ansi{control}\\sectd{{\\header TEST DEFAULT HEADER\\par}}{{\\headerl TEST EVEN HEADER\\par}}\
             {{\\footer TEST DEFAULT FOOTER\\par}}{{\\footerl TEST EVEN FOOTER\\par}}\\pard TEST BODY\\page TEST SECOND PAGE\\par}}"
        );
        let before = import(input.as_bytes()).unwrap();
        assert_eq!(before.settings.even_odd_headers, enabled, "import {control:?}");
        let encoded = export(&before);
        assert_eq!(encoded.contains("\\facingp"), enabled, "export {control:?}");
        for destination in if enabled { ["headerr", "footerr"] } else { ["header", "footer"] } {
            assert!(encoded.contains(&format!("{{\\{destination} ")), "{encoded}");
        }
        let after = import(encoded.as_bytes()).unwrap();
        assert_eq!(after.settings.even_odd_headers, enabled, "reimport {control:?}");
        for (id, expected) in [
            (after.last_section.headers.default, "TEST DEFAULT HEADER"),
            (after.last_section.headers.even, "TEST EVEN HEADER"),
            (after.last_section.footers.default, "TEST DEFAULT FOOTER"),
            (after.last_section.footers.even, "TEST EVEN FOOTER"),
        ] {
            assert_eq!(story_text(&after, id), expected);
        }
    }
}

/// Header/footer and skipped destinations cannot change the document-wide facing-page setting.
#[test]
fn rtf_facing_pages_ignore_story_local_and_skipped_controls() {
    for (control, local, enabled) in [("", "\\facingp", false), ("\\facingp", "\\facingp0", true)] {
        let input = format!(
            "{{\\rtf1\\ansi{control}\\sectd{{\\header {local} TEST HEADER\\par}}\
             {{\\footer {local} TEST FOOTER\\par}}{{\\*\\testskip {local}}}\\pard TEST BODY\\par}}"
        );
        let doc = import(input.as_bytes()).unwrap();
        assert_eq!(doc.settings.even_odd_headers, enabled, "{input}");
    }
}
