//! Date fields name months and weekdays in the field's language, as Word does (P1116). Every expected text
//! was measured in Microsoft 365 Word (16.0.20625) on 2026-11-25: `QUOTE "2026-MM-05" \@ "MMMM'|'MMM'|'d MMMM'|'dddd'|'ddd'|'d MMM"`
//! in runs of each language, and a `DATE` field with no picture on 2026-11-25. German and Italian are left to
//! upstream #7262 and #6806.

use crate::cmd::insert::{default_date_picture, format_date_parts_in};

/// Days since 1970-01-01 of a 2026 date (gives the weekday).
fn days_since(month: usize, day: u32) -> i64 {
    const START: [i64; 12] = [20454, 20485, 20513, 20544, 20574, 20605, 20635, 20666, 20697, 20727, 20758, 20788];
    START[month - 1] + i64::from(day) - 1
}

fn fmt(pic: &str, lang: Option<&str>, month: usize, day: u32) -> String {
    format_date_parts_in(pic, lang, 2026, month, day, (12, 0, 0), days_since(month, day))
}

/// `(language, [(MMMM, MMM, d MMMM, dddd, ddd, d MMM) for January..December on day 5], DATE default text on 2026-11-25)`.
#[allow(clippy::type_complexity)]
const WORD: &[(&str, [(&str, &str, &str, &str, &str, &str); 12], &str)] = &[
    ("fr-FR", [
        ("janvier", "janv.", "5 janvier", "lundi", "lun.", "5 janv."),
        ("février", "févr.", "5 février", "jeudi", "jeu.", "5 févr."),
        ("mars", "mars", "5 mars", "jeudi", "jeu.", "5 mars"),
        ("avril", "avr.", "5 avril", "dimanche", "dim.", "5 avr."),
        ("mai", "mai", "5 mai", "mardi", "mar.", "5 mai"),
        ("juin", "juin", "5 juin", "vendredi", "ven.", "5 juin"),
        ("juillet", "juil.", "5 juillet", "dimanche", "dim.", "5 juil."),
        ("août", "août", "5 août", "mercredi", "mer.", "5 août"),
        ("septembre", "sept.", "5 septembre", "samedi", "sam.", "5 sept."),
        ("octobre", "oct.", "5 octobre", "lundi", "lun.", "5 oct."),
        ("novembre", "nov.", "5 novembre", "jeudi", "jeu.", "5 nov."),
        ("décembre", "déc.", "5 décembre", "samedi", "sam.", "5 déc."),
    ], "25/11/2026"),
    ("es-ES", [
        ("enero", "ene.", "5 enero", "lunes", "lu.", "5 ene."),
        ("febrero", "feb.", "5 febrero", "jueves", "ju.", "5 feb."),
        ("marzo", "mar.", "5 marzo", "jueves", "ju.", "5 mar."),
        ("abril", "abr.", "5 abril", "domingo", "do.", "5 abr."),
        ("mayo", "may.", "5 mayo", "martes", "ma.", "5 may."),
        ("junio", "jun.", "5 junio", "viernes", "vi.", "5 jun."),
        ("julio", "jul.", "5 julio", "domingo", "do.", "5 jul."),
        ("agosto", "ago.", "5 agosto", "miércoles", "mi.", "5 ago."),
        ("septiembre", "sep.", "5 septiembre", "sábado", "sá.", "5 sep."),
        ("octubre", "oct.", "5 octubre", "lunes", "lu.", "5 oct."),
        ("noviembre", "nov.", "5 noviembre", "jueves", "ju.", "5 nov."),
        ("diciembre", "dic.", "5 diciembre", "sábado", "sá.", "5 dic."),
    ], "25/11/2026"),
    ("nl-NL", [
        ("januari", "jan", "5 januari", "maandag", "ma", "5 jan"),
        ("februari", "feb", "5 februari", "donderdag", "do", "5 feb"),
        ("maart", "mrt", "5 maart", "donderdag", "do", "5 mrt"),
        ("april", "apr", "5 april", "zondag", "zo", "5 apr"),
        ("mei", "mei", "5 mei", "dinsdag", "di", "5 mei"),
        ("juni", "jun", "5 juni", "vrijdag", "vr", "5 jun"),
        ("juli", "jul", "5 juli", "zondag", "zo", "5 jul"),
        ("augustus", "aug", "5 augustus", "woensdag", "wo", "5 aug"),
        ("september", "sep", "5 september", "zaterdag", "za", "5 sep"),
        ("oktober", "okt", "5 oktober", "maandag", "ma", "5 okt"),
        ("november", "nov", "5 november", "donderdag", "do", "5 nov"),
        ("december", "dec", "5 december", "zaterdag", "za", "5 dec"),
    ], "25-11-2026"),
    ("sv-SE", [
        ("januari", "jan", "5 januari", "måndag", "mån", "5 jan"),
        ("februari", "feb", "5 februari", "torsdag", "tor", "5 feb"),
        ("mars", "mar", "5 mars", "torsdag", "tor", "5 mar"),
        ("april", "apr", "5 april", "söndag", "sön", "5 apr"),
        ("maj", "maj", "5 maj", "tisdag", "tis", "5 maj"),
        ("juni", "jun", "5 juni", "fredag", "fre", "5 jun"),
        ("juli", "jul", "5 juli", "söndag", "sön", "5 jul"),
        ("augusti", "aug", "5 augusti", "onsdag", "ons", "5 aug"),
        ("september", "sep", "5 september", "lördag", "lör", "5 sep"),
        ("oktober", "okt", "5 oktober", "måndag", "mån", "5 okt"),
        ("november", "nov", "5 november", "torsdag", "tor", "5 nov"),
        ("december", "dec", "5 december", "lördag", "lör", "5 dec"),
    ], "2026-11-25"),
    ("pl-PL", [
        ("styczeń", "sty", "5 stycznia", "poniedziałek", "pon.", "5 sty"),
        ("luty", "lut", "5 lutego", "czwartek", "czw.", "5 lut"),
        ("marzec", "mar", "5 marca", "czwartek", "czw.", "5 mar"),
        ("kwiecień", "kwi", "5 kwietnia", "niedziela", "niedz.", "5 kwi"),
        ("maj", "maj", "5 maja", "wtorek", "wt.", "5 maj"),
        ("czerwiec", "cze", "5 czerwca", "piątek", "pt.", "5 cze"),
        ("lipiec", "lip", "5 lipca", "niedziela", "niedz.", "5 lip"),
        ("sierpień", "sie", "5 sierpnia", "środa", "śr.", "5 sie"),
        ("wrzesień", "wrz", "5 września", "sobota", "sob.", "5 wrz"),
        ("październik", "paź", "5 października", "poniedziałek", "pon.", "5 paź"),
        ("listopad", "lis", "5 listopada", "czwartek", "czw.", "5 lis"),
        ("grudzień", "gru", "5 grudnia", "sobota", "sob.", "5 gru"),
    ], "25.11.2026"),
    ("ru-RU", [
        ("январь", "янв", "5 января", "понедельник", "пн", "5 янв"),
        ("февраль", "фев", "5 февраля", "четверг", "чт", "5 фев"),
        ("март", "мар", "5 марта", "четверг", "чт", "5 мар"),
        ("апрель", "апр", "5 апреля", "воскресенье", "вс", "5 апр"),
        ("май", "май", "5 мая", "вторник", "вт", "5 май"),
        ("июнь", "июн", "5 июня", "пятница", "пт", "5 июн"),
        ("июль", "июл", "5 июля", "воскресенье", "вс", "5 июл"),
        ("август", "авг", "5 августа", "среда", "ср", "5 авг"),
        ("сентябрь", "сен", "5 сентября", "суббота", "сб", "5 сен"),
        ("октябрь", "окт", "5 октября", "понедельник", "пн", "5 окт"),
        ("ноябрь", "ноя", "5 ноября", "четверг", "чт", "5 ноя"),
        ("декабрь", "дек", "5 декабря", "суббота", "сб", "5 дек"),
    ], "25.11.2026"),
    ("tr-TR", [
        ("Ocak", "Oca", "5 Ocak", "Pazartesi", "Pzt", "5 Oca"),
        ("Şubat", "Şub", "5 Şubat", "Perşembe", "Per", "5 Şub"),
        ("Mart", "Mar", "5 Mart", "Perşembe", "Per", "5 Mar"),
        ("Nisan", "Nis", "5 Nisan", "Pazar", "Paz", "5 Nis"),
        ("Mayıs", "May", "5 Mayıs", "Salı", "Sal", "5 May"),
        ("Haziran", "Haz", "5 Haziran", "Cuma", "Cum", "5 Haz"),
        ("Temmuz", "Tem", "5 Temmuz", "Pazar", "Paz", "5 Tem"),
        ("Ağustos", "Ağu", "5 Ağustos", "Çarşamba", "Çar", "5 Ağu"),
        ("Eylül", "Eyl", "5 Eylül", "Cumartesi", "Cmt", "5 Eyl"),
        ("Ekim", "Eki", "5 Ekim", "Pazartesi", "Pzt", "5 Eki"),
        ("Kasım", "Kas", "5 Kasım", "Perşembe", "Per", "5 Kas"),
        ("Aralık", "Ara", "5 Aralık", "Cumartesi", "Cmt", "5 Ara"),
    ], "25.11.2026"),
    ("da-DK", [
        ("januar", "jan", "5 januar", "mandag", "ma", "5 jan"),
        ("februar", "feb", "5 februar", "torsdag", "to", "5 feb"),
        ("marts", "mar", "5 marts", "torsdag", "to", "5 mar"),
        ("april", "apr", "5 april", "søndag", "sø", "5 apr"),
        ("maj", "maj", "5 maj", "tirsdag", "ti", "5 maj"),
        ("juni", "jun", "5 juni", "fredag", "fr", "5 jun"),
        ("juli", "jul", "5 juli", "søndag", "sø", "5 jul"),
        ("august", "aug", "5 august", "onsdag", "on", "5 aug"),
        ("september", "sep", "5 september", "lørdag", "lø", "5 sep"),
        ("oktober", "okt", "5 oktober", "mandag", "ma", "5 okt"),
        ("november", "nov", "5 november", "torsdag", "to", "5 nov"),
        ("december", "dec", "5 december", "lørdag", "lø", "5 dec"),
    ], "25-11-2026"),
    ("nb-NO", [
        ("januar", "jan", "5 januar", "mandag", "man.", "5 jan"),
        ("februar", "feb", "5 februar", "torsdag", "tor.", "5 feb"),
        ("mars", "mar", "5 mars", "torsdag", "tor.", "5 mar"),
        ("april", "apr", "5 april", "søndag", "søn.", "5 apr"),
        ("mai", "mai", "5 mai", "tirsdag", "tir.", "5 mai"),
        ("juni", "jun", "5 juni", "fredag", "fre.", "5 jun"),
        ("juli", "jul", "5 juli", "søndag", "søn.", "5 jul"),
        ("august", "aug", "5 august", "onsdag", "ons.", "5 aug"),
        ("september", "sep", "5 september", "lørdag", "lør.", "5 sep"),
        ("oktober", "okt", "5 oktober", "mandag", "man.", "5 okt"),
        ("november", "nov", "5 november", "torsdag", "tor.", "5 nov"),
        ("desember", "des", "5 desember", "lørdag", "lør.", "5 des"),
    ], "25.11.2026"),
    ("fi-FI", [
        ("tammikuu", "tammi", "5 tammikuu", "maanantai", "ma", "5 tammi"),
        ("helmikuu", "helmi", "5 helmikuu", "torstai", "to", "5 helmi"),
        ("maaliskuu", "maalis", "5 maaliskuu", "torstai", "to", "5 maalis"),
        ("huhtikuu", "huhti", "5 huhtikuu", "sunnuntai", "su", "5 huhti"),
        ("toukokuu", "touko", "5 toukokuu", "tiistai", "ti", "5 touko"),
        ("kesäkuu", "kesä", "5 kesäkuu", "perjantai", "pe", "5 kesä"),
        ("heinäkuu", "heinä", "5 heinäkuu", "sunnuntai", "su", "5 heinä"),
        ("elokuu", "elo", "5 elokuu", "keskiviikko", "ke", "5 elo"),
        ("syyskuu", "syys", "5 syyskuu", "lauantai", "la", "5 syys"),
        ("lokakuu", "loka", "5 lokakuu", "maanantai", "ma", "5 loka"),
        ("marraskuu", "marras", "5 marraskuu", "torstai", "to", "5 marras"),
        ("joulukuu", "joulu", "5 joulukuu", "lauantai", "la", "5 joulu"),
    ], "25.11.2026"),
    ("hu-HU", [
        ("január", "jan.", "5 január", "hétfő", "H", "5 jan."),
        ("február", "febr.", "5 február", "csütörtök", "Cs", "5 febr."),
        ("március", "márc.", "5 március", "csütörtök", "Cs", "5 márc."),
        ("április", "ápr.", "5 április", "vasárnap", "V", "5 ápr."),
        ("május", "máj.", "5 május", "kedd", "K", "5 máj."),
        ("június", "jún.", "5 június", "péntek", "P", "5 jún."),
        ("július", "júl.", "5 július", "vasárnap", "V", "5 júl."),
        ("augusztus", "aug.", "5 augusztus", "szerda", "Sze", "5 aug."),
        ("szeptember", "szept.", "5 szeptember", "szombat", "Szo", "5 szept."),
        ("október", "okt.", "5 október", "hétfő", "H", "5 okt."),
        ("november", "nov.", "5 november", "csütörtök", "Cs", "5 nov."),
        ("december", "dec.", "5 december", "szombat", "Szo", "5 dec."),
    ], "2026. 11. 25."),
];

#[test]
fn month_and_weekday_names_follow_the_field_language_as_in_word() {
    let mut wrong = Vec::new();
    for (lang, months, _) in WORD {
        for (i, row) in months.iter().enumerate() {
            let month = i + 1;
            let want = [row.0, row.1, row.2, row.3, row.4, row.5];
            for (pic, want) in ["MMMM", "MMM", "d MMMM", "dddd", "ddd", "d MMM"].into_iter().zip(want) {
                let got = fmt(pic, Some(lang), month, 5);
                if got != want {
                    wrong.push(format!("{lang} 2026-{month:02}-05 {pic:?}: got {got:?}, Word {want:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ from Word:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_date_field_without_a_picture_uses_the_language_default_as_in_word() {
    let mut wrong = Vec::new();
    for (lang, _, want) in WORD {
        let got = fmt(default_date_picture(Some(lang)), Some(lang), 11, 25);
        if got != *want {
            wrong.push(format!("{lang}: got {got:?}, Word {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn english_and_portuguese_names_are_unchanged() {
    for lang in [None, Some("en-US")] {
        assert_eq!(fmt("dddd d MMMM yyyy", lang, 3, 5), "Thursday 5 March 2026");
        assert_eq!(fmt("ddd d MMM", lang, 9, 5), "Sat 5 Sep");
        assert_eq!(fmt(default_date_picture(lang), lang, 11, 25), "11/25/2026");
    }
    assert_eq!(fmt("dddd d MMMM", Some("pt-BR"), 10, 5), "segunda-feira 5 outubro");
    assert_eq!(fmt("ddd MMM", Some("pt-BR"), 10, 5), "seg out");
    assert_eq!(fmt(default_date_picture(Some("pt-BR")), Some("pt-BR"), 11, 25), "25/11/2026");
}
