//! Hebrew, Devanagari, Thai and Vietnamese list numbers (ECMA-376 §17.18.59), as Word draws them.
//!
//! Word wraps large values: each letter format counts modulo a fixed number of labels (Hebrew and
//! Arabic 392, Devanagari 304, Thai 1230), Hindi counting modulo 9999 and Vietnamese counting
//! modulo 1000 (a multiple of 1000 is "mô\u{323}t nga\u{300}n"). The limits were measured in Word's own labels.

/// The value Word shows for `n` in a sequence of `wrap` labels: 1..=wrap, then again from 1.
fn wrapped(n: u32, wrap: u32) -> u32 {
    if wrap == 0 { n } else { (n - 1) % wrap + 1 }
}

/// One letter of `alphabet`, repeated once per pass through it (a..z, aa..zz), counting modulo `wrap`.
pub(super) fn repeated_letter(alphabet: &[&str], n: u32, wrap: u32) -> String {
    let len = alphabet.len() as u32;
    if n == 0 {
        return String::new();
    }
    if len == 0 {
        return n.to_string();
    }
    let n = wrapped(n, wrap);
    let k = (n - 1) / len + 1;
    alphabet.get(((n - 1) % len) as usize).copied().unwrap_or("").repeat(k as usize)
}

/// The 22 Hebrew letters (final forms are not counted).
const HEBREW: [&str; 22] = ["א", "ב", "ג", "ד", "ה", "ו", "ז", "ח", "ט", "י", "כ", "ל", "מ", "נ", "ס", "ע", "פ", "צ", "ק", "ר", "ש", "ת"];

/// `hebrew2`: the letters in order, then ת (the last letter) once per pass before the letter:
/// 22 ת, 23 תא, 30 תח, 45 תתא.
pub(super) fn hebrew2(n: u32) -> String {
    if n == 0 {
        return String::new();
    }
    let n = wrapped(n, 392) - 1;
    let len = HEBREW.len() as u32;
    let mut s = "ת".repeat((n / len) as usize);
    s.push_str(HEBREW.get((n % len) as usize).copied().unwrap_or("א"));
    s
}

/// Word's `hindiVowels`: the Devanagari consonants क (U+0915) to ह (U+0939).
pub(super) fn hindi_consonant_letters(n: u32) -> String {
    const LETTERS: [&str; 37] = [
        "क", "ख", "ग", "घ", "ङ", "च", "छ", "ज", "झ", "ञ", "ट", "ठ", "ड", "ढ", "ण", "त", "थ", "द", "ध", "न", "ऩ", "प", "फ", "ब", "भ", "म", "य", "र",
        "ऱ", "ल", "ळ", "ऴ", "व", "श", "ष", "स", "ह",
    ];
    repeated_letter(&LETTERS, n, 304)
}

/// Word's `hindiConsonants`: the Devanagari vowels अ (U+0905) to औ (U+0914), then अं and अः.
pub(super) fn hindi_vowel_letters(n: u32) -> String {
    const LETTERS: [&str; 18] = ["अ", "आ", "इ", "ई", "उ", "ऊ", "ऋ", "ऌ", "ऍ", "ऎ", "ए", "ऐ", "ऑ", "ऒ", "ओ", "औ", "अं", "अः"];
    repeated_letter(&LETTERS, n, 304)
}

/// `thaiLetters`: the 41 Thai consonants Word counts with (ก to ฮ without ฃ, ฅ, ฆ, ฤ and ฦ).
pub(super) fn thai_letters(n: u32) -> String {
    const LETTERS: [&str; 41] = [
        "ก", "ข", "ค", "ง", "จ", "ฉ", "ช", "ซ", "ฌ", "ญ", "ฎ", "ฏ", "ฐ", "ฑ", "ฒ", "ณ", "ด", "ต", "ถ", "ท", "ธ", "น", "บ", "ป", "ผ", "ฝ", "พ", "ฟ",
        "ภ", "ม", "ย", "ร", "ล", "ว", "ศ", "ษ", "ส", "ห", "ฬ", "อ", "ฮ",
    ];
    repeated_letter(&LETTERS, n, 1230)
}

/// Hindi number words 0 to 99 (each is its own word).
const HINDI_WORDS: [&str; 100] = [
    "शून्य",
    "एक",
    "दो",
    "तीन",
    "चार",
    "पाँच",
    "छह",
    "सात",
    "आठ",
    "नौ",
    "दस",
    "ग्यारह",
    "बारह",
    "तेरह",
    "चौदह",
    "पंद्रह",
    "सोलह",
    "सत्रह",
    "अठारह",
    "उन्नीस",
    "बीस",
    "इक्कीस",
    "बाईस",
    "तेईस",
    "चौबीस",
    "पच्चीस",
    "छब्बीस",
    "सत्ताईस",
    "अट्ठाईस",
    "उनतीस",
    "तीस",
    "इकतीस",
    "बत्तीस",
    "तैंतीस",
    "चौंतीस",
    "पैंतीस",
    "छत्तीस",
    "सैंतीस",
    "अड़तीस",
    "उनतालीस",
    "चालीस",
    "इकतालीस",
    "बयालीस",
    "तैंतालीस",
    "चवालीस",
    "पैंतालीस",
    "छियालीस",
    "सैंतालीस",
    "अड़तालीस",
    "उनचास",
    "पचास",
    "इक्यावन",
    "बावन",
    "तिरपन",
    "चौवन",
    "पचपन",
    "छप्पन",
    "सत्तावन",
    "अट्ठावन",
    "उनसठ",
    "साठ",
    "इकसठ",
    "बासठ",
    "तिरसठ",
    "चौंसठ",
    "पैंसठ",
    "छियासठ",
    "सड़सठ",
    "अड़सठ",
    "उनहत्तर",
    "सत्तर",
    "इकहत्तर",
    "बहत्तर",
    "तिहत्तर",
    "चौहत्तर",
    "पचहत्तर",
    "छिहत्तर",
    "सतहत्तर",
    "अठहत्तर",
    "उन्यासी",
    "अस्सी",
    "इक्यासी",
    "बयासी",
    "तिरासी",
    "चौरासी",
    "पचासी",
    "छियासी",
    "सत्तासी",
    "अट्ठासी",
    "नवासी",
    "नब्बे",
    "इक्यानवे",
    "बानवे",
    "तिरानवे",
    "चौरानवे",
    "पचानवे",
    "छियानवे",
    "सत्तानवे",
    "अट्ठानवे",
    "निन्यानवे",
];

/// `hindiCounting`: Hindi words, "एक हजार दो सौ चौंतीस", counting modulo 9999.
pub(super) fn hindi_counting(n: u32) -> String {
    let word = |i: u32| HINDI_WORDS.get(i as usize).copied().unwrap_or("");
    if n == 0 {
        return word(0).to_string();
    }
    let n = wrapped(n, 9999);
    let mut parts: Vec<String> = Vec::new();
    if n >= 1000 {
        parts.push(format!("{} हजार", word(n / 1000)));
    }
    if n % 1000 >= 100 {
        parts.push(format!("{} सौ", word(n % 1000 / 100)));
    }
    if !n.is_multiple_of(100) {
        parts.push(word(n % 100).to_string());
    }
    parts.join(" ")
}

/// `thaiCounting`: Thai words, "หนึ่งพันสองร้อยสามสิบสี่" (ยี่สิบ for 20, เอ็ด for a final 1 after tens or more).
pub(super) fn thai_counting(n: u32) -> String {
    const DIGITS: [&str; 10] = ["ศูนย์", "หนึ่ง", "สอง", "สาม", "สี่", "ห้า", "หก", "เจ็ด", "แปด", "เก้า"];
    const UNITS: [&str; 6] = ["", "สิบ", "ร้อย", "พัน", "หมื่น", "แสน"];
    fn below_million(n: u32, follows: bool) -> String {
        let mut s = String::new();
        let mut rest = n;
        for place in (0..UNITS.len()).rev() {
            let p = 10u32.pow(place as u32);
            let d = rest / p;
            rest %= p;
            if d == 0 {
                continue;
            }
            let digit = DIGITS.get(d as usize).copied().unwrap_or("");
            match (place, d) {
                (1, 1) => {}
                (1, 2) => s.push_str("ยี่"),
                (0, 1) if follows || n > 1 => s.push_str("เอ็ด"),
                _ => s.push_str(digit),
            }
            s.push_str(UNITS.get(place).copied().unwrap_or(""));
        }
        s
    }
    if n == 0 {
        return DIGITS[0].to_string();
    }
    let (millions, rest) = (n / 1_000_000, n % 1_000_000);
    let mut s = String::new();
    if millions > 0 {
        s.push_str(&thai_counting(millions));
        s.push_str("ล้าน");
    }
    if rest > 0 {
        s.push_str(&below_million(rest, millions > 0));
    }
    s
}

/// `vietnameseCounting`: Vietnamese words, "một trăm lẻ một", counting modulo 1000. Word spells
/// the tones as combining marks after the letter (mô\u{323}t, not một), and so does this.
pub(super) fn vietnamese_counting(n: u32) -> String {
    const DIGITS: [&str; 10] = ["không", "mô\u{323}t", "hai", "ba", "bô\u{301}n", "năm", "sa\u{301}u", "ba\u{309}y", "ta\u{301}m", "chi\u{301}n"];
    let digit = |d: u32| DIGITS.get(d as usize).copied().unwrap_or("");
    if n == 0 {
        return digit(0).to_string();
    }
    let n = n % 1000;
    if n == 0 {
        return "mô\u{323}t nga\u{300}n".to_string();
    }
    let (h, t, u) = (n / 100, n / 10 % 10, n % 10);
    let mut parts: Vec<&str> = Vec::new();
    if h > 0 {
        parts.push(digit(h));
        parts.push("trăm");
    }
    match t {
        0 if h > 0 && u > 0 => parts.push("le\u{309}"),
        0 => {}
        1 => parts.push("mươ\u{300}i"),
        _ => {
            parts.push(digit(t));
            parts.push("mươi");
        }
    }
    match u {
        0 => {}
        1 if t >= 2 => parts.push("mô\u{301}t"),
        5 if t >= 1 => parts.push("lăm"),
        _ => parts.push(digit(u)),
    }
    parts.join(" ")
}
