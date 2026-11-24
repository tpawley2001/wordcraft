//! Advances Word gives the characters Windows-1252 shares with Chinese text when SimSun (宋体) is
//! missing: measured in Word's PDF of a run hinted East Asian (`w:hint="eastAsia"`) with SimSun as
//! its East Asian font, 20 pt, ten copies between two ideographs.

use wordcraft_fonts::word_widths::missing_font_advance;

/// (character, advance in em). © is not here: Word keeps it in the Latin font even in a hinted run.
const WORD: &[(char, f64)] = &[
    ('•', 0.5),
    ('“', 1.0),
    ('”', 1.0),
    ('‘', 1.0),
    ('’', 1.0),
    ('…', 1.0),
    ('—', 1.0),
    ('–', 1.0),
    ('§', 1.0),
    ('×', 1.0),
    ('·', 1.0),
    ('°', 1.0),
    ('±', 1.0),
    ('÷', 1.0),
    ('€', 1.0),
    ('é', 0.5),
    ('™', 0.5),
];

#[test]
fn simsun_gives_shared_characters_words_widths() {
    for family in ["SimSun", "宋体"] {
        for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
            for &(c, want) in WORD {
                let got = missing_font_advance(family, bold, italic, c);
                assert!(got.is_some_and(|g| (g - want).abs() < 1e-9), "{family} bold={bold} italic={italic} {c:?}: {got:?}, Word {want}");
            }
        }
    }
}

#[test]
fn simsun_ascii_stays_half_width() {
    for c in ['a', 'Z', '0', ' ', '.'] {
        assert_eq!(missing_font_advance("SimSun", false, false, c), Some(0.5), "{c:?}");
    }
}
