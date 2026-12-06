use serde::{Deserialize, Serialize};

/// The default format suggested when saving a new document (File › Options › Save).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultSaveFormat {
    #[default]
    Docx,
    Docm,
    Odt,
    Fodt,
    Rtf,
    Xml,
    Json,
}

impl DefaultSaveFormat {
    /// Formats offered in File › Options › Save › Save files in this format.
    pub const ALL: [DefaultSaveFormat; 7] = [Self::Docx, Self::Docm, Self::Odt, Self::Fodt, Self::Rtf, Self::Xml, Self::Json];

    /// File extension (lowercase, without a leading dot).
    pub fn ext(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Docm => "docm",
            Self::Odt => "odt",
            Self::Fodt => "fodt",
            Self::Rtf => "rtf",
            Self::Xml => "xml",
            Self::Json => "json",
        }
    }

    /// Human-readable format name (English lookup key for `tl!`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Docx => "Word Document",
            Self::Docm => "Word Macro-Enabled Document",
            Self::Odt => "OpenDocument Text",
            Self::Fodt => "Flat OpenDocument Text",
            Self::Rtf => "Rich Text Format",
            Self::Xml => "Word XML Document",
            Self::Json => "WordCraft Document",
        }
    }

    /// Parse a format string (`"odt"` or `".odt"`, case-insensitive).
    pub fn from_ext(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('.');
        Self::ALL.into_iter().find(|f| f.ext().eq_ignore_ascii_case(s))
    }
}

/// Editing preferences that persist between runs (the front end saves and restores them).
/// File › Options sets most of them (`file.options`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    /// Word Count includes text boxes, footnotes and endnotes (Word's default).
    pub count_notes: bool,
    /// Mark Citation › Category… (Edit Category): table of authorities categories the user renamed,
    /// by number (1–16); a slot without an entry keeps Word's name. Per user, as in Word; the TA
    /// and TOA fields keep the number. Saved keys outside 1–16 are ignored.
    #[serde(deserialize_with = "lenient_toa_categories")]
    pub toa_categories: std::collections::BTreeMap<u32, String>,
    /// On-screen paper for pages without a document background; excluded from saved documents.
    #[serde(deserialize_with = "lenient_paper_color")]
    pub paper_color: crate::cmd::view::PaperColor,
    /// How the edges of page text are smoothed on screen (`view.textSmoothing`); excluded from
    /// saved documents.
    #[serde(deserialize_with = "lenient_text_smoothing")]
    pub text_smoothing: crate::cmd::view::TextSmoothing,
    /// Track Changes Options: what markup shows and how revisions are drawn (per user, as in
    /// Word).
    pub markup: wordcraft_layout::display::MarkupOptions,
    /// File › Print / Export: Print Markup. PDFs, prints and page images show comments in
    /// balloons beside each page and tracked changes as marked up; HTML, Markdown and text
    /// copies end with the comments (`file.printMarkup`).
    pub print_markup: bool,
    /// File › Options › Display › Print hidden text (Word's default: off). Showing hidden text on
    /// screen does not print it.
    pub print_hidden_text: bool,
    /// File › Options › Advanced › Print field codes instead of their values (off).
    pub print_field_codes: bool,
    /// File › Options › Advanced › Print pages in reverse order (off).
    pub print_reverse: bool,
    /// File › Options › Advanced › Allow fields containing tracked changes to update before
    /// printing (on): off, the before-print field update leaves fields holding a tracked
    /// insertion or deletion as they are.
    pub print_tracked_fields: bool,
    /// File › Options › Advanced › Use draft quality (off). Kept and shown; the PDF print path has
    /// no draft mode, so output is the same.
    pub print_draft: bool,
    /// File › Options › Advanced › Print in background (on). Kept and shown; printing never blocks
    /// editing either way. Not `print_background` (background colours and images).
    pub print_in_background: bool,
    /// Scale A4 pages onto Letter printer paper and Letter pages onto A4 (print jobs only).
    pub print_scale_a4_letter: bool,
    /// File › Options › Display › Update linked data before printing (off): every link to another
    /// file is updated from its source just before a print job, as Update Now does.
    pub print_update_links: bool,
    /// File › Options › Display › Print document properties (off): a print of the document is
    /// followed by the Document Properties report on its own page.
    pub print_properties: bool,
    /// File › Options › Display › Print background colors and images (off): print jobs leave out
    /// the page colour and page picture unless it is on. Ordinary PDF export always draws them.
    pub print_background: bool,
    /// File › Options › Display › Print drawings created in Word (on): off, print jobs draw nothing
    /// for shapes, text boxes, WordArt and drawing canvases (their space stays).
    pub print_drawings: bool,
    /// File › Options › Advanced › Print on front of the sheet for duplex printing (off): a manual
    /// duplex job prints the fronts in reverse order.
    pub print_duplex_front: bool,
    /// File › Options › Advanced › Print on back of the sheet for duplex printing (off): a manual
    /// duplex job prints the backs in reverse order.
    pub print_duplex_back: bool,
    /// File › Options › Advanced › Save › Always create backup copy (off).
    pub always_create_backup: bool,
    /// File › Options › Save › Keep the last AutoRecovered version if I close without saving (on):
    /// Don't Save keeps the document's recovery copy, listed in File › Recover for 4 days.
    #[serde(rename = "keepLastAutoRecovered")]
    pub keep_last_autorecovered: bool,
    /// File › Options › Advanced › Show text wrapped within the document window (off): Draft and
    /// Outline wrap to the window instead of each section's margins.
    pub wrap_to_window: bool,
    /// File › Options › Advanced › Cut, copy, and paste › Use smart cut and paste (on).
    pub smart_cut_paste: bool,
    /// File › Options › Advanced › Cut, copy, and paste › Pasting within the same document: what
    /// a plain Paste does with a copy from the document it lands in (Keep Source Formatting).
    #[serde(deserialize_with = "lenient_paste_default")]
    pub paste_within: PasteDefault,
    /// Pasting between documents: a copy from another open document (Keep Source Formatting).
    #[serde(deserialize_with = "lenient_paste_default")]
    pub paste_between: PasteDefault,
    /// Pasting from other programs: whatever another program put on the clipboard (Keep Source
    /// Formatting).
    #[serde(deserialize_with = "lenient_paste_default")]
    pub paste_other: PasteDefault,
    /// Its Settings › Adjust sentence and word spacing automatically (on): with both on,
    /// deleting, cutting or pasting a word fixes the spaces around it.
    pub paste_adjust_word_spacing: bool,
    /// File › Options › Advanced › General › Confirm file format conversion on open (off): the
    /// app asks for a plain-text file's encoding (File Conversion) before opening it.
    pub confirm_conversions: bool,
    /// Language › Detect language automatically (per user, as in Word).
    pub detect_language: bool,
    /// Set Proofing Language › Set As Default: overrides the interface language for future
    /// blank documents and plain text. Older preferences keep following the interface.
    #[serde(deserialize_with = "lenient_default_language")]
    pub default_language: Option<String>,
    /// Typing over a selection replaces it; off, the typed text goes in front of it.
    pub typing_replaces_selection: bool,
    /// Plain Insert pastes through the clipboard command (off by default).
    pub insert_key_paste: bool,
    /// File › Options › Advanced › Prompt to update style (off by default): reapplying a paragraph
    /// style to reformatted paragraphs asks whether to update the style or reapply it.
    pub prompt_update_style: bool,
    /// The Insert key switches overtype on and off.
    pub insert_key_overtype: bool,
    /// File › Options › Advanced › When selecting, automatically select entire word (on, as in
    /// Word): a plain mouse drag from one word into another selects whole words.
    pub auto_word_selection: bool,
    /// File › Options › Advanced › Use smart paragraph selection (on, as in Word): a drag over a
    /// whole paragraph's text takes its paragraph mark too.
    pub smart_paragraph_selection: bool,
    /// File › Options › Advanced › Use smart cursoring (on, as in Word): after scrolling the caret
    /// out of view, a plain arrow key puts it on the page in view instead of scrolling back.
    pub smart_cursoring: bool,
    /// File › Options › Advanced › Use Normal style for bulleted or numbered lists (off, as in
    /// Word): on, Bullets and Numbering keep a Normal paragraph's style instead of
    /// switching it to List Paragraph.
    pub normal_style_for_lists: bool,
    /// Overtype: typed characters replace the ones after the caret.
    pub overtype: bool,
    /// The unit rulers and dialogs show lengths in, when the user chose one (File › Options ›
    /// Advanced › Measurement units); `None` follows the region ([`Session::units`]). Saved under
    /// a new key; an older `units` value other than inches (the old default) carries over on load.
    #[serde(rename = "measurementUnits")]
    pub units: Option<wordcraft_geom::Unit>,
    /// The region the user chose for new documents, units and the decimal separator (a locale
    /// tag like `pl-PL`, File › Options › Advanced › Region); `None` follows the system.
    pub region: Option<String>,
    /// A folder searched for Hunspell dictionaries before the system locations (File › Options ›
    /// Language, #1063): an app started from Finder or the Dock doesn't see
    /// `WORDCRAFT_DICTIONARIES`. `None` means no configured folder.
    pub dictionaries_folder: Option<String>,
    /// A custom dictionary file (.dic or plain text) used for custom words (File › Options › Proofing, #5840).
    /// `None`: the default `custom-dictionary.txt` in the settings folder.
    pub custom_dictionary: Option<String>,
    /// The user templates folder File › New lists personal templates from and Save as Word
    /// Template starts in (File › Options › Advanced › File locations, #2852). `None`: the app's
    /// own `Templates` folder in its settings folder.
    pub user_templates_folder: Option<String>,
    /// The user's postal address (File › Options › Advanced › General › Mailing address), lines
    /// separated by `\n`; USERADDRESS shows it. Empty by default.
    pub mailing_address: String,
    /// Formatting marks shown even while Show/Hide ¶ is off.
    pub marks: wordcraft_layout::display::FormattingMarks,
    /// File › Options › Advanced › Show bookmarks: grey brackets round each bookmark on screen
    /// (off, as in Word; prints and PDFs never show them).
    pub show_bookmarks: bool,
    /// Mark grammar errors as you type (with Check spelling as you type on).
    pub mark_grammar: bool,
    /// Check spelling as you type (File › Options › Proofing). The live value is
    /// `ViewState::proofing`; this is the copy that is saved and restored (#1792).
    pub check_spelling: bool,
    /// Show readability statistics after a spelling check (File › Options › Proofing).
    pub show_readability: bool,
    /// Read Mode's Page Color. The live value is `ViewState::read_page_color`.
    #[serde(deserialize_with = "lenient_read_page_color")]
    pub read_page_color: crate::cmd::view::ReadPageColor,
    pub ignore_uppercase: bool,
    pub ignore_numbers: bool,
    pub ignore_internet: bool,
    /// Grammar's Space between sentences (#5648). A damaged saved value reads as one space.
    #[serde(deserialize_with = "lenient_sentence_spaces")]
    pub sentence_spaces: wordcraft_layout::SentenceSpaces,
    /// AutoCorrect Options: replacements, capitalization and AutoFormat As You Type (per user, as
    /// in Word). A damaged saved value reads as the defaults.
    #[serde(deserialize_with = "crate::cmd::tools::lenient_autocorrect")]
    pub autocorrect: crate::cmd::tools::AutoCorrectPrefs,
    /// The Clipboard pane's Options (`edit.clipboardOptions`).
    pub clipboard: ClipboardPrefs,
    /// What the Insert Table dialog opens with (Remember dimensions for new tables).
    #[serde(deserialize_with = "lenient_insert_table")]
    pub insert_table: InsertTablePrefs,
    /// File › Options › Advanced › Display › Style area pane width in Draft and Outline views, in
    /// points (0: no style area, Word's default). An application setting, never saved in documents.
    #[serde(deserialize_with = "lenient_style_area_width")]
    pub style_area_width: f32,
    /// File › Options › Advanced › Font Substitution: the font each missing font is shown and
    /// printed in on this computer, in every document (`font.setSubstitute`). The documents keep
    /// naming the missing fonts.
    #[serde(deserialize_with = "lenient_font_substitutes")]
    pub font_substitutes: wordcraft_layout::FontSubstitutes,
    /// Default file format suggested when saving a new document (File › Options › Save).
    #[serde(deserialize_with = "lenient_default_save_format")]
    pub default_save_format: DefaultSaveFormat,
}

/// Widest style area, in points (22 in).
pub const MAX_STYLE_AREA_WIDTH: f32 = 1584.0;

/// Insert Table's remembered size and AutoFit behavior (`insert.table` with `remember`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct InsertTablePrefs {
    pub rows: u32,
    pub cols: u32,
    /// `fixed`, `contents` or `window`.
    pub autofit: String,
    /// Fixed column width in points; 0 is Auto.
    pub col_width: f32,
    /// Remember dimensions for new tables is on.
    pub remember: bool,
}

impl Default for InsertTablePrefs {
    fn default() -> Self {
        InsertTablePrefs { rows: 2, cols: 5, autofit: "fixed".into(), col_width: 0.0, remember: false }
    }
}

/// The Clipboard pane's Options (Home › Clipboard › Clipboard Pane › Options), as in Word.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClipboardPrefs {
    /// Open the pane when a copy or cut makes it hold a second item.
    pub show_automatically: bool,
    /// Open the pane when the same selection is copied twice in a row.
    pub show_on_copy_twice: bool,
    /// Collect copies and cuts while the pane is hidden.
    pub collect_without_showing: bool,
    /// Report "Item N of 24" when a copy or cut is collected.
    pub show_status: bool,
}

impl Default for ClipboardPrefs {
    fn default() -> Self {
        ClipboardPrefs { show_automatically: false, show_on_copy_twice: false, collect_without_showing: true, show_status: true }
    }
}

impl Default for Prefs {
    /// Default preference values.
    fn default() -> Self {
        Prefs {
            paper_color: Default::default(),
            text_smoothing: Default::default(),
            count_notes: true,
            toa_categories: Default::default(),
            markup: Default::default(),
            print_markup: false,
            print_hidden_text: false,
            print_field_codes: false,
            print_reverse: false,
            print_tracked_fields: true,
            print_draft: false,
            print_in_background: true,
            print_scale_a4_letter: true,
            print_update_links: false,
            print_properties: false,
            print_background: false,
            print_drawings: true,
            print_duplex_front: false,
            print_duplex_back: false,
            always_create_backup: false,
            keep_last_autorecovered: true,
            wrap_to_window: false,
            smart_cut_paste: true,
            paste_within: PasteDefault::KeepSource,
            paste_between: PasteDefault::KeepSource,
            paste_other: PasteDefault::KeepSource,
            paste_adjust_word_spacing: true,
            confirm_conversions: false,
            typing_replaces_selection: true,
            insert_key_paste: false,
            prompt_update_style: false,
            insert_key_overtype: false,
            auto_word_selection: true,
            smart_paragraph_selection: true,
            smart_cursoring: true,
            normal_style_for_lists: false,
            overtype: false,
            units: Default::default(),
            region: None,
            dictionaries_folder: None,
            custom_dictionary: None,
            user_templates_folder: None,
            mailing_address: String::new(),
            marks: Default::default(),
            show_bookmarks: false,
            mark_grammar: true,
            check_spelling: true,
            show_readability: false,
            read_page_color: Default::default(),
            ignore_uppercase: true,
            ignore_numbers: true,
            ignore_internet: true,
            sentence_spaces: Default::default(),
            detect_language: true,
            default_language: None,
            autocorrect: Default::default(),
            clipboard: Default::default(),
            insert_table: Default::default(),
            style_area_width: 0.0,
            font_substitutes: Default::default(),
            default_save_format: DefaultSaveFormat::default(),
        }
    }
}

impl Prefs {
    /// What the spelling check skips.
    pub fn spelling(&self) -> wordcraft_proof::Options {
        wordcraft_proof::Options {
            ignore_uppercase: self.ignore_uppercase,
            ignore_numbers: self.ignore_numbers,
            ignore_internet: self.ignore_internet,
        }
    }
}

/// Read saved font substitutes ([`Prefs::font_substitutes`]) leniently: pairs that aren't two
/// strings are skipped, and anything else reads as none, without discarding the other
/// preferences.
fn lenient_font_substitutes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<wordcraft_layout::FontSubstitutes, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let pairs = value.as_array().into_iter().flatten().filter_map(|p| match p.as_array().map(Vec::as_slice) {
        Some([font, family]) => Some((font.as_str()?.to_string(), family.as_str()?.to_string())),
        _ => None,
    });
    Ok(wordcraft_layout::FontSubstitutes::from_pairs(pairs))
}

/// What a plain Paste does with the clipboard (File › Options › Advanced › Cut, copy, and paste).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteDefault {
    /// Keep Source Formatting: the pasted text keeps the formatting it carries.
    #[default]
    KeepSource,
    /// Merge Formatting: it takes the destination's formatting, keeping its emphasis.
    Merge,
    /// Keep Text Only: plain text, formatted like the text where it lands.
    TextOnly,
}

impl PasteDefault {
    /// Every choice, in the order the Options page lists them.
    pub const ALL: [PasteDefault; 3] = [PasteDefault::KeepSource, PasteDefault::Merge, PasteDefault::TextOnly];

    /// Its `file.options` value.
    pub fn code(self) -> &'static str {
        match self {
            PasteDefault::KeepSource => "keepSource",
            PasteDefault::Merge => "merge",
            PasteDefault::TextOnly => "textOnly",
        }
    }

    pub fn from_code(code: &str) -> Option<PasteDefault> {
        PasteDefault::ALL.into_iter().find(|d| d.code() == code)
    }
}

/// A damaged saved paste choice loads as Keep Source Formatting without discarding the others.
fn lenient_paste_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<PasteDefault, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_str().and_then(PasteDefault::from_code).unwrap_or_default())
}

/// Read a saved Space between sentences, one space when it isn't one of the choices.
fn lenient_sentence_spaces<'de, D: serde::Deserializer<'de>>(d: D) -> Result<wordcraft_layout::SentenceSpaces, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Ignore malformed saved language tags without discarding the other preferences.
fn lenient_default_language<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_str().and_then(wordcraft_proof::lang::normalize_tag))
}

/// Read saved category names ([`Prefs::toa_categories`]) leniently: entries whose key isn't a
/// category number 1–16 or whose name isn't a non-empty string are skipped.
fn lenient_toa_categories<'de, D: serde::Deserializer<'de>>(d: D) -> Result<std::collections::BTreeMap<u32, String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let Some(map) = value.as_object() else { return Ok(Default::default()) };
    Ok(map
        .iter()
        .filter_map(|(k, v)| {
            let n = k.trim().parse::<u32>().ok().filter(|n| (1..=16).contains(n))?;
            let name = v.as_str().filter(|s| !s.trim().is_empty())?;
            Some((n, name.to_string()))
        })
        .collect())
}

fn lenient_paper_color<'de, D: serde::Deserializer<'de>>(d: D) -> Result<crate::cmd::view::PaperColor, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Ignore an invalid saved text smoothing without discarding other preferences.
fn lenient_text_smoothing<'de, D: serde::Deserializer<'de>>(d: D) -> Result<crate::cmd::view::TextSmoothing, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Ignore an invalid saved Page Color without discarding other preferences.
fn lenient_read_page_color<'de, D: serde::Deserializer<'de>>(d: D) -> Result<crate::cmd::view::ReadPageColor, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Ignore an unknown saved default save format without discarding other preferences.
fn lenient_default_save_format<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DefaultSaveFormat, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_str().and_then(DefaultSaveFormat::from_ext).unwrap_or_default())
}

/// Ignore a damaged remembered Insert Table size without discarding other preferences.
fn lenient_insert_table<'de, D: serde::Deserializer<'de>>(d: D) -> Result<InsertTablePrefs, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// A damaged or out-of-range saved style area width loads as no style area.
fn lenient_style_area_width<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_f64().map(|w| w as f32).filter(|w| w.is_finite() && (0.0..=MAX_STYLE_AREA_WIDTH).contains(w)).unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::{DefaultSaveFormat, Prefs};
    use crate::cmd::view::ReadPageColor;

    #[test]
    fn default_save_format_loads_from_old_and_damaged_prefs() {
        let old: Prefs = serde_json::from_str(r#"{"checkSpelling":false}"#).unwrap();
        assert_eq!(old.default_save_format, DefaultSaveFormat::Docx);
        for bad in [r#"{"defaultSaveFormat":"unknown"}"#, r#"{"defaultSaveFormat":42}"#] {
            let prefs: Prefs = serde_json::from_str(bad).unwrap();
            assert_eq!(prefs.default_save_format, DefaultSaveFormat::Docx);
        }
        let saved: Prefs = serde_json::from_str(r#"{"defaultSaveFormat":"odt"}"#).unwrap();
        assert_eq!(saved.default_save_format, DefaultSaveFormat::Odt);
        assert_eq!(serde_json::to_value(saved).unwrap()["defaultSaveFormat"], "odt");
    }

    #[test]
    fn read_page_color_loads_from_old_and_damaged_prefs() {
        let old: Prefs = serde_json::from_str(r#"{"checkSpelling":false}"#).unwrap();
        assert_eq!(old.read_page_color, ReadPageColor::None);
        assert!(!old.check_spelling);
        for bad in [r#"{"readPageColor":"unknown","checkSpelling":false}"#, r#"{"readPageColor":42,"checkSpelling":false}"#] {
            let prefs: Prefs = serde_json::from_str(bad).unwrap();
            assert_eq!(prefs.read_page_color, ReadPageColor::None);
            assert!(!prefs.check_spelling);
        }
        let saved: Prefs = serde_json::from_str(r#"{"readPageColor":"sepia"}"#).unwrap();
        assert_eq!(saved.read_page_color, ReadPageColor::Sepia);
        assert_eq!(serde_json::to_value(saved).unwrap()["readPageColor"], "sepia");
    }

    #[test]
    fn toa_categories_skip_bad_saved_entries() {
        let prefs: Prefs =
            serde_json::from_str(r#"{"toaCategories":{"0":"Zero","17":"Big","x":"X","2":"Codes","3":7,"4":" "},"checkSpelling":false}"#).unwrap();
        assert_eq!(prefs.toa_categories.into_iter().collect::<Vec<_>>(), vec![(2, "Codes".to_string())]);
        assert!(!prefs.check_spelling);
        let damaged: Prefs = serde_json::from_str(r#"{"toaCategories":"Cases","checkSpelling":false}"#).unwrap();
        assert!(damaged.toa_categories.is_empty() && !damaged.check_spelling);
    }
}
