//! Text in a symbol font (`\fcharset2`: Wingdings, Symbol, Webdings…) reads as the font's own codes,
//! from 0x80 as U+F000 + the byte, the form a Word symbol character takes (`w:sym w:char="F093"`).

use super::*;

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
