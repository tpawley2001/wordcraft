//! Number words in languages other than English, as Word writes them for a field's `\* CardText`,
//! `\* OrdText`, `\* Ordinal` and `\* DollarText` switches in text of that language (ECMA-376 Part 1
//! §17.16.4.3; the language is the field result's `w:lang`, §17.3.2.20). Word's own spellings are
//! kept where they differ from the dictionary (Spanish 100 is "ciento", Dutch 100 "éénhonderd",
//! Spanish and Portuguese ordinal thousands), measured in Microsoft 365 Word.
//!
//! Every function takes a number from 0 to 999,999.

/// A language whose number words differ from English.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberLang {
    German,
    French,
    Spanish,
    Italian,
    Dutch,
    Portuguese,
    Swedish,
}

impl NumberLang {
    /// The language of a BCP-47 tag (`w:lang`, such as `de-DE`), by its primary subtag. `None` for
    /// English and every language without its own number words.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.trim().split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
        Some(match primary.as_str() {
            "de" => Self::German,
            "fr" => Self::French,
            "es" => Self::Spanish,
            "it" => Self::Italian,
            "nl" => Self::Dutch,
            "pt" => Self::Portuguese,
            "sv" => Self::Swedish,
            _ => return None,
        })
    }

    /// Whether Word writes the words with a capital first letter (German, Spanish, Portuguese).
    fn capitalized(self) -> bool {
        matches!(self, Self::German | Self::Spanish | Self::Portuguese)
    }
}

/// `n` in cardinal words (`\* CardText`): German 21 is "Einundzwanzig", French "vingt et un".
pub fn cardinal(lang: NumberLang, n: u32) -> String {
    let words = match lang {
        NumberLang::German => de::cardinal(n),
        NumberLang::French => fr::cardinal(n),
        NumberLang::Spanish => es::cardinal(n),
        NumberLang::Italian => it::cardinal(n),
        NumberLang::Dutch => nl::cardinal(n),
        NumberLang::Portuguese => pt::cardinal(n),
        NumberLang::Swedish => sv::cardinal(n),
    };
    cased(lang, words)
}

/// `n` in ordinal words (`\* OrdText`): German 21 is "Einundzwanzigste", French "vingt et unième".
pub fn ordinal(lang: NumberLang, n: u32) -> String {
    let words = match lang {
        NumberLang::German => de::ordinal(n),
        NumberLang::French => fr::ordinal(n),
        NumberLang::Spanish => es::ordinal(n),
        NumberLang::Italian => it::ordinal(n),
        NumberLang::Dutch => nl::ordinal(n),
        NumberLang::Portuguese => pt::ordinal(n),
        NumberLang::Swedish => sv::ordinal(n),
    };
    cased(lang, words)
}

/// `n` with the language's ordinal mark (`\* Ordinal`): German `21.`, French `1er` and `21e` (0
/// has none), Spanish and Portuguese `21º`, Italian `21°`, Dutch `21e`, Swedish `21:a` and `11:e`.
pub fn ordinal_number(lang: NumberLang, n: i64) -> String {
    let size = n.unsigned_abs();
    let mark = match lang {
        NumberLang::German => ".",
        NumberLang::French => match size {
            0 => "",
            1 => "er",
            _ => "e",
        },
        NumberLang::Spanish | NumberLang::Portuguese => "º",
        NumberLang::Italian => "°",
        NumberLang::Dutch => "e",
        NumberLang::Swedish => match (size % 100, size % 10) {
            (11 | 12, _) => ":e",
            (_, 1 | 2) => ":a",
            _ => ":e",
        },
    };
    format!("{n}{mark}")
}

/// `\* DollarText` for a whole part and cents: the cardinal words, the language's joining word and
/// the cents, with Word's fraction texts (French "00/" for no cents, Dutch "NO/100", Swedish no
/// joining word and "/00").
pub fn dollar(lang: NumberLang, whole: u32, cents: u32) -> String {
    let words = cardinal(lang, whole);
    match lang {
        NumberLang::German => format!("{words} und {cents:02}/100"),
        NumberLang::French if cents == 0 => format!("{words} et 00/"),
        NumberLang::French => format!("{words} et {cents:02}/100"),
        NumberLang::Spanish => format!("{words} con {cents:02}/100"),
        NumberLang::Italian | NumberLang::Portuguese => format!("{words} e {cents:02}/100"),
        NumberLang::Dutch if cents == 0 => format!("{words} en NO/100"),
        NumberLang::Dutch => format!("{words} en {cents:02}/100"),
        NumberLang::Swedish => format!("{words} {cents:02}/00"),
    }
}

fn cased(lang: NumberLang, words: String) -> String {
    if !lang.capitalized() {
        return words;
    }
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => words,
    }
}

/// The word for `i` in `table`, or nothing past its end.
fn pick(table: &[&'static str], i: u32) -> &'static str {
    usize::try_from(i).ok().and_then(|i| table.get(i)).copied().unwrap_or_default()
}

/// Words joined with spaces, skipping empty ones.
fn spaced<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

mod de {
    use super::pick;

    const UNITS: [&str; 20] = [
        "null",
        "eins",
        "zwei",
        "drei",
        "vier",
        "fünf",
        "sechs",
        "sieben",
        "acht",
        "neun",
        "zehn",
        "elf",
        "zwölf",
        "dreizehn",
        "vierzehn",
        "fünfzehn",
        "sechzehn",
        "siebzehn",
        "achtzehn",
        "neunzehn",
    ];
    const TENS: [&str; 10] = ["", "", "zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig"];
    const ORDINALS: [&str; 20] = [
        "nullte",
        "erste",
        "zweite",
        "dritte",
        "vierte",
        "fünfte",
        "sechste",
        "siebente",
        "achte",
        "neunte",
        "zehnte",
        "elfte",
        "zwölfte",
        "dreizehnte",
        "vierzehnte",
        "fünfzehnte",
        "sechzehnte",
        "siebzehnte",
        "achtzehnte",
        "neunzehnte",
    ];

    /// 1 to 99; one is "eins" at the end of a number and "ein" before another word.
    fn below_100(n: u32, last: bool) -> String {
        match (n, n / 10, n % 10) {
            (1, _, _) if !last => "ein".into(),
            (0..=19, _, _) => pick(&UNITS, n).into(),
            (_, t, 0) => pick(&TENS, t).into(),
            (_, t, 1) => format!("einund{}", pick(&TENS, t)),
            (_, t, u) => format!("{}und{}", pick(&UNITS, u), pick(&TENS, t)),
        }
    }

    /// 1 to 999, empty for 0: 100 is "hundert", 200 "zweihundert".
    fn group(n: u32, last: bool) -> String {
        let (h, r) = (n / 100, n % 100);
        let mut s = match h {
            0 => String::new(),
            1 => "hundert".into(),
            _ => format!("{}hundert", pick(&UNITS, h)),
        };
        if r > 0 {
            s.push_str(&below_100(r, last));
        }
        s
    }

    /// The words above the last two digits: 1000 is "eintausend".
    fn head(n: u32) -> String {
        let (t, rest) = (n / 1000, n % 1000);
        let mut s = if t > 0 { format!("{}tausend", group(t, false)) } else { String::new() };
        s.push_str(&group(rest - rest % 100, true));
        s
    }

    pub fn cardinal(n: u32) -> String {
        if n == 0 {
            return "null".into();
        }
        let r = n % 100;
        let mut s = head(n);
        if r > 0 {
            s.push_str(&below_100(r, true));
        }
        s
    }

    pub fn ordinal(n: u32) -> String {
        match n % 100 {
            _ if n == 0 => "nullte".into(),
            0 => format!("{}ste", cardinal(n)),
            r @ 1..=19 => format!("{}{}", head(n), pick(&ORDINALS, r)),
            r => format!("{}{}ste", head(n), below_100(r, true)),
        }
    }
}

mod fr {
    use super::{pick, spaced};

    const UNITS: [&str; 20] = [
        "zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze", "treize", "quatorze", "quinze",
        "seize", "dix-sept", "dix-huit", "dix-neuf",
    ];
    const TENS: [&str; 7] = ["", "", "vingt", "trente", "quarante", "cinquante", "soixante"];

    /// 1 to 99; 80 is "quatre-vingts" at the end of a number.
    fn below_100(n: u32, last: bool) -> String {
        match (n, n / 10, n % 10) {
            (0..=19, _, _) => pick(&UNITS, n).into(),
            (_, 7, 1) => "soixante et onze".into(),
            (_, 7, u) => format!("soixante-{}", pick(&UNITS, 10 + u)),
            (_, 8, 0) if last => "quatre-vingts".into(),
            (_, 8, 0) => "quatre-vingt".into(),
            (_, 8, u) => format!("quatre-vingt-{}", pick(&UNITS, u)),
            (_, 9, u) => format!("quatre-vingt-{}", pick(&UNITS, 10 + u)),
            (_, t, 0) => pick(&TENS, t).into(),
            (_, t, 1) => format!("{} et un", pick(&TENS, t)),
            (_, t, u) => format!("{}-{}", pick(&TENS, t), pick(&UNITS, u)),
        }
    }

    /// 1 to 999, empty for 0: 200 is "deux cents" at the end of a number.
    fn group(n: u32, last: bool) -> String {
        let (h, r) = (n / 100, n % 100);
        let hundreds = match h {
            0 => String::new(),
            1 => "cent".into(),
            _ if r == 0 && last => format!("{} cents", pick(&UNITS, h)),
            _ => format!("{} cent", pick(&UNITS, h)),
        };
        let rest = if r > 0 { below_100(r, last) } else { String::new() };
        spaced([hundreds.as_str(), rest.as_str()])
    }

    pub fn cardinal(n: u32) -> String {
        if n == 0 {
            return "zéro".into();
        }
        let thousands = match n / 1000 {
            0 => String::new(),
            1 => "mille".into(),
            t => format!("{} mille", group(t, false)),
        };
        spaced([thousands.as_str(), group(n % 1000, true).as_str()])
    }

    /// The cardinal with its last word made ordinal: "vingt et unième", "quatre-vingtième".
    pub fn ordinal(n: u32) -> String {
        match n {
            0 => return "zéro".into(),
            1 => return "premier".into(),
            _ => {}
        }
        let mut s = cardinal(n);
        if s.ends_with("cents") || s.ends_with("vingts") {
            s.pop();
        }
        if s.ends_with("cinq") {
            s.push('u');
        } else if s.ends_with("neuf") {
            s.pop();
            s.push('v');
        } else if s.ends_with('e') {
            s.pop();
        }
        s.push_str("ième");
        s
    }
}

mod es {
    use super::{pick, spaced};

    const UNITS: [&str; 30] = [
        "cero",
        "uno",
        "dos",
        "tres",
        "cuatro",
        "cinco",
        "seis",
        "siete",
        "ocho",
        "nueve",
        "diez",
        "once",
        "doce",
        "trece",
        "catorce",
        "quince",
        "dieciséis",
        "diecisiete",
        "dieciocho",
        "diecinueve",
        "veinte",
        "veintiuno",
        "veintidós",
        "veintitrés",
        "veinticuatro",
        "veinticinco",
        "veintiséis",
        "veintisiete",
        "veintiocho",
        "veintinueve",
    ];
    const TENS: [&str; 10] = ["", "", "", "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"];
    const HUNDREDS: [&str; 10] =
        ["", "ciento", "doscientos", "trescientos", "cuatrocientos", "quinientos", "seiscientos", "setecientos", "ochocientos", "novecientos"];
    const UNIT_ORDINALS: [&str; 10] = ["", "primero", "segundo", "tercero", "cuarto", "quinto", "sexto", "séptimo", "octavo", "noveno"];
    const TEEN_ORDINALS: [&str; 10] = [
        "décimo",
        "undécimo",
        "duodécimo",
        "decimotercero",
        "decimocuarto",
        "decimoquinto",
        "decimosexto",
        "decimoséptimo",
        "decimoctavo",
        "decimonoveno",
    ];
    const TEN_ORDINALS: [&str; 10] =
        ["", "décimo", "vigésimo", "trigésimo", "cuadragésimo", "quincuagésimo", "sexagésimo", "septuagésimo", "octogésimo", "nonagésimo"];
    const HUNDRED_ORDINALS: [&str; 10] = [
        "",
        "centésimo",
        "ducentésimo",
        "tricentésimo",
        "cuadringentésimo",
        "quingentésimo",
        "sexcentésimo",
        "septingentésimo",
        "octingentésimo",
        "noningentésimo",
    ];

    fn below_100(n: u32) -> String {
        match (n, n / 10, n % 10) {
            (0..=29, _, _) => pick(&UNITS, n).into(),
            (_, t, 0) => pick(&TENS, t).into(),
            (_, t, u) => format!("{} y {}", pick(&TENS, t), pick(&UNITS, u)),
        }
    }

    /// 1 to 999, empty for 0. Word writes 100 as "ciento".
    fn group(n: u32) -> String {
        let rest = if !n.is_multiple_of(100) { below_100(n % 100) } else { String::new() };
        spaced([pick(&HUNDREDS, n / 100), rest.as_str()])
    }

    pub fn cardinal(n: u32) -> String {
        if n == 0 {
            return "cero".into();
        }
        let thousands = match n / 1000 {
            0 => String::new(),
            1 => "mil".into(),
            t => {
                // "uno" shortens before "mil": veintiún mil.
                let mut g = group(t);
                if g.ends_with("veintiuno") {
                    g.truncate(g.len() - "uno".len());
                    g.push_str("ún");
                } else if g.ends_with("uno") {
                    g.pop();
                }
                format!("{g} mil")
            }
        };
        spaced([thousands.as_str(), group(n % 1000).as_str()])
    }

    /// Word's ordinal thousands: the count's hundreds as unit and "cientos", run together with its
    /// tens and with "milésimo" (2000 "dosmilésimo", 999,000 "nuevecientosnoventa y nuevemilésimo").
    fn ordinal_thousands(t: u32) -> String {
        let (h, r) = (t / 100, t % 100);
        let mut s = match h {
            0 => String::new(),
            1 => "ciento".into(),
            _ => format!("{}cientos", pick(&UNITS, h)),
        };
        if r > 0 {
            s.push_str(&below_100(r));
        }
        s.push_str("milésimo");
        s
    }

    pub fn ordinal(n: u32) -> String {
        if n == 0 {
            return "cero".into();
        }
        let thousands = match n / 1000 {
            0 => String::new(),
            1 => "milésimo".into(),
            t => ordinal_thousands(t),
        };
        let rest = n % 1000;
        let (h, r) = (rest / 100, rest % 100);
        let (tens, unit) = match r {
            10..=19 => (pick(&TEEN_ORDINALS, r - 10), ""),
            _ => (pick(&TEN_ORDINALS, r / 10), pick(&UNIT_ORDINALS, r % 10)),
        };
        spaced([thousands.as_str(), pick(&HUNDRED_ORDINALS, h), tens, unit])
    }
}

mod it {
    use super::pick;

    const UNITS: [&str; 20] = [
        "zero",
        "uno",
        "due",
        "tre",
        "quattro",
        "cinque",
        "sei",
        "sette",
        "otto",
        "nove",
        "dieci",
        "undici",
        "dodici",
        "tredici",
        "quattordici",
        "quindici",
        "sedici",
        "diciassette",
        "diciotto",
        "diciannove",
    ];
    const TENS: [&str; 10] = ["", "", "venti", "trenta", "quaranta", "cinquanta", "sessanta", "settanta", "ottanta", "novanta"];
    const ORDINALS: [&str; 11] = ["", "primo", "secondo", "terzo", "quarto", "quinto", "sesto", "settimo", "ottavo", "nono", "decimo"];

    /// 1 to 99: the tens lose their vowel before "uno" and "otto" (ventuno, ventotto).
    fn below_100(n: u32) -> String {
        match (n, n / 10, n % 10) {
            (0..=19, _, _) => pick(&UNITS, n).into(),
            (_, t, 0) => pick(&TENS, t).into(),
            (_, t, 3) => format!("{}tré", pick(&TENS, t)),
            (_, t, u @ (1 | 8)) => {
                let tens = pick(&TENS, t);
                format!("{}{}", tens.strip_suffix(['a', 'i']).unwrap_or(tens), pick(&UNITS, u))
            }
            (_, t, u) => format!("{}{}", pick(&TENS, t), pick(&UNITS, u)),
        }
    }

    /// 1 to 999, empty for 0, run together: "centoventuno", "centottanta".
    fn group(n: u32) -> String {
        let (h, r) = (n / 100, n % 100);
        let mut s = match h {
            0 => String::new(),
            1 => "cento".into(),
            _ => format!("{}cento", pick(&UNITS, h)),
        };
        if r > 0 {
            let rest = if h > 0 && r == 3 { "tré".to_string() } else { below_100(r) };
            if rest.starts_with("ott") {
                s.pop();
            }
            s.push_str(&rest);
        }
        s
    }

    pub fn cardinal(n: u32) -> String {
        if n == 0 {
            return "zero".into();
        }
        let mut s = match n / 1000 {
            0 => String::new(),
            1 => "mille".into(),
            t => format!("{}mila", group(t)),
        };
        s.push_str(&group(n % 1000));
        s
    }

    /// Up to ten from a table, then the cardinal without its last vowel and "esimo":
    /// "ventunesimo", "centunesimo", "duemillesimo".
    pub fn ordinal(n: u32) -> String {
        match n {
            0 => return "zero".into(),
            1..=10 => return pick(&ORDINALS, n).into(),
            _ => {}
        }
        let mut s = cardinal(n);
        if let Some(stem) = s.strip_suffix("centouno") {
            s = format!("{stem}centun");
        } else if let Some(stem) = s.strip_suffix("tré") {
            s = format!("{stem}tre");
        } else if let Some(stem) = s.strip_suffix("mila") {
            s = format!("{stem}mill");
        } else if !s.ends_with("sei") {
            s.pop();
        }
        s.push_str("esimo");
        s
    }
}

mod nl {
    use super::pick;

    const UNITS: [&str; 20] = [
        "nul",
        "één",
        "twee",
        "drie",
        "vier",
        "vijf",
        "zes",
        "zeven",
        "acht",
        "negen",
        "tien",
        "elf",
        "twaalf",
        "dertien",
        "veertien",
        "vijftien",
        "zestien",
        "zeventien",
        "achttien",
        "negentien",
    ];
    const TENS: [&str; 10] = ["", "", "twintig", "dertig", "veertig", "vijftig", "zestig", "zeventig", "tachtig", "negentig"];
    const ORDINALS: [&str; 20] = [
        "nulde",
        "eerste",
        "tweede",
        "derde",
        "vierde",
        "vijfde",
        "zesde",
        "zevende",
        "achtste",
        "negende",
        "tiende",
        "elfde",
        "twaalfde",
        "dertiende",
        "veertiende",
        "vijftiende",
        "zestiende",
        "zeventiende",
        "achttiende",
        "negentiende",
    ];

    /// 1 to 99: the unit, "en" ("ën" after an e) and the tens: "éénentwintig", "tweeëntwintig".
    fn below_100(n: u32) -> String {
        match (n, n / 10, n % 10) {
            (0..=19, _, _) => pick(&UNITS, n).into(),
            (_, t, 0) => pick(&TENS, t).into(),
            (_, t, u) => {
                let unit = pick(&UNITS, u);
                let and = if unit.ends_with('e') { "ën" } else { "en" };
                format!("{unit}{and}{}", pick(&TENS, t))
            }
        }
    }

    /// 1 to 999, empty for 0: Word writes 100 as "éénhonderd".
    fn group(n: u32) -> String {
        let (h, r) = (n / 100, n % 100);
        let mut s = if h > 0 { format!("{}honderd", pick(&UNITS, h)) } else { String::new() };
        if r > 0 {
            s.push_str(&below_100(r));
        }
        s
    }

    /// The words above the last two digits. Word writes 1000 alone as "duizend" but "éénduizend"
    /// before more words, and a count of hundreds of thousands with a space before "duizend".
    fn head(n: u32) -> String {
        let (t, rest) = (n / 1000, n % 1000);
        let mut s = match t {
            0 => String::new(),
            1 if rest == 0 => "duizend".into(),
            1 => "éénduizend".into(),
            100.. => format!("{} duizend", group(t)),
            _ => format!("{}duizend", group(t)),
        };
        s.push_str(&group(rest - rest % 100));
        s
    }

    pub fn cardinal(n: u32) -> String {
        if n == 0 {
            return "nul".into();
        }
        let mut s = head(n);
        if !n.is_multiple_of(100) {
            s.push_str(&below_100(n % 100));
        }
        s
    }

    pub fn ordinal(n: u32) -> String {
        match n % 100 {
            _ if n == 0 => "nulde".into(),
            0 => format!("{}ste", cardinal(n)),
            r @ 1..=19 => format!("{}{}", head(n), pick(&ORDINALS, r)),
            r => format!("{}{}ste", head(n), below_100(r)),
        }
    }
}

mod pt {
    use super::{pick, spaced};

    const UNITS: [&str; 20] = [
        "zero",
        "um",
        "dois",
        "três",
        "quatro",
        "cinco",
        "seis",
        "sete",
        "oito",
        "nove",
        "dez",
        "onze",
        "doze",
        "treze",
        "quatorze",
        "quinze",
        "dezesseis",
        "dezessete",
        "dezoito",
        "dezenove",
    ];
    const TENS: [&str; 10] = ["", "", "vinte", "trinta", "quarenta", "cinquenta", "sessenta", "setenta", "oitenta", "noventa"];
    const HUNDREDS: [&str; 10] =
        ["", "cento", "duzentos", "trezentos", "quatrocentos", "quinhentos", "seiscentos", "setecentos", "oitocentos", "novecentos"];
    const UNIT_ORDINALS: [&str; 10] = ["", "primeiro", "segundo", "terceiro", "quarto", "quinto", "sexto", "sétimo", "oitavo", "nono"];
    const TEN_ORDINALS: [&str; 10] =
        ["", "décimo", "vigésimo", "trigésimo", "quadragésimo", "quinquagésimo", "sexagésimo", "setuagésimo", "octogésimo", "nonagésimo"];
    const HUNDRED_ORDINALS: [&str; 10] = [
        "",
        "centésimo",
        "ducentésimo",
        "trecentésimo",
        "quadringentésimo",
        "quingentésimo",
        "sexcentésimo",
        "septingentésimo",
        "octingentésimo",
        "nongentésimo",
    ];

    fn below_100(n: u32) -> String {
        match (n, n / 10, n % 10) {
            (0..=19, _, _) => pick(&UNITS, n).into(),
            (_, t, 0) => pick(&TENS, t).into(),
            (_, t, u) => format!("{} e {}", pick(&TENS, t), pick(&UNITS, u)),
        }
    }

    /// 1 to 999, empty for 0: 100 is "cem". Word joins the hundreds and the tens with "e" only in
    /// the last group ("novecentos noventa e nove mil novecentos e noventa e nove").
    fn group(n: u32, last: bool) -> String {
        let (h, r) = (n / 100, n % 100);
        let hundreds = if n == 100 { "cem" } else { pick(&HUNDREDS, h) };
        match (h, r) {
            (_, 0) => hundreds.into(),
            (0, _) => below_100(r),
            _ if last => format!("{hundreds} e {}", below_100(r)),
            _ => format!("{hundreds} {}", below_100(r)),
        }
    }

    /// The count of thousands as Word writes it before "mil" or "milésimos".
    fn thousands(t: u32) -> String {
        group(t, false)
    }

    pub fn cardinal(n: u32) -> String {
        if n == 0 {
            return "zero".into();
        }
        let (t, rest) = (n / 1000, n % 1000);
        let head = match t {
            0 => String::new(),
            1 => "mil".into(),
            _ => format!("{} mil", thousands(t)),
        };
        match rest {
            0 => head,
            _ if t == 0 => group(rest, true),
            // "e" after "mil" before a number below a hundred or whole hundreds.
            _ if rest < 100 || rest % 100 == 0 => format!("{head} e {}", group(rest, true)),
            _ => format!("{head} {}", group(rest, true)),
        }
    }

    pub fn ordinal(n: u32) -> String {
        if n == 0 {
            return "zero".into();
        }
        let head = match n / 1000 {
            0 => String::new(),
            1 => "milésimo".into(),
            t => format!("{} milésimos", thousands(t)),
        };
        let rest = n % 1000;
        let r = rest % 100;
        spaced([head.as_str(), pick(&HUNDRED_ORDINALS, rest / 100), pick(&TEN_ORDINALS, r / 10), pick(&UNIT_ORDINALS, r % 10)])
    }
}

mod sv {
    use super::pick;

    const UNITS: [&str; 20] = [
        "noll", "ett", "två", "tre", "fyra", "fem", "sex", "sju", "åtta", "nio", "tio", "elva", "tolv", "tretton", "fjorton", "femton", "sexton",
        "sjutton", "arton", "nitton",
    ];
    const TENS: [&str; 10] = ["", "", "tjugo", "trettio", "fyrtio", "femtio", "sextio", "sjuttio", "åttio", "nittio"];
    const ORDINALS: [&str; 20] = [
        "nollte",
        "första",
        "andra",
        "tredje",
        "fjärde",
        "femte",
        "sjätte",
        "sjunde",
        "åttonde",
        "nionde",
        "tionde",
        "elfte",
        "tolfte",
        "trettonde",
        "fjortonde",
        "femtonde",
        "sextonde",
        "sjuttonde",
        "artonde",
        "nittonde",
    ];

    fn below_100(n: u32) -> String {
        match (n, n / 10, n % 10) {
            (0..=19, _, _) => pick(&UNITS, n).into(),
            (_, t, u) => format!("{}{}", pick(&TENS, t), if u > 0 { pick(&UNITS, u) } else { "" }),
        }
    }

    /// 1 to 999, empty for 0: "etthundra", "tvåhundra".
    fn group(n: u32) -> String {
        let (h, r) = (n / 100, n % 100);
        let mut s = if h > 0 { format!("{}hundra", pick(&UNITS, h)) } else { String::new() };
        if r > 0 {
            s.push_str(&below_100(r));
        }
        s
    }

    /// The words above the last two digits: "ett" and "tusen" share their t (1000 is "ettusen").
    fn head(n: u32) -> String {
        let (t, rest) = (n / 1000, n % 1000);
        let mut s = String::new();
        if t > 0 {
            let count = group(t);
            s.push_str(count.strip_suffix("ett").map_or(count.as_str(), |stem| stem));
            s.push_str(if count.ends_with("ett") { "ettusen" } else { "tusen" });
        }
        s.push_str(&group(rest - rest % 100));
        s
    }

    pub fn cardinal(n: u32) -> String {
        if n == 0 {
            return "noll".into();
        }
        let mut s = head(n);
        if !n.is_multiple_of(100) {
            s.push_str(&below_100(n % 100));
        }
        s
    }

    pub fn ordinal(n: u32) -> String {
        match (n % 100, n % 10) {
            _ if n == 0 => "nollte".into(),
            (0, _) => format!("{}de", cardinal(n)),
            (r @ 1..=19, _) => format!("{}{}", head(n), pick(&ORDINALS, r)),
            (r, 0) => format!("{}{}nde", head(n), pick(&TENS, r / 10)),
            (r, u) => format!("{}{}{}", head(n), pick(&TENS, r / 10), pick(&ORDINALS, u)),
        }
    }
}
