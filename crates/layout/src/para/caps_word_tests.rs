//! All Caps / Small Caps capitals as Microsoft 365 Word draws them (Word's own PDF, 2026-11-24):
//! `(w:lang, character, drawn character)`.

use super::chars::upper_char_for;

const WORD: &[(Option<&str>, char, char)] = &[
    (None, '\u{B5}', '\u{B5}'),                // µ -> µ
    (None, '\u{17F}', '\u{17F}'),              // ſ -> ſ
    (None, '\u{3F5}', '\u{3F5}'),              // ϵ -> ϵ
    (None, '\u{345}', '\u{345}'),              // ͅ -> ͅ
    (None, '\u{1E9B}', '\u{1E9B}'),            // ẛ -> ẛ
    (None, '\u{250}', '\u{250}'),              // ɐ -> ɐ
    (None, '\u{251}', '\u{251}'),              // ɑ -> ɑ
    (None, '\u{252}', '\u{252}'),              // ɒ -> ɒ
    (None, '\u{25C}', '\u{25C}'),              // ɜ -> ɜ
    (None, '\u{261}', '\u{261}'),              // ɡ -> ɡ
    (None, '\u{265}', '\u{265}'),              // ɥ -> ɥ
    (None, '\u{266}', '\u{266}'),              // ɦ -> ɦ
    (None, '\u{26A}', '\u{26A}'),              // ɪ -> ɪ
    (None, '\u{26C}', '\u{26C}'),              // ɬ -> ɬ
    (None, '\u{287}', '\u{287}'),              // ʇ -> ʇ
    (None, '\u{29D}', '\u{29D}'),              // ʝ -> ʝ
    (None, '\u{29E}', '\u{29E}'),              // ʞ -> ʞ
    (None, '\u{240}', '\u{240}'),              // ɀ -> ɀ
    (None, '\u{23F}', '\u{23F}'),              // ȿ -> ȿ
    (None, '\u{1D79}', '\u{1D79}'),            // ᵹ -> ᵹ
    (None, '\u{1D8E}', '\u{1D8E}'),            // ᶎ -> ᶎ
    (None, '\u{A794}', '\u{A794}'),            // ꞔ -> ꞔ
    (None, '\u{A7B9}', '\u{A7B9}'),            // ꞹ -> ꞹ
    (None, '\u{10E5}', '\u{10E5}'),            // ქ -> ქ
    (None, '\u{10D0}', '\u{10D0}'),            // ა -> ა
    (None, '\u{10E0}', '\u{10E0}'),            // რ -> რ
    (None, '\u{10D7}', '\u{10D7}'),            // თ -> თ
    (None, '\u{10E3}', '\u{10E3}'),            // უ -> უ
    (None, '\u{10DA}', '\u{10DA}'),            // ლ -> ლ
    (None, '\u{10D8}', '\u{10D8}'),            // ი -> ი
    (None, '\u{2C30}', '\u{2C30}'),            // ⰰ -> ⰰ
    (None, '\u{2C81}', '\u{2C81}'),            // ⲁ -> ⲁ
    (None, '\u{AB70}', '\u{AB70}'),            // ꭰ -> ꭰ
    (None, '\u{10428}', '\u{10428}'),          // 𐐨 -> 𐐨
    (None, '\u{104D8}', '\u{104D8}'),          // 𐓘 -> 𐓘
    (None, '\u{3D0}', '\u{392}'),              // ϐ -> Β
    (None, '\u{3D1}', '\u{398}'),              // ϑ -> Θ
    (None, '\u{3D5}', '\u{3A6}'),              // ϕ -> Φ
    (None, '\u{3D6}', '\u{3A0}'),              // ϖ -> Π
    (None, '\u{3F0}', '\u{39A}'),              // ϰ -> Κ
    (None, '\u{3F1}', '\u{3A1}'),              // ϱ -> Ρ
    (None, '\u{26B}', '\u{2C62}'),             // ɫ -> Ɫ
    (None, '\u{253}', '\u{181}'),              // ɓ -> Ɓ
    (None, '\u{254}', '\u{186}'),              // ɔ -> Ɔ
    (None, '\u{257}', '\u{18A}'),              // ɗ -> Ɗ
    (None, '\u{25B}', '\u{190}'),              // ɛ -> Ɛ
    (None, '\u{263}', '\u{194}'),              // ɣ -> Ɣ
    (None, '\u{268}', '\u{197}'),              // ɨ -> Ɨ
    (None, '\u{26F}', '\u{19C}'),              // ɯ -> Ɯ
    (None, '\u{272}', '\u{19D}'),              // ɲ -> Ɲ
    (None, '\u{275}', '\u{19F}'),              // ɵ -> Ɵ
    (None, '\u{280}', '\u{1A6}'),              // ʀ -> Ʀ
    (None, '\u{288}', '\u{1AE}'),              // ʈ -> Ʈ
    (None, '\u{28A}', '\u{1B1}'),              // ʊ -> Ʊ
    (None, '\u{28B}', '\u{1B2}'),              // ʋ -> Ʋ
    (None, '\u{180}', '\u{243}'),              // ƀ -> Ƀ
    (None, '\u{19A}', '\u{23D}'),              // ƚ -> Ƚ
    (None, '\u{1DD}', '\u{18E}'),              // ǝ -> Ǝ
    (None, '\u{283}', '\u{1A9}'),              // ʃ -> Ʃ
    (None, '\u{292}', '\u{1B7}'),              // ʒ -> Ʒ
    (None, '\u{1C5}', '\u{1C4}'),              // ǅ -> Ǆ
    (None, '\u{1C8}', '\u{1C7}'),              // ǈ -> Ǉ
    (None, '\u{1CB}', '\u{1CA}'),              // ǋ -> Ǌ
    (None, '\u{1F2}', '\u{1F1}'),              // ǲ -> Ǳ
    (None, '\u{451}', '\u{401}'),              // ё -> Ё
    (None, '\u{DF}', '\u{DF}'),                // ß -> ß
    (None, '\u{FB01}', '\u{FB01}'),            // ﬁ -> ﬁ
    (None, '\u{1D00}', '\u{1D00}'),            // ᴀ -> ᴀ
    (Some("tr"), '\u{69}', '\u{130}'),         // i -> İ
    (Some("tr"), '\u{131}', '\u{49}'),         // ı -> I
    (Some("tr"), '\u{73}', '\u{53}'),          // s -> S
    (Some("tr-TR"), '\u{69}', '\u{130}'),      // i -> İ
    (Some("tr-TR"), '\u{131}', '\u{49}'),      // ı -> I
    (Some("tr-TR"), '\u{73}', '\u{53}'),       // s -> S
    (Some("az-Latn-AZ"), '\u{69}', '\u{130}'), // i -> İ
    (Some("az-Latn-AZ"), '\u{131}', '\u{49}'), // ı -> I
    (Some("az-Latn-AZ"), '\u{73}', '\u{53}'),  // s -> S
    (None, '\u{69}', '\u{49}'),                // i -> I
    (None, '\u{131}', '\u{49}'),               // ı -> I
    (Some("kk-KZ"), '\u{69}', '\u{49}'),       // i -> I
    (Some("kk-KZ"), '\u{131}', '\u{49}'),      // ı -> I
    (Some("tt-RU"), '\u{69}', '\u{49}'),       // i -> I
    (Some("tt-RU"), '\u{131}', '\u{49}'),      // ı -> I
    (Some("el-GR"), '\u{69}', '\u{49}'),       // i -> I
    (Some("el-GR"), '\u{131}', '\u{49}'),      // ı -> I
    (Some("el-GR"), '\u{3AC}', '\u{391}'),     // ά -> Α
    (Some("el-GR"), '\u{3AD}', '\u{395}'),     // έ -> Ε
    (Some("el-GR"), '\u{3AE}', '\u{397}'),     // ή -> Η
    (Some("el-GR"), '\u{3AF}', '\u{399}'),     // ί -> Ι
    (Some("el-GR"), '\u{3CC}', '\u{39F}'),     // ό -> Ο
    (Some("el-GR"), '\u{3CD}', '\u{3A5}'),     // ύ -> Υ
    (Some("el-GR"), '\u{3CE}', '\u{3A9}'),     // ώ -> Ω
    (Some("el-GR"), '\u{390}', '\u{3AA}'),     // ΐ -> Ϊ
    (Some("el-GR"), '\u{3CA}', '\u{3AA}'),     // ϊ -> Ϊ
    (Some("el-GR"), '\u{3B0}', '\u{3AB}'),     // ΰ -> Ϋ
    (Some("el-GR"), '\u{3CB}', '\u{3AB}'),     // ϋ -> Ϋ
    (Some("el-GR"), '\u{3C2}', '\u{3A3}'),     // ς -> Σ
    (Some("el-GR"), '\u{3C3}', '\u{3A3}'),     // σ -> Σ
    (Some("el-GR"), '\u{3C6}', '\u{3A6}'),     // φ -> Φ
    (None, '\u{3AC}', '\u{386}'),              // ά -> Ά
    (None, '\u{3AD}', '\u{388}'),              // έ -> Έ
    (None, '\u{3AE}', '\u{389}'),              // ή -> Ή
    (None, '\u{3AF}', '\u{38A}'),              // ί -> Ί
    (None, '\u{3CC}', '\u{38C}'),              // ό -> Ό
    (None, '\u{3CD}', '\u{38E}'),              // ύ -> Ύ
    (None, '\u{3CE}', '\u{38F}'),              // ώ -> Ώ
    (None, '\u{390}', '\u{3AA}'),              // ΐ -> Ϊ
    (None, '\u{3B0}', '\u{3AB}'),              // ΰ -> Ϋ
    (None, '\u{3CA}', '\u{3AA}'),              // ϊ -> Ϊ
    (None, '\u{3CB}', '\u{3AB}'),              // ϋ -> Ϋ
    (Some("el"), '\u{3AC}', '\u{386}'),        // ά -> Ά
    (Some("el"), '\u{3AD}', '\u{388}'),        // έ -> Έ
    (Some("el"), '\u{3AE}', '\u{389}'),        // ή -> Ή
    (Some("el"), '\u{3AF}', '\u{38A}'),        // ί -> Ί
    (Some("el"), '\u{3CC}', '\u{38C}'),        // ό -> Ό
    (Some("el"), '\u{3CD}', '\u{38E}'),        // ύ -> Ύ
    (Some("el"), '\u{3CE}', '\u{38F}'),        // ώ -> Ώ
    (Some("el"), '\u{390}', '\u{3AA}'),        // ΐ -> Ϊ
    (Some("el"), '\u{3B0}', '\u{3AB}'),        // ΰ -> Ϋ
    (Some("el"), '\u{3CA}', '\u{3AA}'),        // ϊ -> Ϊ
    (Some("el"), '\u{3CB}', '\u{3AB}'),        // ϋ -> Ϋ
    (Some("el-CY"), '\u{3AC}', '\u{386}'),     // ά -> Ά
    (Some("el-CY"), '\u{3AD}', '\u{388}'),     // έ -> Έ
    (Some("el-CY"), '\u{3AE}', '\u{389}'),     // ή -> Ή
    (Some("el-CY"), '\u{3AF}', '\u{38A}'),     // ί -> Ί
    (Some("el-CY"), '\u{3CC}', '\u{38C}'),     // ό -> Ό
    (Some("el-CY"), '\u{3CD}', '\u{38E}'),     // ύ -> Ύ
    (Some("el-CY"), '\u{3CE}', '\u{38F}'),     // ώ -> Ώ
    (Some("el-CY"), '\u{390}', '\u{3AA}'),     // ΐ -> Ϊ
    (Some("el-CY"), '\u{3B0}', '\u{3AB}'),     // ΰ -> Ϋ
    (Some("el-CY"), '\u{3CA}', '\u{3AA}'),     // ϊ -> Ϊ
    (Some("el-CY"), '\u{3CB}', '\u{3AB}'),     // ϋ -> Ϋ
];

#[test]
fn caps_word_letters_match_words_capitals() {
    let wrong: Vec<String> = WORD
        .iter()
        .filter(|(lang, c, word)| upper_char_for(*c, *lang) != *word)
        .map(|(lang, c, word)| format!("{lang:?} {c} (U+{:04X}): Word {word}, ours {}", *c as u32, upper_char_for(*c, *lang)))
        .collect();
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), WORD.len(), wrong.join("\n"));
}

#[test]
fn caps_word_language_tags_ignore_case_and_underscores() {
    assert_eq!(upper_char_for('i', Some("TR-tr")), '\u{130}');
    assert_eq!(upper_char_for('i', Some("az_Latn_AZ")), '\u{130}');
    assert_eq!(upper_char_for('\u{3AC}', Some("el_GR")), '\u{391}');
}
