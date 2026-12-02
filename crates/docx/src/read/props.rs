//! `w:rPr`, `w:pPr`, table/row/cell and section property readers.

use std::collections::HashMap;

use wordcraft_doc::para::cap_alt;
use wordcraft_doc::props::{
    Align, Border, BorderStyle, Borders, CellDiagonals, CellProps, CharProps, CombineBrackets, EastAsianLayout, HeightRule, Highlight, LineSpacing,
    NumRef, ParaProps, ParagraphTextDirection, Rgb, RowProps, Shade, TabAlign, TabLeader, TabStop, TableFloat, TableLook, TableProps, TextAlignment,
    TextColor, TextDirection, ThemeFont, Underline, VAlign, VMerge, VertAlign,
};
use wordcraft_doc::section::{
    Columns, DocGrid, DocGridType, LineNumberRestart, LineNumbering, MAX_CHAR_SPACE, MAX_GRID_PITCH, NotePos, NoteProps, NoteRestart, NumFormat,
    PageVAlign, SectionProps, SectionStart,
};
use wordcraft_doc::styles::FillOff;

use super::MAX_FONT_NAME;
use super::drawing_color::adjust_lum;
use super::hex_color::st_hex_color;
use crate::units::{int, line_multiple, measure, on_off, tw, tw_i16, tw_u16, u32_of, wrap_line_height};

/// A `w14:` on/off property ([MS-DOCX] `CT_OnOff`): no `w14:val` is on.
fn w14_on_off(k: &El) -> bool {
    k.attr("w14:val").is_none_or(|v| !matches!(v.trim(), "0" | "false" | "off" | "False" | "FALSE"))
}

/// The stylistic sets of `w14:stylisticSets`: sorted by id, ids outside 1..=20 dropped, the
/// last entry for an id kept. A set without `w14:val` is on.
fn stylistic_sets(k: &El) -> Vec<wordcraft_doc::props::StyleSet> {
    use wordcraft_doc::props::StyleSet;
    let mut sets: Vec<StyleSet> = Vec::new();
    for e in k.children("w14:styleSet") {
        let Some(id) = e.attr("w14:id").and_then(|v| v.trim().parse::<u8>().ok()).filter(|id| (1..=StyleSet::MAX_ID).contains(id)) else {
            continue;
        };
        let set = StyleSet { id, on: w14_on_off(e) };
        match sets.binary_search_by_key(&id, |s| s.id) {
            Ok(i) => {
                if let Some(s) = sets.get_mut(i) {
                    *s = set;
                }
            }
            Err(i) => sets.insert(i, set),
        }
    }
    sets
}

/// A text frame (`w:framePr` without a drop cap, ECMA-376 §17.3.1.11), sizes and offsets in
/// points (clamped), names kept as OOXML writes them.
fn text_frame(k: &El) -> wordcraft_doc::props::TextFrame {
    let len = |name: &str| tw(k, name).filter(|v| v.is_finite()).map(|v| v.clamp(-1584.0, 1584.0));
    let word = |name: &str, allowed: &[&str], default: &str| k.attr(name).filter(|v| allowed.contains(v)).unwrap_or(default).to_string();
    let align = |name: &str, allowed: &[&str]| k.attr(name).filter(|v| allowed.contains(v)).map(Box::from);
    wordcraft_doc::props::TextFrame {
        w: len("w:w").filter(|v| *v >= 0.0),
        h: len("w:h").map(f32::abs),
        h_exact: k.attr("w:hRule") == Some("exact"),
        x: len("w:x").unwrap_or(0.0),
        y: len("w:y").unwrap_or(0.0),
        x_align: align("w:xAlign", &["left", "center", "right", "inside", "outside"]),
        y_align: align("w:yAlign", &["top", "center", "bottom", "inside", "outside", "inline"]),
        h_anchor: word("w:hAnchor", &["text", "margin", "page"], "page"),
        v_anchor: word("w:vAnchor", &["text", "margin", "page"], "page"),
        wrap: word("w:wrap", &["around", "auto", "notBeside", "none", "tight", "through"], "auto"),
        anchor_lock: k.attr("w:anchorLock").map(|v| !matches!(v.trim(), "0" | "false" | "off" | "False" | "FALSE")),
        h_space: len("w:hSpace").unwrap_or(0.0).max(0.0),
        v_space: len("w:vSpace").unwrap_or(0.0).max(0.0),
    }
}
use crate::xml::El;

/// Context for property reading: theme fonts and colours, and style id aliases.
#[derive(Default)]
pub struct PropCtx {
    pub major_font: String,
    pub minor_font: String,
    /// The theme's complex-script fonts (`a:cs`), which the `…Bidi` theme slots fall back on.
    pub major_cs: String,
    pub minor_cs: String,
    /// The theme's East Asian fonts (`a:ea`), which the `…EastAsia` theme slots fall back on.
    pub major_ea: String,
    pub minor_ea: String,
    /// The theme's per-script fonts (`a:font script="Arab" typeface="…"`).
    pub major_scripts: Vec<(String, String)>,
    pub minor_scripts: Vec<(String, String)>,
    /// The script (ISO 15924) of `w:themeFontLang/@w:bidi`, which picks the font a `…Bidi` theme
    /// slot names. `None` = the settings name no bidi language.
    pub bidi_script: Option<&'static str>,
    /// The script of `w:themeFontLang/@w:eastAsia`, which picks the font a `…EastAsia` theme slot
    /// names. `None` = the settings name no East Asian language (Word then takes Japanese).
    pub ea_script: Option<&'static str>,
    /// The theme's colour scheme (dk1, lt1, dk2, lt2, accent1..6, hlink, folHlink); empty when the
    /// package has none, and then `w:themeColor` falls back to the fixed colour.
    pub theme_colors: Vec<Rgb>,
    /// `w:clrSchemeMapping`: the scheme slot each of text1, background1, text2, background2,
    /// accent1..6, hyperlink and followedHyperlink uses. `None` = the default (same order).
    pub color_map: Option<[usize; 12]>,
    /// Style id renames (e.g. a localized default paragraph style id → `Normal`).
    pub alias: HashMap<String, String>,
    /// The ids of the built-in styles the reader gives the document that the file itself doesn't
    /// define (the gallery added for a file that marks no quick style, or every built-in style
    /// when there is no styles part). A `w:pStyle`/`w:rStyle` naming one is ignored, as Word
    /// ignores a reference to a style the file doesn't define (ECMA-376 §17.7.4.17), instead of
    /// taking the built-in look. Other undefined ids are kept for the round trip; they resolve as
    /// the default paragraph style and no character style already.
    pub unreferenced_styles: std::collections::HashSet<String>,
    /// The theme's colours (for WordArt effects in theme colours).
    pub theme: Vec<Rgb>,
    /// The file's styles were read: without them its table styles are the built-in ones, which
    /// are ours and not the file's.
    pub styles_read: bool,
    /// The file flags a Normal Table style as the default table style.
    pub default_normal_table: bool,
    /// The table styles the file flags as default.
    pub default_table_styles: Vec<String>,
    /// The table styles that set a `w:tblInd` of their own.
    pub table_styles_with_indent: Vec<String>,
}

/// A `w:numPr` that gives a level (`w:ilvl`) and no list (`w:numId`): the list is the one the
/// paragraph's style chain uses (ECMA-376 §17.3.1.19). A placeholder while reading, never left in
/// a document (`resolve_list_levels`).
pub(crate) const LEVEL_ONLY: u32 = u32::MAX;

/// Word interprets a paragraph's list level through its low byte, including negative values.
/// Bytes 9–12 leave direct numbering unset; higher bytes select the ninth level.
fn word_list_level(v: i64) -> Option<u8> {
    match v as u8 {
        level @ 0..=8 => Some(level),
        9..=12 => None,
        _ => Some(8),
    }
}

/// The font Word draws a `minorBidi`/`majorBidi` theme slot in when the settings name no bidi
/// language, or the theme has no font for it.
const BIDI_THEME_FALLBACK_FONT: &str = "Times New Roman";

/// The font Word draws Latin text in when `w:asciiTheme`/`w:hAnsiTheme` names an East Asian
/// theme slot and neither the settings nor the theme give one (measured with no
/// `w:themeFontLang/@w:eastAsia`; assumed for the unmeasured other cases).
const EA_THEME_LATIN_FALLBACK_FONT: &str = "Times New Roman";

/// The font Word draws Latin text in for `majorEastAsia` in `w:asciiTheme`/`w:hAnsiTheme` with a
/// Simplified Chinese East Asian language and no font for it in the theme (measured).
const EA_THEME_HANS_MAJOR_FALLBACK_FONT: &str = "SimHei";

/// The script a language tag is written in, as a theme's `a:font script` names it (ISO 15924, and
/// Office's own `Uigh` for Uyghur and `Viet` for Vietnamese): an explicit script subtag
/// (`ku-Arab`), else the language's usual script. Languages not listed are taken as Latin.
pub(crate) fn lang_script(tag: &str) -> &'static str {
    const SCRIPTS: &[&str] = &[
        "Arab", "Armn", "Beng", "Cans", "Cher", "Cyrl", "Deva", "Ethi", "Geor", "Grek", "Gujr", "Guru", "Hang", "Hans", "Hant", "Hebr", "Jpan",
        "Khmr", "Knda", "Laoo", "Latn", "Mlym", "Mong", "Mymr", "Orya", "Sinh", "Syrc", "Taml", "Telu", "Tfng", "Thaa", "Thai", "Tibt", "Uigh",
        "Viet", "Yiii",
    ];
    let mut parts = tag.split(['-', '_']).filter(|p| !p.is_empty());
    let lang = parts.next().unwrap_or_default().to_ascii_lowercase();
    let rest: Vec<&str> = parts.take(8).collect();
    if let Some(s) = rest.iter().find_map(|p| SCRIPTS.iter().find(|s| s.eq_ignore_ascii_case(p))) {
        return s;
    }
    match lang.as_str() {
        "ar" | "fa" | "ur" | "ps" | "sd" | "ckb" | "prs" => "Arab",
        "ug" => "Uigh",
        "vi" => "Viet",
        "he" | "yi" => "Hebr",
        "syr" => "Syrc",
        "dv" => "Thaa",
        "th" => "Thai",
        "hi" | "mr" | "ne" | "sa" | "kok" => "Deva",
        "bn" | "as" => "Beng",
        // Measured in Word: Punjabi takes the Arabic-script font in Pakistan, Gurmukhi elsewhere.
        "pa" if rest.iter().any(|p| p.eq_ignore_ascii_case("pk")) => "Arab",
        "pa" => "Guru",
        "gu" => "Gujr",
        "or" => "Orya",
        "ta" => "Taml",
        "te" => "Telu",
        "kn" => "Knda",
        "ml" => "Mlym",
        "si" => "Sinh",
        "lo" => "Laoo",
        "km" => "Khmr",
        "bo" => "Tibt",
        "my" => "Mymr",
        "am" | "ti" => "Ethi",
        "chr" => "Cher",
        "iu" => "Cans",
        "ii" => "Yiii",
        "ka" => "Geor",
        "hy" => "Armn",
        "el" => "Grek",
        "ja" => "Jpan",
        "ko" => "Hang",
        "zh" if rest.iter().any(|p| ["tw", "hk", "mo"].iter().any(|r| r.eq_ignore_ascii_case(p))) => "Hant",
        "zh" => "Hans",
        _ => "Latn",
    }
}

/// The list a level-only `numPr` refers to: the nearest numbering in style `style`'s based-on chain
/// (its own included) that names a list. `None` when no style in the chain has one.
pub(crate) fn chain_list(sheet: &wordcraft_doc::styles::StyleSheet, style: &str) -> Option<u32> {
    sheet.chain(style).iter().rev().filter_map(|s| s.para.numbering).map(|n| n.num).find(|n| *n != LEVEL_ONLY)
}

/// Resolve level-only numbering in `p` against its style chain (`style` when it has none).
pub(crate) fn resolve_level_only(sheet: &wordcraft_doc::styles::StyleSheet, p: &mut ParaProps, style: &str) {
    if let Some(n) = p.numbering.as_mut().filter(|n| n.num == LEVEL_ONLY) {
        match chain_list(sheet, p.style.as_deref().unwrap_or(style)) {
            Some(num) => n.num = num,
            None => p.numbering = None,
        }
    }
}

/// A `w:rFonts` value as the document keeps it: `None` when it names no family, else its leading
/// families up to [`MAX_FONT_NAME`] bytes, cut at a `;` so no name is split. A LibreOffice file
/// names its Latin font as a semicolon-separated fallback list, and a real list names a few
/// families; a longer value is corrupt or hostile, and every piece of text drawn in it would pay
/// for its whole length as the list is classified and resolved. Keeping the leading families keeps
/// the family such a list picks, and the rest of the value is dropped like `w:cs`/`w:eastAsia`
/// drop an over-long name.
fn bounded_font_list(v: &str) -> Option<String> {
    if v.len() <= MAX_FONT_NAME {
        return (!v.is_empty()).then(|| v.to_string());
    }
    let mut end = 0usize;
    for part in v.split_inclusive(';') {
        let next = end + part.len();
        if next > MAX_FONT_NAME {
            break;
        }
        end = next;
    }
    let kept = v.get(..end)?.trim_end_matches(';');
    (!kept.is_empty()).then(|| kept.to_string())
}

impl PropCtx {
    pub fn style_id(&self, id: &str) -> String {
        self.alias.get(id).cloned().unwrap_or_else(|| id.to_string())
    }

    /// The style a `w:pStyle`/`w:rStyle` value refers to: `None` when empty or one of
    /// [`Self::unreferenced_styles`].
    fn style_ref(&self, v: &str) -> Option<String> {
        if v.is_empty() {
            return None;
        }
        let id = self.style_id(v);
        (!self.unreferenced_styles.contains(&id)).then_some(id)
    }

    fn theme_font(&self, t: &str) -> Option<String> {
        let major = t.starts_with("major");
        let latin = if major { &self.major_font } else { &self.minor_font };
        if t.ends_with("Bidi") {
            return Some(self.bidi_theme_font(major));
        }
        if t.ends_with("EastAsia") {
            return Some(self.latin_ea_theme_font(major));
        }
        (!latin.is_empty()).then(|| latin.clone())
    }

    /// The font a `majorBidi`/`minorBidi` theme slot names. Measured in Word for Mac: the theme's
    /// font for the script of the settings' `w:themeFontLang/@w:bidi` (its `a:latin` for a Latin
    /// language), else the theme's `a:cs`, else Times New Roman; with no bidi language there,
    /// Times New Roman whatever the theme says. The run's own `w:lang` plays no part.
    fn bidi_theme_font(&self, major: bool) -> String {
        let (latin, cs, scripts) =
            if major { (&self.major_font, &self.major_cs, &self.major_scripts) } else { (&self.minor_font, &self.minor_cs, &self.minor_scripts) };
        let named = |f: &String| (!f.is_empty()).then(|| f.clone());
        let Some(script) = self.bidi_script else { return BIDI_THEME_FALLBACK_FONT.to_string() };
        let by_script = if script == "Latn" { named(latin) } else { scripts.iter().find(|(s, _)| s == script).and_then(|(_, f)| named(f)) };
        by_script.or_else(|| named(cs)).unwrap_or_else(|| BIDI_THEME_FALLBACK_FONT.to_string())
    }

    /// The font a `majorEastAsia`/`minorEastAsia` theme slot names in `w:asciiTheme` /
    /// `w:hAnsiTheme`, for the run's Latin text. Measured in Word: the theme's font for the script
    /// of the settings' `w:themeFontLang/@w:eastAsia`, else the theme's `a:ea`, else SimHei for the
    /// major slot with a Simplified Chinese language and Times New Roman otherwise; with no East
    /// Asian language there, Times New Roman whatever the theme says (unlike `w:eastAsiaTheme`,
    /// which falls back to Japanese). The run's own `w:lang` plays no part.
    fn latin_ea_theme_font(&self, major: bool) -> String {
        let (ea, scripts) = if major { (&self.major_ea, &self.major_scripts) } else { (&self.minor_ea, &self.minor_scripts) };
        let named = |f: &String| (!f.is_empty()).then(|| f.clone());
        let Some(script) = self.ea_script else { return EA_THEME_LATIN_FALLBACK_FONT.to_string() };
        scripts
            .iter()
            .find(|(s, _)| s == script)
            .and_then(|(_, f)| named(f))
            .or_else(|| named(ea))
            .unwrap_or_else(|| if major && script == "Hans" { EA_THEME_HANS_MAJOR_FALLBACK_FONT } else { EA_THEME_LATIN_FALLBACK_FONT }.to_string())
    }

    /// The font a `w:eastAsiaTheme` slot names. Measured in Word: for `majorEastAsia` /
    /// `minorEastAsia`, the major / minor theme font for the script of the settings'
    /// `w:themeFontLang/@w:eastAsia` (Japanese when it names none), else the theme's `a:ea`, else
    /// none. Any other slot names what it names in `w:asciiTheme`.
    fn ea_theme_font(&self, t: &str) -> Option<String> {
        let major = match t {
            "majorEastAsia" => true,
            "minorEastAsia" => false,
            _ => return self.theme_font(t),
        };
        let (ea, scripts) = if major { (&self.major_ea, &self.major_scripts) } else { (&self.minor_ea, &self.minor_scripts) };
        let named = |f: &String| (!f.is_empty()).then(|| f.clone());
        let script = self.ea_script.unwrap_or("Jpan");
        scripts.iter().find(|(s, _)| s == script).and_then(|(_, f)| named(f)).or_else(|| named(ea))
    }

    /// The theme colour `e` names in `attr` (`w:themeColor`, `w:themeFill`), through the colour
    /// scheme mapping, with its `tint` or else its `shade` (hex bytes) applied to the HSL
    /// luminance as Word does: given both, Word applies the tint alone (MS-OI29500 17.3.2.6 b,
    /// 17.4.32 a). When given it supersedes the fixed colour; `None` leaves the fixed one.
    fn theme_color(&self, e: &El, attr: &str, tint: &str, shade: &str) -> Option<Rgb> {
        let logical = |i: usize| self.color_map.and_then(|m| m.get(i).copied()).unwrap_or(i);
        let slot = match e.attr(attr)? {
            "dark1" => 0,
            "light1" => 1,
            "dark2" => 2,
            "light2" => 3,
            "text1" => logical(0),
            "background1" => logical(1),
            "text2" => logical(2),
            "background2" => logical(3),
            "accent1" => logical(4),
            "accent2" => logical(5),
            "accent3" => logical(6),
            "accent4" => logical(7),
            "accent5" => logical(8),
            "accent6" => logical(9),
            "hyperlink" => logical(10),
            "followedHyperlink" => logical(11),
            _ => return None,
        };
        let mut c = *self.theme_colors.get(slot)?;
        let byte = |a: &str| e.attr(a).and_then(|v| u8::from_str_radix(v.trim(), 16).ok()).map(|v| f64::from(v) / 255.0);
        if let Some(t) = byte(tint) {
            c = adjust_lum(c, |l| l * t + (1.0 - t));
        } else if let Some(s) = byte(shade) {
            c = adjust_lum(c, |l| l * s);
        }
        Some(c)
    }

    /// How a `w:shd` states no colour, if it does, given its colour as [`PropCtx::shd_fill`]
    /// reads it (so a theme colour isn't worked out twice).
    pub fn shd_off(e: &El, fill: Option<Rgb>) -> Option<FillOff> {
        match e.attr("w:val") {
            Some("nil") => Some(FillOff::Nil),
            Some("clear") if fill.is_none() => Some(FillOff::Auto),
            _ => None,
        }
    }

    /// `w:shd`: the colour it paints. Clear shading is its fill (a theme fill first). A percentage
    /// pattern (`pct5` … `pct95`, and `solid` = 100%) is its pattern colour (`w:color`, a theme
    /// one first; automatic = black) laid over the fill (automatic = white) at that coverage, so
    /// it is drawn as the colour the pattern averages to: `pct80` black on white is `333333`.
    pub fn shd_fill(&self, e: &El) -> Option<Rgb> {
        // `nil` counts as no shading, whatever fill it carries (MS-OI29500 17.18.78).
        if e.attr("w:val") == Some("nil") {
            return None;
        }
        let fill = self.theme_color(e, "w:themeFill", "w:themeFillTint", "w:themeFillShade").or_else(|| shd_fill(e));
        let Some(cover) = e.attr("w:val").and_then(pattern_cover) else { return fill };
        let ink = self
            .theme_color(e, "w:themeColor", "w:themeTint", "w:themeShade")
            .or_else(|| e.attr("w:color").and_then(st_hex_color))
            .unwrap_or(Rgb::BLACK);
        Some(blend(ink, fill.unwrap_or(Rgb::WHITE), cover))
    }

    /// A run's `w:shd`: its fill, or explicitly no shading when it is a `clear` or `nil` pattern
    /// with no fill colour (`w:fill="auto"` or none), which Word writes for No Color over a style's
    /// shading (ECMA-376 Part 1 §17.3.2.32, §17.18.78). Other patterns without a colour stay unset.
    fn run_shade(&self, e: &El) -> Option<Shade> {
        if let Some(c) = self.shd_fill(e) {
            return Some(Shade::Color(c));
        }
        matches!(e.attr("w:val"), None | Some("clear" | "nil")).then_some(Shade::None)
    }

    /// The character properties `e` (a `w:rPr`) sets: direct formatting, plus the fonts, size,
    /// weight and posture of the complex-script and East Asian text beside them.
    pub fn rpr(&self, e: &El) -> CharProps {
        let mut c = CharProps::default();
        for k in e.els() {
            match k.name.as_str() {
                "w:rStyle" => c.style = k.attr("w:val").and_then(|v| self.style_ref(v)),
                "w:rFonts" => {
                    // A theme font supersedes the fixed font beside it (`w:asciiTheme` over
                    // `w:ascii`, `w:hAnsiTheme` over `w:hAnsi`).
                    // A LibreOffice file names the Latin font as a semicolon-separated fallback
                    // list. Names are bounded like `w:cs`/`w:eastAsia` below: a longer one is
                    // corrupt or hostile, and every piece of text drawn in it would pay for its
                    // whole length as the list is classified (see `bounded_font_list`).
                    let named = |a: &str| k.attr(a).and_then(bounded_font_list);
                    let themed = |a: &str| k.attr(a).and_then(|t| self.theme_font(t));
                    // `w:eastAsia` and `w:cs` name fonts for other scripts and stay in `font_ea` /
                    // `font_cs`: `w:hint` only picks between them for ambiguous characters, never for
                    // Latin letters. A Normal style with only `w:eastAsia`/`w:cs` keeps the
                    // `docDefaults` font, and so does a hinted run, as in Word.
                    c.font = themed("w:asciiTheme").or_else(|| named("w:ascii")).or_else(|| themed("w:hAnsiTheme")).or_else(|| named("w:hAnsi"));
                    // The complex-script font (Persian, Arabic, Hebrew text). A `w:cstheme` font is
                    // left to inherit: the theme's per-script fonts aren't read.
                    c.font_cs = k.attr("w:cs").filter(|f| !f.is_empty() && f.len() < 256).map(str::to_string);
                    // The East Asian font (Chinese, Japanese, Korean text): a `w:eastAsiaTheme` font
                    // supersedes `w:eastAsia` beside it, as Word draws it.
                    c.font_ea = k
                        .attr("w:eastAsiaTheme")
                        .and_then(|t| self.ea_theme_font(t))
                        .filter(|f| f.len() < 256)
                        .or_else(|| k.attr("w:eastAsia").filter(|f| !f.is_empty() && f.len() < 256).map(str::to_string));
                    // Which font characters of ambiguous script take: `eastAsia` sets curly quotes,
                    // dashes and ellipses in the East Asian font; `default` and `cs` don't.
                    c.hint_ea = k.attr("w:hint").map(|h| h == "eastAsia");
                    // The theme slots themselves are kept for saving: Word resolves them (over the
                    // named fonts) when it lays the text out, and dropping them changes its line
                    // breaks in a document with an East Asian language.
                    c.font_ea_theme = k.attr("w:eastAsiaTheme").and_then(ThemeFont::parse);
                    c.font_cs_theme = k.attr("w:cstheme").and_then(ThemeFont::parse);
                    // The Latin slots too, when `font` came from them: saving writes them back while
                    // they still name `font`, so the text keeps following the theme in Word.
                    if c.font.is_some() {
                        let latin = |a: &str| k.attr(a).and_then(ThemeFont::parse).filter(|t| t.is_latin());
                        c.font_ascii_theme = latin("w:asciiTheme");
                        c.font_hansi_theme = latin("w:hAnsiTheme");
                    }
                }
                "w:b" => c.bold = Some(on_off(k)),
                "w:bCs" => c.bold_cs = Some(on_off(k)),
                "w:i" => c.italic = Some(on_off(k)),
                "w:iCs" => c.italic_cs = Some(on_off(k)),
                "w:cs" => c.cs = Some(on_off(k)),
                "w:caps" => c.caps = Some(on_off(k)),
                "w:smallCaps" => c.small_caps = Some(on_off(k)),
                "w:em" => c.emphasis = Some(k.attr("w:val").map(wordcraft_doc::props::EmphasisMark::from_ooxml).unwrap_or_default()),
                "w:strike" => c.strike = Some(on_off(k)),
                "w:dstrike" => c.double_strike = Some(on_off(k)),
                "w:outline" => c.outline = Some(on_off(k)),
                "w:shadow" => c.shadow = Some(on_off(k)),
                "w:emboss" => c.emboss = Some(on_off(k)),
                "w:imprint" => c.engrave = Some(on_off(k)),
                "w:noProof" => c.no_proof = Some(on_off(k)),
                "w:vanish" => c.hidden = Some(on_off(k)),
                "w:webHidden" => c.web_hidden = Some(on_off(k)),
                "w:specVanish" => c.spec_vanish = Some(on_off(k)),
                "w:snapToGrid" => c.snap_to_grid = Some(on_off(k)),
                "w:rtl" => c.rtl = Some(on_off(k)),
                "w:color" => {
                    c.color = match (self.theme_color(k, "w:themeColor", "w:themeTint", "w:themeShade"), k.attr("w:val")) {
                        (Some(t), _) => Some(TextColor::Rgb(t)),
                        (None, Some(v)) if v.eq_ignore_ascii_case("auto") => Some(TextColor::Auto),
                        (None, Some(v)) => st_hex_color(v).map(TextColor::Rgb),
                        (None, None) => None,
                    }
                }
                "w:spacing" => c.spacing = tw(k, "w:val").map(|v| v.clamp(-1584.0, 1584.0)),
                // Fit Text (§17.3.2.14): a width in twips; without a usable one the element is ignored.
                "w:fitText" => {
                    c.fit_text = tw(k, "w:val")
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .map(|v| wordcraft_doc::props::FitText { width: v.min(1584.0), id: k.attr("w:id").and_then(u32_of) })
                }
                "w:w" => c.scale = k.attr("w:val").and_then(|v| measure(v.trim_end_matches('%'), 1.0)).map(|v| v.clamp(1.0, 600.0)),
                "w:kern" => c.kern = k.attr("w:val").and_then(|v| measure(v, 2.0)).map(|v| v.clamp(0.0, 1638.0)),
                "w:position" => c.position = k.attr("w:val").and_then(|v| measure(v, 2.0)).map(|v| v.clamp(-1584.0, 1584.0)),
                "w:sz" => c.size = k.attr("w:val").and_then(|v| measure(v, 2.0)).filter(|v| *v > 0.0).map(|v| v.clamp(1.0, 1638.0)),
                "w:szCs" => c.size_cs = k.attr("w:val").and_then(|v| measure(v, 2.0)).filter(|v| *v > 0.0).map(|v| v.clamp(1.0, 1638.0)),
                "w:highlight" => c.highlight = k.attr("w:val").map(Highlight::from_ooxml),
                "w:u" => {
                    // w:val has no default in the schema: without it Word draws no underline
                    c.underline = k.attr("w:val").map(Underline::from_ooxml);
                    c.underline_color =
                        self.theme_color(k, "w:themeColor", "w:themeTint", "w:themeShade").or_else(|| k.attr("w:color").and_then(st_hex_color));
                }
                "w:bdr" => c.border = Some(self.text_border(k)),
                "w:shd" => c.shading = self.run_shade(k),
                "w:vertAlign" => {
                    c.vert_align = k.attr("w:val").map(|v| match v {
                        "superscript" => VertAlign::Superscript,
                        "subscript" => VertAlign::Subscript,
                        _ => VertAlign::Baseline,
                    })
                }
                "w:eastAsianLayout" => {
                    let l = east_asian_layout(k);
                    c.east_asian_layout = (l != EastAsianLayout::default()).then_some(l);
                }
                "w:lang" => {
                    c.lang = k.attr("w:val").map(str::trim).filter(|v| !v.is_empty() && v.len() < 64).map(str::to_string);
                    c.lang_bidi = k.attr("w:bidi").map(str::trim).filter(|v| !v.is_empty() && v.len() < 64).map(Box::from);
                    c.lang_ea = k.attr("w:eastAsia").map(str::trim).filter(|v| !v.is_empty() && v.len() < 64).map(Box::from);
                }
                "w14:ligatures" => c.ligatures = k.attr("w14:val").and_then(wordcraft_doc::props::Ligatures::from_ooxml),
                "w14:numForm" => c.num_form = k.attr("w14:val").and_then(wordcraft_doc::props::NumForm::from_ooxml),
                "w14:numSpacing" => c.num_spacing = k.attr("w14:val").and_then(wordcraft_doc::props::NumSpacing::from_ooxml),
                "w14:stylisticSets" => c.stylistic_sets = Some(stylistic_sets(k)),
                "w14:cntxtAlts" => c.contextual_alternates = Some(w14_on_off(k)),
                n if n.starts_with("w14:") => {
                    let fx = c.text_effects.get_or_insert_with(Default::default);
                    super::wordart::read(k, &self.theme, fx);
                    if fx.is_empty() {
                        c.text_effects = None;
                    }
                }
                _ => {}
            }
        }
        c
    }

    /// `w:pPr` (without `w:sectPr`; `w:rPr` is the paragraph mark, returned separately).
    pub fn ppr(&self, e: &El) -> (ParaProps, CharProps) {
        // (`w:numPr` with a level and no list sets `LEVEL_ONLY`, resolved by the caller.)
        let mut p = ParaProps::default();
        let mut mark = CharProps::default();
        for k in e.els() {
            match k.name.as_str() {
                "w:pStyle" => p.style = k.attr("w:val").and_then(|v| self.style_ref(v)),
                "w:keepNext" => p.keep_next = Some(on_off(k)),
                "w:keepLines" => p.keep_lines = Some(on_off(k)),
                "w:pageBreakBefore" => p.page_break_before = Some(on_off(k)),
                "w:widowControl" => p.widow_control = Some(on_off(k)),
                "w:contextualSpacing" => p.contextual_spacing = Some(on_off(k)),
                "w:mirrorIndents" => p.mirror_indents = Some(on_off(k)),
                "w:adjustRightInd" => p.adjust_right_indent = Some(on_off(k)),
                "w:suppressAutoHyphens" => p.suppress_hyphens = Some(on_off(k)),
                "w:suppressLineNumbers" => p.suppress_line_numbers = Some(on_off(k)),
                "w:bidi" => p.bidi = Some(on_off(k)),
                "w:textDirection" => p.text_direction = k.attr("w:val").and_then(ParagraphTextDirection::from_ooxml),
                "w:kinsoku" => p.kinsoku = Some(on_off(k)),
                "w:wordWrap" => p.word_wrap = Some(on_off(k)),
                "w:overflowPunct" => p.overflow_punct = Some(on_off(k)),
                "w:topLinePunct" => p.top_line_punct = Some(on_off(k)),
                "w:autoSpaceDE" => p.auto_space_de = Some(on_off(k)),
                "w:autoSpaceDN" => p.auto_space_dn = Some(on_off(k)),
                "w:snapToGrid" => p.snap_to_grid = Some(on_off(k)),
                "w:divId" => p.div_id = div_id(k).map(String::into_boxed_str),
                "w:textAlignment" => p.text_alignment = k.attr("w:val").and_then(TextAlignment::from_ooxml),
                "w:framePr" => {
                    if let Some(kind @ ("drop" | "margin")) = k.attr("w:dropCap") {
                        p.drop_cap = Some(k.attr("w:lines").and_then(u32_of).unwrap_or(3).clamp(1, 10) as u8);
                        p.drop_cap_margin = (kind == "margin").then_some(true);
                        p.drop_cap_distance =
                            tw(k, "w:hSpace").filter(|d| d.is_finite() && *d > 0.0).map(|d| d.min(wordcraft_doc::resolve::MAX_DROP_CAP_DISTANCE));
                    } else {
                        p.frame = Some(text_frame(k));
                    }
                }
                "w:numPr" => {
                    let num = k.child_val("w:numId").and_then(u32_of);
                    // Unlike the general unit reader, ilvl accepts integer text only.
                    let ilvl =
                        k.child_val("w:ilvl").filter(|v| v.trim().trim_start_matches(['+', '-']).bytes().all(|b| b.is_ascii_digit())).and_then(int);
                    let Some(level) = word_list_level(ilvl.unwrap_or(0)) else {
                        p.numbering = None;
                        continue;
                    };
                    match (num, ilvl) {
                        (Some(num), _) => p.numbering = Some(NumRef { num, level }),
                        // A level without a list: the list comes from the based-on style, as in
                        // a Heading 3 that only says "level 3" of Heading 2's list. Resolved once
                        // the styles are read (`resolve_list_levels`).
                        (None, Some(_)) => p.numbering = Some(NumRef { num: LEVEL_ONLY, level }),
                        (None, None) => {}
                    }
                }
                "w:pBdr" => p.borders = Some(self.text_borders(k)),
                "w:shd" => p.shading = self.shd_fill(k),
                "w:tabs" => {
                    let tabs: Vec<TabStop> = k.children("w:tab").take(64).filter_map(tab_stop).collect();
                    p.tabs = Some(tabs);
                }
                "w:spacing" => {
                    if let Some(v) = tw_u16(k, "w:before") {
                        p.space_before = Some(v.max(0.0));
                    }
                    if let Some(v) = tw_u16(k, "w:after") {
                        p.space_after = Some(v.max(0.0));
                    }
                    // Line units (hundredths of a line), which win when non-zero.
                    let lines = |a: &str| k.attr(a).and_then(int).map(|v| v.clamp(0, 13_200) as f32 / 100.0);
                    if let Some(v) = lines("w:beforeLines") {
                        p.space_before_lines = Some(v);
                    }
                    if let Some(v) = lines("w:afterLines") {
                        p.space_after_lines = Some(v);
                    }
                    // HTML-style automatic spacing; "0" switches an inherited one off.
                    let auto = |name| k.attr(name).map(|v| matches!(v.trim(), "1" | "true" | "on"));
                    if let Some(a) = auto("w:beforeAutospacing") {
                        p.space_before_auto = Some(a);
                    }
                    if let Some(a) = auto("w:afterAutospacing") {
                        p.space_after_auto = Some(a);
                    }
                    if let Some(line) = k.attr("w:line") {
                        // Word reads the rule case-insensitively (`atleast` is seen in the wild).
                        let rule = k.attr("w:lineRule").unwrap_or("auto").to_ascii_lowercase();
                        // Beyond 16 bits the wrapped value's sign decides the rule (`wrap_line_height`).
                        let wrapped = wrap_line_height(line, rule == "exact");
                        p.line_spacing = match (wrapped, rule.as_str()) {
                            (Some(s), _) if s < 0 => Some(LineSpacing::Exactly(-f32::from(s) / 20.0)),
                            (Some(0), _) => Some(LineSpacing::AtLeast(0.0)),
                            (Some(s), "auto") => Some(LineSpacing::Multiple((f32::from(s) / 240.0).clamp(0.06, 132.0))),
                            (Some(s), _) => Some(LineSpacing::AtLeast(f32::from(s) / 20.0)),
                            (None, _) => match rule.as_str() {
                                "exact" => measure(line, 20.0).map(|v| LineSpacing::Exactly(v.abs())),
                                "atleast" => measure(line, 20.0).map(|v| LineSpacing::AtLeast(v.abs())),
                                // Strict OOXML writes the height with a unit (`13.90pt`, #2329).
                                _ => line_multiple(line).map(|v| LineSpacing::Multiple(v.abs().clamp(0.06, 132.0))),
                            },
                        };
                    }
                }
                "w:ind" => {
                    if let Some(v) = tw_i16(k, "w:left").or_else(|| tw_i16(k, "w:start")) {
                        p.indent_left = Some(v);
                    }
                    if let Some(v) = tw_i16(k, "w:right").or_else(|| tw_i16(k, "w:end")) {
                        p.indent_right = Some(v);
                    }
                    if let Some(v) = tw_i16(k, "w:hanging") {
                        p.indent_first = Some(-v);
                    } else if let Some(v) = tw_i16(k, "w:firstLine") {
                        p.indent_first = Some(v);
                    }
                    // Character units (hundredths of a character), which win when non-zero.
                    let chars = |a: &str| k.attr(a).and_then(int).map(|v| v.clamp(-158_400, 158_400) as f32 / 100.0);
                    if let Some(v) = chars("w:leftChars").or_else(|| chars("w:startChars")) {
                        p.indent_left_chars = Some(v);
                    }
                    if let Some(v) = chars("w:rightChars").or_else(|| chars("w:endChars")) {
                        p.indent_right_chars = Some(v);
                    }
                    match (chars("w:hangingChars"), chars("w:firstLineChars")) {
                        (Some(h), f) if h != 0.0 || f.is_none() => p.indent_first_chars = Some(-h),
                        (_, Some(f)) => p.indent_first_chars = Some(f),
                        _ => {}
                    }
                }
                "w:jc" => {
                    p.align = k.attr("w:val").map(align);
                    p.kashida = k.attr("w:val").and_then(kashida);
                }
                "w:outlineLvl" => p.outline_level = k.attr("w:val").and_then(u32_of).map(|v| v.min(9) as u8),
                // [MS-DOCX] "Collapsed by default" (an on/off with `w:val`; `w15:val` seen too).
                "w15:collapsed" => {
                    p.collapsed = Some(k.attr("w:val").or_else(|| k.attr("w15:val")).is_none_or(|v| !matches!(v.trim(), "0" | "false" | "off")))
                }
                "w:rPr" => mark = self.rpr(k),
                _ => {}
            }
        }
        (p, mark)
    }
}

pub fn align(v: &str) -> Align {
    match v {
        "center" => Align::Center,
        "right" | "end" => Align::Right,
        "both" | "justify" | "lowKashida" | "mediumKashida" | "highKashida" => Align::Justify,
        "distribute" | "thaiDistribute" => Align::Distribute,
        _ => Align::Left,
    }
}

/// The kashida level of a `w:jc` value (`lowKashida`… read as justified, [`align`]).
pub fn kashida(v: &str) -> Option<wordcraft_doc::props::Kashida> {
    use wordcraft_doc::props::Kashida;
    match v {
        "lowKashida" => Some(Kashida::Low),
        "mediumKashida" => Some(Kashida::Medium),
        "highKashida" => Some(Kashida::High),
        _ => None,
    }
}

fn tab_stop(t: &El) -> Option<TabStop> {
    let pos = tw(t, "w:pos")?;
    let align = match t.attr("w:val").unwrap_or("left") {
        "center" => TabAlign::Center,
        "right" | "end" => TabAlign::Right,
        "decimal" => TabAlign::Decimal,
        "bar" => TabAlign::Bar,
        "clear" => TabAlign::Clear,
        _ => TabAlign::Left,
    };
    Some(TabStop { pos, align, leader: tab_leader(t.attr("w:leader").unwrap_or("none")) })
}

/// A tab stop's or positional tab's `w:leader` (`ST_TabTlc`, `ST_PTabLeader`).
pub(crate) fn tab_leader(v: &str) -> TabLeader {
    match v {
        "dot" => TabLeader::Dot,
        "hyphen" => TabLeader::Hyphen,
        "underscore" => TabLeader::Underscore,
        "heavy" => TabLeader::Heavy,
        "middleDot" => TabLeader::MiddleDot,
        _ => TabLeader::None,
    }
}

/// `w:shd/@w:fill` (a fill colour; `auto` = none), ignoring theme fills and the pattern
/// ([`PropCtx::shd_fill`]).
fn shd_fill(e: &El) -> Option<Rgb> {
    e.attr("w:fill").and_then(st_hex_color)
}

/// How much of the area a `w:shd/@w:val` percentage pattern covers in its pattern colour
/// (ECMA-376 §17.18.78 `ST_Shd`): `solid` all of it, `pctN` N% (`pct12`, `pct37`, `pct62` and
/// `pct87` are the eighths, 12.5% … 87.5%). `None` for clear, nil and the stripe and cross
/// patterns, which keep their fill.
fn pattern_cover(val: &str) -> Option<f32> {
    if val == "solid" {
        return Some(1.0);
    }
    let n: u8 = val.strip_prefix("pct")?.parse().ok()?;
    let pct = match n {
        12 | 37 | 62 | 87 => f32::from(n) + 0.5,
        _ => f32::from(n.min(100)),
    };
    Some(pct / 100.0)
}

/// `ink` over `paper` at `cover` (0 to 1), channel by channel: the paper moved towards the ink by
/// `cover` of the way, that step rounded half away from zero. Word's own PDF export draws these
/// patterns as such flat fills: `pct10` black on white is `E5E5E5` (255 − 26), `pct25` `BFBFBF`
/// and `pct80` `333333`.
fn blend(ink: Rgb, paper: Rgb, cover: f32) -> Rgb {
    let c = cover.clamp(0.0, 1.0);
    let mix = |i: u8, p: u8| (f32::from(p) + (c * (f32::from(i) - f32::from(p))).round()).clamp(0.0, 255.0) as u8;
    Rgb(mix(ink.0, paper.0), mix(ink.1, paper.1), mix(ink.2, paper.2))
}

impl PropCtx {
    /// One border (`CT_Border`); its theme colour supersedes `w:color`, as for text.
    /// A paragraph (`w:pBdr`), character (`w:bdr`) or page (`w:pgBorders`) border side: one
    /// without `w:sz` is width 0 like `w:sz="0"`, as Word reads it — drawn at its thinnest line
    /// and taking no room (ECMA-376 Part 1 §17.3.4 gives no default).
    pub fn text_border(&self, e: &El) -> Border {
        self.border_or(e, 0.0)
    }

    /// A border side whose missing `w:sz` is `default_width` points.
    fn border_or(&self, e: &El, default_width: f32) -> Border {
        let style = BorderStyle::from_ooxml(e.attr("w:val").unwrap_or("single"));
        let width = e.attr("w:sz").and_then(|v| measure(v, 8.0)).unwrap_or(default_width).clamp(0.0, 12.0);
        let color = self.theme_color(e, "w:themeColor", "w:themeTint", "w:themeShade").or_else(|| e.attr("w:color").and_then(st_hex_color));
        let space = e.attr("w:space").and_then(|v| measure(v, 1.0)).unwrap_or(0.0).clamp(0.0, 31.0);
        Border { style, width, color, space }
    }

    /// `w:divBdr` (sides without `w:sz` are 1/2 pt).
    pub fn borders(&self, e: &El) -> Borders {
        self.borders_or(e, 0.5)
    }

    /// `w:tblBorders`, `w:tcBorders`, and a table style's: a side without `w:sz` is width 0 too,
    /// as `w:sz="0"`. Word gives neither any room (`w:sz="1"` takes an eighth of a point) and
    /// draws both at its thinnest line; read as half a point, every row below a pandoc table's
    /// header rule moved down half a point.
    pub fn table_borders(&self, e: &El) -> Borders {
        self.borders_or(e, 0.0)
    }

    /// A `w:tcBorders`'s diagonals (`w:tl2br`, `w:tr2bl`, ECMA-376 §17.4.74 and §17.4.80), which
    /// only a cell has; a side without `w:sz` is width 0, as in [`PropCtx::table_borders`].
    pub fn cell_diagonals(&self, e: &El) -> CellDiagonals {
        let mut d = CellDiagonals::default();
        for k in e.els() {
            match k.local() {
                "tl2br" => d.tl2br = Some(self.border_or(k, 0.0)),
                "tr2bl" => d.tr2bl = Some(self.border_or(k, 0.0)),
                _ => {}
            }
        }
        d
    }

    /// `w:pBdr`, `w:pgBorders` (sides without `w:sz` are width 0, [`PropCtx::text_border`]).
    pub fn text_borders(&self, e: &El) -> Borders {
        self.borders_or(e, 0.0)
    }

    fn borders_or(&self, e: &El, default_width: f32) -> Borders {
        let side = |k: &El| Some(self.border_or(k, default_width));
        let mut b = Borders::default();
        for k in e.els() {
            match k.local() {
                "top" => b.top = side(k),
                "left" | "start" => b.left = side(k),
                "bottom" => b.bottom = side(k),
                "right" | "end" => b.right = side(k),
                "between" | "insideH" => b.between = side(k),
                "insideV" => b.inside_v = side(k),
                _ => {}
            }
        }
        b
    }
}

/// Margins element (`w:tblCellMar`, `w:tcMar`) → [top, left, bottom, right].
pub fn margins(e: &El) -> [f32; 4] {
    margin_sides(e).map(|side| side.unwrap_or(0.0))
}

fn margin_sides(e: &El) -> [Option<f32>; 4] {
    let get = |names: &[&str]| names.iter().find_map(|n| e.child(n)).and_then(|c| tw(c, "w:w")).map(|v| v.clamp(0.0, 1584.0));
    [get(&["w:top"]), get(&["w:left", "w:start"]), get(&["w:bottom"]), get(&["w:right", "w:end"])]
}

impl PropCtx {
    /// A row's table property exceptions (`w:tblPrEx`, §17.4.61). Cell margins that set only
    /// some sides keep which ones (`partial_cell_margins`): the others are the table's.
    pub fn row_tblpr(&self, e: &El) -> TableProps {
        let mut props = self.tblpr(e);
        if let Some(margins) = e.child("w:tblCellMar") {
            let sides = margin_sides(margins);
            if sides.iter().any(Option::is_none) {
                props.cell_margins = None;
                props.cell_margin_sides = None;
                props.partial_cell_margins = Some(sides);
            }
        }
        props
    }

    pub fn tblpr(&self, e: &El) -> TableProps {
        let mut t = TableProps::default();
        for k in e.els() {
            match k.name.as_str() {
                "w:tblStyle" => t.style = k.attr("w:val").filter(|v| !v.is_empty()).map(|v| self.style_id(v)),
                "w:tblW" => {
                    let ty = k.attr("w:type").unwrap_or("dxa");
                    let w = k.attr("w:w").unwrap_or("0");
                    match ty {
                        "pct" => {
                            t.width_pct = if let Some(p) = w.strip_suffix('%') { measure(p, 1.0) } else { measure(w, 50.0) }
                                .map(|v| v.clamp(0.0, 1000.0))
                                .filter(|v| *v > 0.0)
                        }
                        "auto" | "nil" => {}
                        _ => t.width = measure(w, 20.0).filter(|v| *v > 0.0),
                    }
                }
                "w:jc" => t.align = k.attr("w:val").map(align),
                "w:tblInd" => t.indent = tw(k, "w:w"),
                "w:tblBorders" => t.borders = Some(self.table_borders(k)),
                "w:shd" => t.shading = self.shd_fill(k),
                "w:tblLayout" => t.fixed = k.attr("w:type") == Some("fixed"),
                "w:bidiVisual" => t.bidi_visual = on_off(k),
                "w:tblCellMar" => {
                    let sides = margin_sides(k);
                    t.cell_margins = Some(sides.map(|side| side.unwrap_or(0.0)));
                    t.cell_margin_sides = sides.iter().any(Option::is_none).then(|| sides.map(|side| side.is_some()));
                }
                "w:tblCellSpacing" => t.cell_spacing = cell_spacing(k),
                "w:tblLook" => t.look = look(k),
                "w:tblpPr" => t.float = Some(table_float(k)),
                "w:tblOverlap" => {
                    if let Some(f) = t.float.as_mut() {
                        f.overlap = k.attr("w:val") != Some("never");
                    }
                }
                "w:tblCaption" => t.caption = k.attr("w:val").map(cap_alt),
                "w:tblDescription" => t.description = k.attr("w:val").map(cap_alt),
                _ => {}
            }
        }
        t
    }
}

/// `w:tblLook` in either the attribute form or the legacy hex bitmask form.
pub fn look(e: &El) -> TableLook {
    let mut l = TableLook::default();
    if let Some(v) = e.attr("w:val") {
        let bits = u32::from_str_radix(v.trim(), 16).unwrap_or(0x04A0);
        l.header_row = bits & 0x0020 != 0;
        l.total_row = bits & 0x0040 != 0;
        l.first_column = bits & 0x0080 != 0;
        l.last_column = bits & 0x0100 != 0;
        l.banded_rows = bits & 0x0200 == 0;
        l.banded_columns = bits & 0x0400 == 0;
    }
    let b = |name: &str| e.attr(name).map(|v| !matches!(v, "0" | "false" | "off"));
    if let Some(v) = b("w:firstRow") {
        l.header_row = v;
    }
    if let Some(v) = b("w:lastRow") {
        l.total_row = v;
    }
    if let Some(v) = b("w:firstColumn") {
        l.first_column = v;
    }
    if let Some(v) = b("w:lastColumn") {
        l.last_column = v;
    }
    if let Some(v) = b("w:noHBand") {
        l.banded_rows = !v;
    }
    if let Some(v) = b("w:noVBand") {
        l.banded_columns = !v;
    }
    l
}

pub fn trpr(e: &El) -> RowProps {
    let mut r = RowProps::default();
    for k in e.els() {
        match k.name.as_str() {
            "w:trHeight" => {
                r.height = tw(k, "w:val").map(|v| v.abs());
                let rule = k.attr("w:hRule").map(str::to_ascii_lowercase);
                r.height_rule = match rule.as_deref() {
                    Some("exact") => HeightRule::Exact,
                    Some("auto") => HeightRule::Auto,
                    _ => HeightRule::AtLeast,
                };
                // Beyond 16 bits the wrapped value's sign decides the rule (`wrap_line_height`).
                let wrapped = match rule.as_deref() {
                    Some("auto") => None,
                    r => k.attr("w:val").and_then(|v| wrap_line_height(v, r == Some("exact"))),
                };
                if let Some(s) = wrapped {
                    r.height = Some(f32::from(s).abs() / 20.0);
                    r.height_rule = if s < 0 { HeightRule::Exact } else { HeightRule::AtLeast };
                }
            }
            "w:tblHeader" => (r.header, r.header_off) = (on_off(k), !on_off(k)),
            "w:cantSplit" => (r.cant_split, r.cant_split_off) = (on_off(k), !on_off(k)),
            "w:hidden" => r.hidden = on_off(k),
            "w:gridBefore" => r.grid_before = k.attr("w:val").and_then(u32_of).unwrap_or(0).min(63),
            "w:gridAfter" => r.grid_after = k.attr("w:val").and_then(u32_of).unwrap_or(0).min(63),
            "w:wBefore" => r.w_before = gap_width(k),
            "w:wAfter" => r.w_after = gap_width(k),
            "w:divId" => r.div_id = div_id(k),
            "w:tblCellSpacing" => r.cell_spacing = cell_spacing(k),
            "w:jc" => r.align = k.attr("w:val").map(align),
            _ => {}
        }
    }
    r
}

/// The longest div id kept (`ST_DecimalNumber`; Word writes ten digits).
const MAX_DIV_ID: usize = 32;

/// `w:divId`'s value: a non-empty, short id.
pub fn div_id(k: &El) -> Option<String> {
    k.attr("w:val").map(str::trim).filter(|v| !v.is_empty() && v.len() <= MAX_DIV_ID).map(str::to_string)
}

/// `w:tblCellSpacing` in points: a width in twips (`dxa`, ECMA-376 §17.4.43); `nil` is none.
fn cell_spacing(k: &El) -> Option<f32> {
    match k.attr("w:type") {
        None | Some("dxa") => tw(k, "w:w").filter(|v| v.is_finite() && *v >= 0.0).map(|v| v.min(1584.0)),
        _ => None,
    }
}

/// `w:wBefore`/`w:wAfter` in points: only a width in twips (`dxa`) is kept.
fn gap_width(k: &El) -> Option<f32> {
    match k.attr("w:type") {
        None | Some("dxa") => tw(k, "w:w").filter(|v| *v >= 0.0).map(|v| v.min(crate::units::MAX_LEN_PT)),
        _ => None,
    }
}

/// `w:tcPr`; returns the props and whether the cell is a legacy `hMerge` continuation.
pub fn tcpr(pc: &PropCtx, e: &El) -> (CellProps, bool) {
    let mut c = CellProps { span: 1, ..Default::default() };
    let mut hcont = false;
    for k in e.els() {
        match k.name.as_str() {
            "w:tcW" => match k.attr("w:type") {
                None | Some("dxa") => c.width = tw(k, "w:w").filter(|v| *v > 0.0),
                Some("pct") => {
                    let w = k.attr("w:w").unwrap_or("0");
                    c.width_pct = if let Some(p) = w.strip_suffix('%') { measure(p, 1.0) } else { measure(w, 50.0) }
                        .map(|v| v.clamp(0.0, 100.0))
                        .filter(|v| *v > 0.0);
                }
                _ => {}
            },
            "w:gridSpan" => c.span = k.attr("w:val").and_then(u32_of).unwrap_or(1).clamp(1, 63),
            "w:hMerge" => hcont = k.attr("w:val") != Some("restart"),
            "w:vMerge" => c.vmerge = if k.attr("w:val") == Some("restart") { VMerge::Restart } else { VMerge::Continue },
            "w:tcBorders" => {
                c.borders = Some(pc.table_borders(k));
                c.diagonals = pc.cell_diagonals(k);
            }
            "w:shd" => {
                c.shading = pc.shd_fill(k);
                c.shading_auto = PropCtx::shd_off(k, c.shading) == Some(FillOff::Auto);
            }
            "w:noWrap" => c.no_wrap = on_off(k),
            "w:tcFitText" => c.fit_text = on_off(k),
            "w:hideMark" => c.hide_mark = on_off(k),
            "w:tcMar" => {
                let sides = margin_sides(k);
                if sides.iter().all(Option::is_some) {
                    c.margins = Some(sides.map(|side| side.unwrap_or(0.0)));
                } else {
                    c.partial_margins = Some(sides);
                }
            }
            "w:textDirection" => {
                c.text_direction = TextDirection::from_ooxml(k.attr("w:val").unwrap_or(""));
                c.text_direction_set = k.attr("w:val") == Some("lrTb");
            }
            "w:vAlign" => {
                c.valign = Some(match k.attr("w:val") {
                    Some("center") => VAlign::Center,
                    Some("bottom") => VAlign::Bottom,
                    _ => VAlign::Top,
                })
            }
            _ => {}
        }
    }
    (c, hcont)
}

/// A header/footer reference found in a `w:sectPr`: (is_footer, type, relationship id).
pub struct HfRef {
    pub footer: bool,
    pub kind: String,
    pub rid: String,
}

/// Under 2 pages per sheet or Book fold `w:pgSz` holds the half page (Word for Mac 16.113.4,
/// user-checked); the model keeps the sheet, so section `s` (read from `e`) gets it back. Word's
/// sizes carry 1-2 twips of rounding (12242 x 7921 for half a Letter sheet), so a sheet within
/// 3 twips of a named paper size snaps to it.
pub fn sheet_from_page(s: &mut SectionProps, e: &El, mode: wordcraft_doc::section::MultiplePages) {
    let Some(pg) = e.child("w:pgSz").filter(|_| mode.halves_page()) else { return };
    // `w:orient` alone says how the sheet is turned, which also says how it was cut (see
    // `MultiplePages::page_size`), so any sheet comes back as it was saved.
    let landscape = pg.attr("w:orient") == Some("landscape");
    let (w, h) = mode.sheet_size(s.page_w, s.page_h, landscape);
    let near = |a: f32, b: f32| (a - b).abs() <= 0.15;
    let (w, h) = wordcraft_geom::PAPER_SIZES
        .iter()
        .find_map(|&(_, pw, ph)| {
            if near(w, pw) && near(h, ph) {
                Some((pw, ph))
            } else if near(w, ph) && near(h, pw) {
                Some((ph, pw))
            } else {
                None
            }
        })
        .unwrap_or((w, h));
    s.page_w = w.min(crate::units::MAX_LEN_PT);
    s.page_h = h.min(crate::units::MAX_LEN_PT);
    s.landscape = landscape;
}

/// `w:sectPr` (header/footer references are returned for the caller to resolve).
/// Reads `w:sectPr` element properties (header/footer references are returned for the caller to resolve).
///
/// Parses section page size, margins, columns, line numbering (`w:lnNumType`), page numbering,
/// vertical alignment, borders, and document grid settings.
pub fn sectpr(pc: &PropCtx, e: &El) -> (SectionProps, Vec<HfRef>) {
    let mut s = SectionProps::default();
    let mut refs = Vec::new();
    for k in e.els() {
        match k.name.as_str() {
            "w:headerReference" | "w:footerReference" => {
                if let Some(rid) = k.attr("r:id") {
                    refs.push(HfRef {
                        footer: k.name == "w:footerReference",
                        kind: k.attr("w:type").unwrap_or("default").to_string(),
                        rid: rid.to_string(),
                    });
                }
            }
            "w:type" => {
                s.start = match k.attr("w:val") {
                    Some("continuous") => SectionStart::Continuous,
                    Some("evenPage") => SectionStart::EvenPage,
                    Some("oddPage") => SectionStart::OddPage,
                    Some("nextColumn") => SectionStart::NextColumn,
                    _ => SectionStart::NextPage,
                }
            }
            "w:pgSz" => {
                if let Some(w) = tw(k, "w:w").filter(|v| *v >= 36.0) {
                    s.page_w = w;
                }
                if let Some(h) = tw(k, "w:h").filter(|v| *v >= 36.0) {
                    s.page_h = h;
                }
                s.landscape = match k.attr("w:orient") {
                    Some("landscape") => true,
                    Some(_) => false,
                    None => s.page_w > s.page_h,
                };
                // The printer's paper code (§17.6.13), kept for saving.
                s.paper_code = k.attr("w:code").and_then(|v| v.trim().parse::<u32>().ok());
            }
            "w:pgMar" => {
                let m = |n: &str, d: f32| tw(k, n).map(f32::abs).unwrap_or(d).min(s.page_w.max(s.page_h));
                s.margin_top = m("w:top", s.margin_top);
                s.margin_bottom = m("w:bottom", s.margin_bottom);
                // A negative top / bottom margin doesn't make room for the header / footer (§17.6.11).
                s.top_fixed = tw(k, "w:top").is_some_and(|v| v < 0.0);
                s.bottom_fixed = tw(k, "w:bottom").is_some_and(|v| v < 0.0);
                s.margin_left = m("w:left", s.margin_left);
                s.margin_right = m("w:right", s.margin_right);
                s.header = m("w:header", s.header);
                s.footer = m("w:footer", s.footer);
                s.gutter = m("w:gutter", s.gutter);
            }
            "w:cols" => {
                let mut c = Columns { count: k.attr("w:num").and_then(u32_of).unwrap_or(1).clamp(1, 45), ..Columns::default() };
                if let Some(sp) = tw(k, "w:space") {
                    c.space = sp.max(0.0);
                }
                c.separator = k.attr("w:sep").is_some_and(|v| !matches!(v, "0" | "false" | "off"));
                let equal = k.attr("w:equalWidth").is_none_or(|v| !matches!(v, "0" | "false" | "off"));
                if !equal {
                    c.widths = k
                        .children("w:col")
                        .take(45)
                        .map(|col| (tw(col, "w:w").unwrap_or(0.0).max(0.0), tw(col, "w:space").unwrap_or(0.0).max(0.0)))
                        .collect();
                    if !c.widths.is_empty() {
                        c.count = c.widths.len() as u32;
                    }
                }
                s.columns = c;
            }
            "w:footnotePr" => s.footnote_pr = note_pr(k, true),
            // Word places endnotes by the document's `w:pos` only; a section's is ignored.
            "w:endnotePr" => s.endnote_pr = NoteProps { pos: None, ..note_pr(k, true) },
            "w:formProt" => s.form_prot = Some(on_off(k)),
            "w:titlePg" => s.title_page = on_off(k),
            "w:bidi" => s.rtl = on_off(k),
            "w:rtlGutter" => s.rtl_gutter = on_off(k),
            "w:textDirection" => {
                s.text_direction = wordcraft_doc::props::TextDirection::from_ooxml(k.attr("w:val").unwrap_or(""));
                s.text_direction_set = k.attr("w:val") == Some("lrTb");
            }
            "w:pgNumType" => {
                s.page_num_start = k.attr("w:start").and_then(u32_of);
                if let Some(f) = k.attr("w:fmt") {
                    s.page_num_format = NumFormat::from_ooxml(f);
                }
                s.chapter_style = k.attr("w:chapStyle").and_then(u32_of).filter(|v| *v <= u8::MAX as u32).map(|v| v as u8);
                s.chapter_sep = k.attr("w:chapSep").and_then(wordcraft_doc::section::ChapterSep::from_ooxml);
                s.page_num_set = s.page_num_start.is_none() && s.page_num_format == NumFormat::Decimal;
            }
            "w:paperSrc" => {
                let tray = |name| {
                    let value = k.attr(name)?.trim();
                    let digits = value.strip_prefix('+').unwrap_or(value);
                    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                    u32_of(digits).filter(|v| *v <= u16::MAX as u32).map(|v| v as u16)
                };
                s.paper_src_first = tray("w:first");
                s.paper_src_other = tray("w:other");
            }
            "w:noEndnote" => s.no_endnote = Some(on_off(k)),
            "w15:footnoteColumns" => {
                s.footnote_columns = k.attr("w:val").and_then(u32_of).filter(|v| (1..=45).contains(v));
            }
            "w:lnNumType" => {
                // Word leaves line numbering off unless `w:countBy` gives an interval above 0,
                // whatever `w:start`, `w:distance` and `w:restart` say (#6209, observed in Word;
                // the RTF-to-DOCX converter there writes the element without `w:countBy`).
                // Falling back to `LineNumbering::default()` would number every line instead.
                if let Some(count_by) = k.attr("w:countBy").and_then(u32_of).filter(|&v| v > 0) {
                    let mut l = LineNumbering { count_by: count_by.clamp(1, 100), ..LineNumbering::default() };
                    if let Some(v) = k.attr("w:start").and_then(int) {
                        l.start = (v.clamp(0, 32_767) + 1) as u32;
                    }
                    l.distance = tw(k, "w:distance").unwrap_or(0.0).max(0.0);
                    l.restart = match k.attr("w:restart") {
                        Some("newSection") => LineNumberRestart::Section,
                        Some("continuous") => LineNumberRestart::Continuous,
                        _ => LineNumberRestart::Page,
                    };
                    s.line_numbers = Some(l);
                }
            }
            "w:vAlign" => {
                s.valign = match k.attr("w:val") {
                    Some("center") => PageVAlign::Center,
                    Some("both") => PageVAlign::Justify,
                    Some("bottom") => PageVAlign::Bottom,
                    _ => PageVAlign::Top,
                }
            }
            "w:pgBorders" => {
                s.page_borders = Some(pc.text_borders(k));
                s.page_borders_from_text = k.attr("w:offsetFrom") != Some("page");
                s.page_borders_display = k.attr("w:display").map(str::to_string);
                s.page_borders_z_order = k.attr("w:zOrder").map(str::to_string);
            }
            "w:docGrid" => {
                let mut g = DocGrid::default();
                if let Some(t) = k.attr("w:type").and_then(DocGridType::from_ooxml) {
                    g.kind = t;
                }
                if let Some(p) = tw(k, "w:linePitch").filter(|v| v.is_finite() && *v > 0.0) {
                    g.line_pitch = p.min(MAX_GRID_PITCH);
                }
                if let Some(c) = k.attr("w:charSpace").and_then(int) {
                    g.char_space = c.clamp(-(MAX_CHAR_SPACE as i64), MAX_CHAR_SPACE as i64) as i32;
                }
                s.doc_grid = Some(g);
            }
            _ => {}
        }
    }
    (s, refs)
}

/// `w:footnotePr` / `w:endnotePr` (ECMA-376 §17.11): placement, number format (only kept when
/// `fmt`: the document's goes to its own setting), start and restart. A start out of range is
/// clamped; unknown values and a `bullet` format (Word numbers those notes in the kind's default
/// format) are left unset.
pub fn note_pr(e: &El, fmt: bool) -> NoteProps {
    NoteProps {
        pos: e.child_val("w:pos").and_then(NotePos::from_ooxml),
        num_fmt: if fmt { e.child_val("w:numFmt").map(NumFormat::from_ooxml).filter(|f| *f != NumFormat::Bullet) } else { None },
        num_start: e.child_val("w:numStart").and_then(int).map(|v| v.clamp(1, wordcraft_doc::section::MAX_NOTE_START as i64) as u32),
        num_restart: e.child_val("w:numRestart").and_then(NoteRestart::from_ooxml),
    }
}

/// `w:tblpPr`: a floating table's anchors, offsets or alignments and distances from text.
fn table_float(e: &El) -> TableFloat {
    use wordcraft_doc::para::{Anchor, FloatAlign};
    let pt = |n: &str| e.attr(n).and_then(|v| measure(v, 20.0)).map(|v| v.clamp(-31_680.0, 31_680.0)).unwrap_or(0.0);
    let dist = |n: &str| pt(n).clamp(0.0, 1584.0);
    let rel = |n: &str, text: Anchor| match e.attr(n) {
        Some("page") => Anchor::Page,
        Some("margin") => Anchor::Margin,
        _ => text,
    };
    let align = |n: &str| e.attr(n).and_then(FloatAlign::from_ooxml);
    let v_align = align("w:tblpYSpec");
    // [MS-OI29500] 2.1.162 c: with no `w:vertAnchor`, Word measures a vertical alignment from the
    // margin (the schema's default is `page`), so a table aligned to the bottom ends on the bottom
    // margin, in the body and in a header or footer alike. Tables placed by `w:tblpY` keep the
    // paragraph default, as does an explicit `w:vertAnchor="text"`.
    let v_default = if v_align.is_some() && e.attr("w:vertAnchor").is_none() { Anchor::Margin } else { Anchor::Paragraph };
    TableFloat {
        h_rel: rel("w:horzAnchor", Anchor::Column),
        v_rel: rel("w:vertAnchor", v_default),
        x: pt("w:tblpX"),
        y: pt("w:tblpY"),
        h_align: align("w:tblpXSpec"),
        v_align,
        dist: [dist("w:leftFromText"), dist("w:topFromText"), dist("w:rightFromText"), dist("w:bottomFromText")],
        overlap: true,
    }
}

/// `w:eastAsianLayout` (ISO/IEC 29500-1 §17.3.2.10). Attributes the schema doesn't allow (an id
/// out of `xsd:int`, an unknown bracket, an on/off that isn't one) are left unset.
fn east_asian_layout(e: &El) -> EastAsianLayout {
    let flag = |name: &str| {
        e.attr(name).and_then(|v| match v.trim() {
            "1" | "true" | "on" => Some(true),
            "0" | "false" | "off" => Some(false),
            _ => None,
        })
    };
    EastAsianLayout {
        id: e.attr("w:id").and_then(int).and_then(|v| i32::try_from(v).ok()),
        combine: flag("w:combine"),
        combine_brackets: e.attr("w:combineBrackets").and_then(|v| CombineBrackets::from_ooxml(v.trim())),
        vert: flag("w:vert"),
        vert_compress: flag("w:vertCompress"),
    }
}

#[cfg(test)]
mod list_level_tests {
    use super::{LEVEL_ONLY, PropCtx};

    #[test]
    fn level_only_properties_wrap_and_can_leave_numbering_unset() {
        for (value, expected) in [("257", Some(1)), ("-247", None), ("265", None), ("268", None), ("269", Some(8))] {
            let xml = format!(
                r#"<w:pPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:numPr><w:ilvl w:val="{value}"/></w:numPr></w:pPr>"#
            );
            let el = crate::xml::parse(xml.as_bytes()).unwrap();
            let (props, _) = PropCtx::default().ppr(&el);
            assert_eq!(props.numbering.map(|n| (n.num, n.level)), expected.map(|level| (LEVEL_ONLY, level)), "{value}");
        }
    }

    #[test]
    fn non_integer_levels_fall_back_to_zero() {
        for value in ["x", "1.5", "1e1"] {
            let xml = format!(
                r#"<w:pPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:numPr><w:ilvl w:val="{value}"/><w:numId w:val="1"/></w:numPr></w:pPr>"#
            );
            let el = crate::xml::parse(xml.as_bytes()).unwrap();
            let (props, _) = PropCtx::default().ppr(&el);
            assert_eq!(props.numbering.map(|n| n.level), Some(0), "{value}");
        }
    }
}
