use super::fill::Gradient;
use super::pattern::PagePattern;
use super::{Deserialize, Rgb, Serialize, math, section, styles};

/// A bibliography source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Source {
    /// Unique tag cited by CITATION fields.
    pub tag: String,
    /// book, bookSection, article (journal), periodical, conference, report, website, film, other
    pub kind: String,
    /// "Last, First; Last, First"
    pub author: String,
    /// A corporate author ("World Health Organization"): written as it is, never split into
    /// names, and in place of `author` when set (Create Source › Corporate Author, `b:Corporate`,
    /// #4848).
    pub corporate: String,
    pub title: String,
    pub year: String,
    pub publisher: String,
    pub city: String,
    pub journal: String,
    pub volume: String,
    pub pages: String,
    pub url: String,
    /// More bibliography fields (Create Source › Show All Bibliography Fields).
    pub editor: String,
    pub edition: String,
    pub issue: String,
    pub month: String,
    pub day: String,
    /// Date accessed (websites).
    pub accessed: String,
    pub doi: String,
}

/// A document variable (`w:docVar`, ECMA-376 Part 1 §17.15.1.31; RTF `{\\*\\docvar {name}{value}}`):
/// a named string macros and add-ins set and a `DOCVARIABLE name` field prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct DocVar {
    pub name: String,
    pub value: String,
}

/// A custom document property (File › Info › Properties › Custom). Citation managers keep
/// their per-document preferences here (Zotero: `ZOTERO_PREF_1`, `ZOTERO_PREF_2`…).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomProp {
    pub name: String,
    /// OOXML variant type: `lpwstr`, `i4`, `r8`, `bool`, `filetime`…, or `raw` when `value` is
    /// the property's XML content kept verbatim (vectors, blobs).
    pub kind: String,
    pub value: String,
    /// Bookmark associated with this property (`linkTarget`), retained without evaluating it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_target: Option<String>,
    /// Declared in an ODF document as a user field (§7.4.7 `text:user-field-decl`) rather than
    /// a document property: written back as one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub odf_user_field: bool,
}

/// An HTML div from the web settings (`w:div`, ECMA-376 §17.15.2.8), as documents saved from
/// HTML carry them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct WebDiv {
    /// `w:id`, which `w:divId` refers to.
    pub id: String,
    /// `w:bodyDiv`: the div stands for the HTML body.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub body_div: bool,
    /// `w:marLeft`, `w:marRight`, `w:marTop`, `w:marBottom`, points.
    pub mar_left: f32,
    pub mar_right: f32,
    pub mar_top: f32,
    pub mar_bottom: f32,
    /// `w:divBdr`, kept for saving; not drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<crate::props::Borders>,
    /// Divs nested in this one (`w:divsChild`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<WebDiv>,
}

/// The deepest div nesting kept and searched.
pub const MAX_DIV_DEPTH: usize = 32;

/// The (left, right) margins, points, that the div `id` and the divs it is nested in add to the
/// indents of what names it; `None` when no div has that id.
pub fn div_margins(divs: &[WebDiv], id: &str) -> Option<(f32, f32)> {
    fn find(divs: &[WebDiv], id: &str, depth: usize) -> Option<(f32, f32)> {
        if depth > MAX_DIV_DEPTH {
            return None;
        }
        divs.iter().find_map(|d| {
            let own = (d.mar_left, d.mar_right);
            if d.id == id { Some(own) } else { find(&d.children, id, depth + 1).map(|(l, r)| (l + own.0, r + own.1)) }
        })
    }
    find(divs, id.trim(), 0).filter(|(l, r)| l.is_finite() && r.is_finite())
}

/// `Document::passthrough` key for the extended properties (`docProps/app.xml`) the model doesn't
/// hold but a save keeps ([`APP_KEPT_PROPS`]): UTF-8 `name\tvalue` lines. Shared by the DOCX and
/// RTF code. Not a package part: WordCraft's own bookkeeping.
pub const APP_KEPT: &str = "wordcraft:app.kept";
/// The `docProps/app.xml` properties carried over from the file, the total editing time
/// (`TotalTime`, which EDITTIME shows) among them. Counts (pages, lines, characters) and the
/// producing application's version are not: they describe the file Word saved, not the one
/// WordCraft writes.
pub const APP_KEPT_PROPS: &[&str] =
    &["Template", "Manager", "Company", "TotalTime", "HyperlinkBase", "ScaleCrop", "LinksUpToDate", "SharedDoc", "HyperlinksChanged"];

/// A total editing time in whole minutes (`TotalTime`, ECMA-376 Part 1 §22.2.2.27; RTF `\edmins`)
/// as the kept properties hold it: an unsigned decimal integer, ASCII digits only once trimmed.
/// `None` for an empty, negative or otherwise invalid value (Office allows no negative time).
pub fn total_editing_minutes(value: &str) -> Option<u32> {
    let v = value.trim();
    if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    v.parse().ok()
}

/// Document properties (File › Info).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct CoreProps {
    pub title: String,
    pub subject: String,
    pub creator: String,
    pub keywords: String,
    pub description: String,
    pub category: String,
    pub last_modified_by: String,
    pub created: String,
    pub modified: String,
    pub revision: u32,
    /// Status (`cp:contentStatus`), e.g. `Final` once the document is marked as final.
    pub content_status: String,
    /// Last printed (`cp:lastPrinted`), a W3CDTF date; kept as read.
    pub last_printed: String,
    /// `dc:language`, kept as read.
    pub language: String,
    /// `cp:version`, kept as read.
    pub version: String,
    /// `dc:identifier`, kept as read.
    pub identifier: String,
    /// `cp:contentType`, kept as read.
    pub content_type: String,
    /// Whether the file carried each of Title, Subject, Author, Keywords and Comments: Word's
    /// DOCPROPERTY shows an error for one the file has no element for, and nothing for an empty
    /// one. Only the DOCX reader sets it; left out of JSON while nothing is known.
    #[serde(skip_serializing_if = "SummaryInFile::is_unknown")]
    pub in_file: SummaryInFile,
}

/// What the file had for a summary property ([`CoreProps::in_file`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InFile {
    /// Not read from a file that says (a new document, or a format not measured).
    #[default]
    Unknown,
    /// The file has no element for the property.
    Missing,
    /// The file has the element, maybe empty, or the property was set since.
    Present,
}

/// [`InFile`] for each of the five summary properties a DOCPROPERTY field can find missing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SummaryInFile {
    pub title: InFile,
    pub subject: InFile,
    pub creator: InFile,
    pub keywords: InFile,
    pub description: InFile,
}

impl SummaryInFile {
    /// All five [`InFile::Unknown`] (what serialization leaves out).
    pub fn is_unknown(&self) -> bool {
        *self == Self::default()
    }

    /// The same state for all five.
    pub fn all(state: InFile) -> Self {
        Self { title: state, subject: state, creator: state, keywords: state, description: state }
    }
}

/// The Styles pane's options (Style Pane Options…), as the settings part keeps them
/// (`w:stylePaneFormatFilter`, ECMA-376 Part 1 §17.15.1.85; `w:stylePaneSortMethod`, §17.15.1.86).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StylePaneOptions {
    /// The format filter's 16 bits, as read (`w:val`, 4 hex digits). Only the `PANE_*` bits are
    /// interpreted; every other bit is written back unchanged.
    pub filter: u16,
    /// The file wrote the Word 2010 attribute form (`w:allStyles="1"` …) next to `w:val`.
    pub filter_attrs: bool,
    /// `None` when the file had no `w:stylePaneSortMethod`.
    pub sort: Option<StylePaneSort>,
}

/// Format filter bit: all styles (`w:allStyles`).
pub const PANE_ALL_STYLES: u16 = 0x0001;
/// Format filter bit: styles in use (`w:stylesInUse`).
pub const PANE_IN_USE: u16 = 0x0008;

/// How the Styles pane sorts its list (ST_StyleSort, ECMA-376 Part 1 §17.18.86).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StylePaneSort {
    Name,
    Priority,
    Default,
    Font,
    BasedOn,
    Type,
}

impl StylePaneSort {
    /// Every value, in ST_StyleSort's numeric order (`0000`…`0005`).
    pub const ALL: [StylePaneSort; 6] = [Self::Name, Self::Priority, Self::Default, Self::Font, Self::BasedOn, Self::Type];

    /// The value's number (transitional files write it as 4 hex digits).
    pub fn code(self) -> u16 {
        match self {
            Self::Name => 0,
            Self::Priority => 1,
            Self::Default => 2,
            Self::Font => 3,
            Self::BasedOn => 4,
            Self::Type => 5,
        }
    }

    /// The strict schema's name for the value.
    pub fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Priority => "priority",
            Self::Default => "default",
            Self::Font => "font",
            Self::BasedOn => "basedOn",
            Self::Type => "type",
        }
    }

    /// A `w:val` as either form writes it (`0003` or `font`); `None` when unknown.
    pub fn parse(v: &str) -> Option<Self> {
        let v = v.trim();
        if let Some(s) = Self::ALL.into_iter().find(|s| s.name() == v) {
            return Some(s);
        }
        if v.is_empty() || v.len() > 4 {
            return None;
        }
        let n = u16::from_str_radix(v, 16).ok()?;
        Self::ALL.into_iter().find(|s| s.code() == n)
    }
}

/// Read-only recommended and Password to modify (`w:writeProtection`, ECMA-376 Part 1
/// §17.15.1.93). Not encryption and not an editing restriction: a document opened read-only can
/// be edited, but Save can't overwrite its file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct WriteProtection {
    /// `w:recommended="1"`: Word asks whether to open the document read-only.
    pub recommended: bool,
    /// The password to modify's hash, as the element's attributes (`w:algorithmName`,
    /// `w:hashValue`, `w:saltValue`, `w:spinCount`, or the older `w:cryptAlgorithmSid`,
    /// `w:hash`, `w:salt`…). Empty: no password.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hash: Vec<(String, String)>,
}

impl WriteProtection {
    /// Whether the element says anything: a recommendation or a password.
    pub fn is_empty(&self) -> bool {
        !self.recommended && self.hash.is_empty()
    }
}

/// The document's line-breaking rules for Japanese and Chinese (Asian Typography › First and last
/// characters).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct KinsokuSettings {
    /// Japanese text uses the strict set, which also keeps the small kana and the prolonged sound
    /// mark off a line start (`w:strictFirstAndLastChars`, ECMA-376 §17.15.1.82). It wins over a
    /// custom Japanese list.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strict: bool,
    /// The document's own lists, one entry per language, in file order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub custom: Vec<KinsokuCustom>,
}

impl KinsokuSettings {
    /// Whether this is Word's default: standard sets, no custom lists.
    pub fn is_default(&self) -> bool {
        !self.strict && self.custom.is_empty()
    }

    /// The custom lists for `lang` (compared ignoring ASCII case), if the document has them.
    pub fn custom_for(&self, lang: &str) -> Option<&KinsokuCustom> {
        self.custom.iter().find(|c| c.lang.eq_ignore_ascii_case(lang))
    }
}

/// The most characters a custom kinsoku list keeps (Word's lists are far shorter).
pub const MAX_KINSOKU_CHARS: usize = 1024;

/// A language's own kinsoku lists (`w:noLineBreaksBefore`, §17.15.1.59, and `w:noLineBreaksAfter`,
/// §17.15.1.58). They replace the default sets for that language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct KinsokuCustom {
    /// The language tag (`w:lang`), e.g. `ja-JP`.
    pub lang: String,
    /// Characters a line may not start with (`w:noLineBreaksBefore` `w:val`); `None` when the
    /// element is absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_start: Option<String>,
    /// Characters a line may not end with (`w:noLineBreaksAfter` `w:val`); `None` when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_end: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub track_changes: bool,
    /// Record a tracked cut and paste of a sentence or paragraph as a move (Track moves); off
    /// when the file has `w:doNotTrackMoves` (ECMA-376 §17.15.1.29), and then it is an
    /// ordinary deletion and insertion.
    pub track_moves: bool,
    /// Record formatting changes as revisions while tracking (Track formatting); off when the
    /// file has `w:doNotTrackFormatting` (ECMA-376 §17.15.1.28), and then formatting is applied
    /// without a revision.
    pub track_formatting: bool,
    /// Default tab stop interval, points.
    pub default_tab: f32,
    /// The Click and Type style (`w:clickAndTypeStyle`, ECMA-376 Part 1 §17.15.1.18): the
    /// paragraph style id Click and Type gives the paragraphs it adds. `None`: the document's
    /// default paragraph style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click_and_type_style: Option<String>,
    pub even_odd_headers: bool,
    pub mirror_margins: bool,
    /// Two pages share one sheet, its long side halved (`w:printTwoOnOne`).
    pub two_per_sheet: bool,
    /// Japanese/Chinese line-start and line-end rules (Asian Typography): strict Japanese, or the
    /// document's own character lists.
    #[serde(skip_serializing_if = "KinsokuSettings::is_default")]
    pub kinsoku: KinsokuSettings,
    /// Pages are printed as a booklet, folded in the middle of the sheet (`w:bookFoldPrinting`).
    pub book_fold: bool,
    /// Book fold printed right to left (`w:bookFoldRevPrinting`).
    pub book_fold_reverse: bool,
    /// Sheets per booklet (`w:bookFoldPrintingSheets`); 0 = all in one booklet.
    pub book_fold_sheets: u16,
    /// Gutter position Top (`w:gutterAtTop`, ECMA-376 Part 1 §17.15.1.49): every section's gutter
    /// widens its top margin instead of the left (or right) one, on every page, mirror margins
    /// and `w:rtlGutter` notwithstanding.
    pub gutter_at_top: bool,
    /// Page borders measured from the text leave the header out (`w:bordersDoNotSurroundHeader`,
    /// ECMA-376 Part 1 §17.15.1.16; Page Border › Options › Surround header off). Off: the top
    /// border goes round the header.
    pub borders_do_not_surround_header: bool,
    /// Page borders measured from the text leave the footer out (`w:bordersDoNotSurroundFooter`,
    /// §17.15.1.17).
    pub borders_do_not_surround_footer: bool,
    /// Print only the data from a form (`w:printFormsData`, File › Options › Advanced): printing
    /// puts only what was filled into the legacy form fields on the paper, where the full page
    /// has it (for pre-printed forms). PDF export is unaffected.
    pub print_forms_data: bool,
    /// Print PostScript over text (`w:printPostScriptOverText`, ECMA-376 Part 1 §17.15.1.63; File ›
    /// Options › Advanced). Read, saved and shown; like Word, printing does not act on it.
    pub print_postscript_over_text: bool,
    /// Embed fonts in the file (`w:embedTrueTypeFonts`, ECMA-376 Part 1 §17.8.3.8; File › Options ›
    /// Save): a .docx save writes the installed TrueType fonts the document uses into the package.
    pub embed_true_type_fonts: bool,
    /// Embed only the characters used in the document (`w:saveSubsetFonts`, §17.8.3.16). Saved
    /// and read back; WordCraft embeds whole font files either way.
    pub save_subset_fonts: bool,
    /// Embed common system fonts too (`w:embedSystemFonts`, §17.8.3.7): the cleared "Do not embed
    /// common system fonts" box.
    pub embed_system_fonts: bool,
    /// Form Field Shading turned off (`w:doNotShadeFormData`, ECMA-376 Part 1 §17.15.1.42; RTF
    /// `\formshade` is its opposite). Preserved on open/save. While it is off the editor draws legacy
    /// form fields on grey (screen only; print and PDF never show the shading).
    pub do_not_shade_form_data: bool,
    pub auto_hyphenation: bool,
    /// Hyphenation zone (`w:hyphenationZone`), points: a line is hyphenated only when breaking
    /// it at a word boundary would leave more than this empty at its end.
    pub hyphenation_zone: f32,
    /// Words in capitals may be hyphenated (`w:doNotHyphenateCaps` turns it off).
    pub hyphenate_caps: bool,
    /// Most consecutive lines that may end with a hyphen (`w:consecutiveHyphenLimit`); 0 = no limit.
    pub consecutive_hyphen_limit: u32,
    pub page_color: Option<Rgb>,
    /// Picture or texture page background (Design › Page Color › Fill Effects), drawn over the colour.
    pub page_picture: Option<PagePicture>,
    /// Gradient page background (Fill Effects › Gradient). `page_color` then holds its first
    /// stop, the colour older readers show.
    pub page_gradient: Option<Gradient>,
    /// Pattern page background (Fill Effects › Pattern). `page_color` then holds its back colour.
    pub page_pattern: Option<PagePattern>,
    pub watermark: Option<Watermark>,
    /// Theme fonts (major = headings, minor = body).
    pub major_font: String,
    pub minor_font: String,
    /// Theme colours: dk1 lt1 dk2 lt2 accent1..6 hlink folHlink.
    pub theme_colors: Vec<Rgb>,
    pub theme_name: String,
    pub footnote_format: section::NumFormat,
    pub endnote_format: section::NumFormat,
    /// The document's footnote and endnote placement, start and restart (`w:footnotePr` /
    /// `w:endnotePr` in the settings); sections may override them.
    #[serde(skip_serializing_if = "section::NoteProps::is_empty")]
    pub footnote_pr: section::NoteProps,
    #[serde(skip_serializing_if = "section::NoteProps::is_empty")]
    pub endnote_pr: section::NoteProps,
    /// A DOCX file's document-level footnote placement (`w:footnotePr/w:pos` in settings.xml).
    /// Word places a DOCX file's footnotes by each section's setting only, so this one has no
    /// effect; it is kept to be written back as read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docx_footnote_pos: Option<section::NotePos>,
    /// Restrict Editing, when enforced: `readOnly`, `comments`, `trackedChanges`, `forms`, or
    /// `none` when only formatting is restricted (`w:documentProtection w:edit`).
    pub protection: Option<String>,
    /// Restrict Editing limits formatting to the styles that aren't locked, and forbids direct
    /// formatting (`w:formatting="1"`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub protect_formatting: bool,
    /// `w:autoFormatOverride`: retained without changing AutoFormat behaviour.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto_format_override: bool,
    /// `w:styleLockTheme`: block theme switching while formatting protection is enforced.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub style_lock_theme: bool,
    /// `w:styleLockQFSet`: block style set switching while formatting protection is enforced.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub style_lock_qf_set: bool,
    /// The protection password's hash, as the file's `w:documentProtection` attributes
    /// (`w:algorithmName`, `w:hashValue`, `w:saltValue`, `w:spinCount`, or the older
    /// `w:cryptAlgorithmSid`, `w:hash`, `w:salt`…). Empty: no password.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub protect_hash: Vec<(String, String)>,
    /// Read-only recommended and Password to modify (`w:writeProtection`, §17.15.1.93).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_protection: Option<WriteProtection>,
    /// Word compatibility mode the document is laid out in (`compatibilityMode`): 15 for Word
    /// 2013 and later, which places a table's border at the margin rather than its text and lets
    /// justified lines shrink their spaces to fit more text.
    pub compat_mode: u32,
    /// Fonts the document's font table classes as roman (serif, `w:family w:val="roman"`): Word
    /// draws one that isn't installed in a serif face.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roman_fonts: Vec<String>,
    /// Fonts (lowercase names) the document's font table marks as symbol fonts: PANOSE family
    /// kind 5 (pictorial), or the symbol character set with a PANOSE ([`is_symbol_class_font`]).
    /// Word lays out a run in one that isn't installed with Symbol.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbol_class_fonts: Vec<String>,
    /// HTML divs (`w:divs` in the web settings part, ECMA-376 §17.15.2.8): paragraphs and table
    /// rows name one with `div_id`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub web_divs: Vec<WebDiv>,
    /// RTF document compatibility words the RTF reader keeps but does not model (`\nobrkwrptbl`,
    /// `\splytwnine`...), in file order, each without its backslash and with its numeric parameter if
    /// it had one (`"lytcalctblwd"`, `"nojkernpunct0"`). Written back as they came by the RTF writer;
    /// other formats ignore them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rtf_compat_words: Vec<String>,
    /// Word layout compatibility options RTF stores as document words and DOCX in `w:compat`
    /// (`w:noPunctuationKerning` directly in `w:settings`); each field = the DOCX option is on.
    /// The RTF reader starts from the options Word opens an RTF file with; layout doesn't read them.
    #[serde(default, skip_serializing_if = "CompatFlags::is_default")]
    pub compat_flags: CompatFlags,
    /// Fonts the font table classes as modern (fixed pitch, `w:family w:val="modern"`): Word draws
    /// one that isn't installed, and whose alternate isn't either, in a serif face (#2702). Not
    /// the East Asian ones (`w:charset` 80, 81, 86, 88: MS Gothic, SimHei…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modern_fonts: Vec<String>,
    /// Alternate names the document's font table gives its fonts (`w:font/w:altName`), as (font,
    /// alternate): Word draws a font that isn't installed in its alternate when that one is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub font_alt_names: Vec<(String, String)>,
    /// The fonts the document's font table lists (DOCX `w:font/@w:name`, the .doc font table,
    /// RTF's `\fonttbl`), in table order; `None` when the document has no Word font table (ODT,
    /// HTML, Markdown, plain text, a DOCX package without a font table part). Word draws a run
    /// font that isn't installed and isn't listed in Cambria; without a table the font keeps its
    /// name and its own substitutes draw it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed_fonts: Option<Vec<String>>,
    /// `w:doNotUseHTMLParagraphAutoSpacing`: the space between two paragraphs is the first's space
    /// after plus the second's space before, not the larger of the two.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sum_paragraph_spacing: bool,
    /// `w:doNotExpandShiftReturn`: a justified line that ends in a manual line break keeps its
    /// natural spacing; by default Word stretches it to the margin like a wrapped line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub do_not_expand_shift_return: bool,
    /// A document opened from RTF: Word fits a justified line's last word by squeezing the line's
    /// spaces by up to half their width (see the layout crate's `para::justify`). Not saved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rtf_justification: bool,
    /// A paragraph that opens with a page break keeps its space before at the top of the new
    /// page. Word does this for an RTF file without `\sprsspbf` (Word-measured); for a .docx it
    /// drops the space whatever `w:suppressSpBfAfterPgBrk` says. Set by the RTF and .doc readers;
    /// not a Word setting, so not saved to .docx (the RTF writer writes `\sprsspbf` when it is off).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub space_before_after_page_break: bool,
    /// `w:wrapTrailSpaces` / RTF `\wraptrsp` (Wrap trailing spaces onto the next line). In a
    /// document opened from RTF it makes Word stricter about squeezing a justified line (see the
    /// layout crate's `para::justify`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wrap_trail_spaces: bool,
    /// `w:characterSpacingControl` (ECMA-376 §17.15.1.18).
    #[serde(default)]
    pub char_spacing: CharSpacing,
    /// `Copts80.f2ptExtLeadingOnly` of a Word 97-2003 file, `w:suppressTopSpacingWP` in DOCX
    /// (Suppress extra line spacing like WordPerfect 5.x): Word adds at most 2 pt of external
    /// leading; a Courier New line is one em tall. Read and saved as `w:suppressTopSpacingWP`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ext_leading_2pt_only: bool,
    /// `w:suppressTopSpacing` (ECMA-376 Part 4 §14.8.3.43), RTF `\sprstsp`, the .doc
    /// `Copts60.fSuppressTopSpacing` (Suppress extra line spacing at top of page): the first line
    /// of a page with At least or Exactly line spacing moves up (see the layout crate's
    /// `para::builder`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppress_top_spacing: bool,
    /// `w:splitPgBreakAndParaMark` (set for Word 97-2003 files): below compatibility mode 15 the
    /// paragraph mark after a page break is an empty line at the top of the new page instead of
    /// staying on the break's page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub split_pg_break_and_para_mark: bool,
    /// `w:doNotVertAlignInTxbx` (.doc `Copts.fDontVertAlignInTxbx`, RTF `\notvatxbx`): below
    /// compatibility mode 15 a text box's text starts at its top inset whatever its Align Text
    /// setting says (middle and bottom are ignored). Mode 15 and later ignore the option.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub do_not_vert_align_in_txbx: bool,
    /// `w:footnoteLayoutLikeWW8` (.doc `Copts.fFtnLayoutLikeWW8`, RTF `\ftnlytwnine`): lay out
    /// footnotes as Word 6.x/95/97 did. Read and saved; layout does not use it yet. Serialized
    /// under its ECMA-376 name (camelCase would give `footnoteLayoutLikeWw8`, still accepted).
    #[serde(default, rename = "footnoteLayoutLikeWW8", alias = "footnoteLayoutLikeWw8", skip_serializing_if = "std::ops::Not::not")]
    pub footnote_layout_like_ww8: bool,
    /// `w:noLeading` / `Copts80.fNoExtLeading` (Don't add leading (extra space) between rows of
    /// text): below compatibility mode 15 Word makes a line as tall as the font's ascent plus
    /// descent and leaves out its line gap.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_leading: bool,
    /// `w:wpJustification` / `Copts80.fWPJust` (WordPerfect-style justification): below
    /// compatibility mode 15 a justified line keeps a word that overruns its right edge by at
    /// most 0.0391 of the line's width, and the line is squeezed to end at the edge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wp_justification: bool,
    /// `w:balanceSingleByteDoubleByteWidth` (ECMA-376 Part 1 §17.15.3.1). With
    /// [`Settings::use_word97_line_break_rules`], proportional fonts don't squeeze their spaces
    /// (see [`Settings::squeezes_proportional_spaces`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub balance_sbcs_dbcs_width: bool,
    /// `w:useWord97LineBreakRules` (ECMA-376 Part 1 §17.15.3.57).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub use_word97_line_break_rules: bool,
    /// The document was read from a Word 97-2003 (or Word 6/95) binary file. Word lays such files
    /// out in compatibility mode 11 but keeps a few rules it drops for DOCX files in the same mode
    /// (repeated header rows laid out as one unit, as in mode 15). Set only by the binary readers;
    /// never saved.
    #[serde(skip)]
    pub word97_binary: bool,
    /// `w:noTabHangInd` / `Copts60.fNoTabForInd` (no tab stop at the hanging indent): below
    /// compatibility mode 15 a hanging first line has no implicit tab stop at the left indent, so
    /// a tab there goes to the next custom or default stop.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_tab_hang_ind: bool,
    /// `w:doNotUseIndentAsNumberingTabStop` (ECMA-376 Part 4 §14.8.3.16): below compatibility
    /// mode 15 the tab after a list label goes to the first set tab stop past the label, even one
    /// beyond the hanging indent; the hanging indent's stop is used only when no set stop follows.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dont_use_indent_as_numbering_tab: bool,
    /// Keep contextual paragraph spacing inside legacy table cells (`allowSpaceOfSameStyleInTable`).
    /// Word ignores the layout override in compatibility mode 15, but the flag still round-trips.
    pub allow_space_of_same_style_in_table: bool,
    /// `w:growAutofit` (ECMA-376 Part 4 §14.8.3.22; a `.doc`'s `Copts.fGrowAutoFit`): "allow tables
    /// to AutoFit into the page margins". Below compatibility mode 15 an AutoFit table keeps its
    /// columns as wide as their words need and may run wider than the text area, into the margins.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grow_autofit: bool,
    /// `w:doNotSuppressIndentation` (a `.doc`'s `Copts.fWW11IndentRules`): Word 2003's indent
    /// rules beside floating objects. An unnumbered paragraph's line starts right after a floating
    /// object before it on the line, its own indent ignored (ECMA-376 Part 4 §14.8.3.12). Word 2013's
    /// layout (compatibility mode 15) does not use it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub do_not_suppress_indentation: bool,
    /// `w:adjustLineHeightInTable` (ECMA-376 §17.15.3.1): the document grid's line pitch also
    /// applies to lines in table cells. Off when absent, so cell text keeps its own line height.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adjust_line_height_in_table: bool,
    /// Drawing grid spacing in points, across and down (View › Gridlines); ECMA-376's default is 1/8 inch.
    pub grid_h: f32,
    pub grid_v: f32,
    /// `w:displayHorizontalDrawingGridEvery`: draw a vertical gridline every N grid units across;
    /// 0 draws none. Absent in a file means 1.
    #[serde(default = "one_u8")]
    pub grid_every_h: u8,
    /// `w:displayVerticalDrawingGridEvery`: draw a horizontal gridline every N grid units down;
    /// 0 draws none. Absent in a file means 1.
    #[serde(default = "one_u8")]
    pub grid_every_v: u8,
    /// `w:doNotUseMarginsForDrawingGridOrigin` is off: the grid starts at the page margins.
    #[serde(default = "yes")]
    pub grid_use_margins: bool,
    /// `w:drawingGridHorizontalOrigin`: the grid's origin from the page's left edge, in points,
    /// when it doesn't use the margins.
    #[serde(default)]
    pub grid_origin_x: f32,
    /// `w:drawingGridVerticalOrigin`: the grid's origin from the page's top edge, in points.
    #[serde(default)]
    pub grid_origin_y: f32,
    /// Equation options (`m:mathPr`), when the document has them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub math: Option<math::MathProps>,
    /// Citation and bibliography style (References › Style) by name, when the document
    /// records one (OOXML's `b:Sources/@StyleName`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bib_style: Option<String>,
    /// The template the document is attached to (Tools › Templates and Add-ins): the target of
    /// `w:attachedTemplate`'s relationship, a path or `file:` URL as the file gives it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attached_template: Option<String>,
    /// Update the document's styles from the attached template when it is opened (`w:linkStyles`).
    pub link_styles: bool,
    /// Styles pane options (Style Pane Options…): `w:stylePaneFormatFilter` / `w:stylePaneSortMethod`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_pane: Option<StylePaneOptions>,
    /// The zoom the document was saved at (`w:zoom`), restored when it is opened; `None` for 100%
    /// without a fit mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<Zoom>,
    /// The view the document was saved in (`w:view`, ECMA-376 §17.15.1.92), restored when it is
    /// opened; `None` for Print Layout or when the file doesn't say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<SavedView>,
    /// Remove personal information when saving (`w:removePersonalInformation`, ECMA-376
    /// §17.15.1.70): the saved file names comment and revision authors "Author" and leaves out
    /// the document's creator and last-modified-by. The open document keeps its real values.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remove_personal_info: bool,
    /// Remove date and time from annotations when saving (`w:removeDateAndTime`, §17.15.1.69):
    /// comments and tracked changes are saved without `w:date`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remove_date_time: bool,
    /// The document was opened from ODF: the standard's rules that differ from Word's apply as
    /// it is laid out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub odf: Option<OdfLayout>,
    /// Caption labels of the document's own and AutoCaption (`w:captions`, ECMA-376 §17.15.1.18).
    #[serde(skip_serializing_if = "Captions::is_empty")]
    pub captions: Captions,
    /// Document variables (`w:docVars`, ECMA-376 §17.15.1.32), in file order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub doc_vars: Vec<DocVar>,
    /// The document's default table style (`w:defaultTableStyle`, ECMA-376 Part 1 §17.15.1.24):
    /// the style id Insert Table gives new tables. None: Table Grid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_table_style: Option<String>,
}

/// Longest default table style id Word keeps (`w:defaultTableStyle`).
pub const MAX_DEFAULT_TABLE_STYLE_LEN: usize = 253;

/// Most caption labels, and most AutoCaption entries, a document keeps.
pub const MAX_CAPTION_ENTRIES: usize = 256;

/// The caption labels every document has without a `w:caption` entry.
pub const BUILTIN_CAPTION_LABELS: [&str; 3] = ["Figure", "Table", "Equation"];

/// Caption settings (References › Insert Caption): labels made with New Label or whose options
/// differ from the defaults (`w:caption`), and the objects that get a caption as they are
/// inserted (`w:autoCaption`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Captions {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<CaptionLabel>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub auto: Vec<AutoCaption>,
}

impl Captions {
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty() && self.auto.is_empty()
    }

    /// The label named `name` (any case, as Word matches labels).
    pub fn label(&self, name: &str) -> Option<&CaptionLabel> {
        self.labels.iter().find(|l| l.name.eq_ignore_ascii_case(name))
    }

    /// The label AutoCaption adds for objects of type `object`.
    pub fn auto_label(&self, object: &str) -> Option<&str> {
        self.auto.iter().find(|a| a.object == object).map(|a| a.label.as_str())
    }
}

/// One caption label and its options (`w:caption`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CaptionLabel {
    pub name: String,
    /// `w:pos`: the caption goes above the item (below by default).
    pub above: bool,
    /// `w:numFmt`: `decimal`, `upperLetter`, `lowerLetter`, `upperRoman` or `lowerRoman`.
    pub num_fmt: String,
    /// `w:chapNum`: the number includes the chapter number.
    pub chapter: bool,
    /// `w:heading`: the heading level (1-9) chapters start at; 0 when unset.
    pub heading: u8,
    /// `w:sep`: between the chapter number and the caption number.
    pub separator: CaptionSep,
    /// `w:noLabel`: the caption is the number without the label.
    pub no_label: bool,
}

impl Default for CaptionLabel {
    fn default() -> Self {
        CaptionLabel {
            name: String::new(),
            above: false,
            num_fmt: "decimal".into(),
            chapter: false,
            heading: 0,
            separator: CaptionSep::Hyphen,
            no_label: false,
        }
    }
}

impl CaptionLabel {
    pub fn new(name: &str) -> Self {
        CaptionLabel { name: name.to_string(), ..Default::default() }
    }

    /// Whether every option is the default, so a built-in label needs no `w:caption` entry.
    pub fn is_default(&self) -> bool {
        *self == CaptionLabel::new(&self.name)
    }
}

/// The caption numbering formats a label can have (ST_NumberFormat's values Word offers).
pub const CAPTION_NUM_FORMATS: [&str; 5] = ["decimal", "upperLetter", "lowerLetter", "upperRoman", "lowerRoman"];

/// `w:sep` (ST_ChapterSep).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptionSep {
    #[default]
    Hyphen,
    Period,
    Colon,
    EmDash,
    EnDash,
}

impl CaptionSep {
    pub const ALL: [CaptionSep; 5] = [CaptionSep::Hyphen, CaptionSep::Period, CaptionSep::Colon, CaptionSep::EmDash, CaptionSep::EnDash];

    /// The attribute value.
    pub fn ooxml(self) -> &'static str {
        match self {
            CaptionSep::Hyphen => "hyphen",
            CaptionSep::Period => "period",
            CaptionSep::Colon => "colon",
            CaptionSep::EmDash => "emDash",
            CaptionSep::EnDash => "enDash",
        }
    }

    pub fn from_ooxml(v: &str) -> Option<CaptionSep> {
        CaptionSep::ALL.into_iter().find(|s| s.ooxml() == v)
    }

    /// The character it stands for.
    pub fn text(self) -> &'static str {
        match self {
            CaptionSep::Hyphen => "-",
            CaptionSep::Period => ".",
            CaptionSep::Colon => ":",
            CaptionSep::EmDash => "\u{2014}",
            CaptionSep::EnDash => "\u{2013}",
        }
    }
}

/// AutoCaption for one kind of object (`w:autoCaption`): inserting one adds a caption with `label`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutoCaption {
    /// The object type, as Word names it (`Microsoft Word Table`).
    pub object: String,
    pub label: String,
}

/// A document opened from ODF, for the layout: rules of the standard that differ from Word's (a
/// paragraph's padding takes room on a side without a border, XSL's box model) apply, and what
/// the file says about laying it out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OdfLayout {
    /// Tab stops are measured from the paragraph's left indent, default ones too (LibreOffice's
    /// `TabsRelativeToIndent` in the file; from the margin when it doesn't say). The document's
    /// explicit stops are held from the margin either way; the default ones are counted from the
    /// indent.
    pub tabs_from_indent: bool,
}

/// A saved zoom: a percentage, or a fit mode (the percentage it last came to).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Zoom {
    /// 10–500.
    pub percent: u32,
    pub fit: Option<ZoomFit>,
}

/// A view a document can be saved in other than Print Layout (`w:view`, ST_View §17.18.102).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SavedView {
    /// Web Layout (`web`).
    Web,
    /// Outline (`outline`; `masterPages` reads as this).
    Outline,
    /// Draft (`normal`).
    Draft,
}

/// View › Zoom's fit modes a document can be saved in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZoomFit {
    OnePage,
    PageWidth,
    TextWidth,
}

/// `w:characterSpacingControl` (ECMA-376 §17.15.1.18): which characters Word may compress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CharSpacing {
    /// `doNotCompress` (also the value when the element is absent).
    #[default]
    DoNotCompress,
    /// `compressPunctuation`.
    CompressPunctuation,
    /// `compressPunctuationAndJapaneseKana`.
    CompressPunctuationAndJapaneseKana,
}

impl CharSpacing {
    /// The `w:val` this setting is saved as.
    pub fn to_ooxml(self) -> &'static str {
        match self {
            Self::DoNotCompress => "doNotCompress",
            Self::CompressPunctuation => "compressPunctuation",
            Self::CompressPunctuationAndJapaneseKana => "compressPunctuationAndJapaneseKana",
        }
    }

    /// The setting a `w:val` names; `None` for an unknown value.
    pub fn from_ooxml(v: &str) -> Option<Self> {
        match v {
            "doNotCompress" => Some(Self::DoNotCompress),
            "compressPunctuation" => Some(Self::CompressPunctuation),
            "compressPunctuationAndJapaneseKana" => Some(Self::CompressPunctuationAndJapaneseKana),
            _ => None,
        }
    }
}

/// Word's compatibility mode for documents that don't state one.
pub const LEGACY_COMPAT_MODE: u32 = 12;

/// The compatibility mode Word lays out Word 97-2003 binary (`.doc`) files in.
pub const WORD2003_COMPAT_MODE: u32 = 11;

/// The compatibility mode of documents created by Word 2013 and later, and by WordCraft.
pub const COMPAT_MODE_CURRENT: u32 = 15;

/// Word's hyphenation zone when a document doesn't set one (0.25"), points.
pub const DEFAULT_HYPHENATION_ZONE: f32 = 18.0;

/// ECMA-376 §17.15.1.44/45: 180 twentieths of a point when a document doesn't say.
pub const DEFAULT_GRID: f32 = 9.0;

fn one_u8() -> u8 {
    1
}

fn yes() -> bool {
    true
}

/// A picture fill for the page background (`v:background/v:fill` with an image).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PagePicture {
    /// Key into [`Document::media`].
    pub media: String,
    /// `v:fill/@type` (`tile`, `frame`, `tile`...); tiled when `tile`, stretched to the page otherwise.
    pub fill_type: String,
    /// `o:title` of the fill (texture name), kept for round trip.
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watermark {
    pub text: String,
    pub font: String,
    pub color: Rgb,
    pub diagonal: bool,
    pub semitransparent: bool,
    /// The shape's box (its `style` width and height, points), which the text is stretched to
    /// fill (`v:textpath fitshape`); `None`: the box Word's Design › Watermark gives
    /// ([`Watermark::frame`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
}

impl Default for Watermark {
    fn default() -> Self {
        Watermark {
            text: "DRAFT".into(),
            font: styles::BODY_FONT.into(),
            color: Rgb(0xC0, 0xC0, 0xC0),
            diagonal: true,
            semitransparent: true,
            size: None,
        }
    }
}

impl Watermark {
    /// The box the text fills on a page `page_w` × `page_h` (points): its own size, else half the
    /// page diagonal across (half the page width when not diagonal), as high as the text's length
    /// makes it. Centred on the margins and, when diagonal, turned 45° counterclockwise (Word's
    /// `rotation:315`).
    pub fn frame(&self, page_w: f32, page_h: f32) -> [f32; 2] {
        if let Some([w, h]) = self.size.filter(|[w, h]| w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0) {
            return [w.min(4000.0), h.min(4000.0)];
        }
        let (pw, ph) = (wordcraft_geom::finite(page_w).clamp(72.0, 4000.0), wordcraft_geom::finite(page_h).clamp(72.0, 4000.0));
        let across = if self.diagonal { (pw * pw + ph * ph).sqrt() } else { pw };
        let width = (across * 0.5).clamp(36.0, 2000.0);
        let chars = self.text.chars().take(200).count().max(1) as f32;
        [width, (width / (0.55 * chars)).clamp(12.0, 400.0)]
    }
}

/// Our default theme colours.
pub const THEME_COLORS: [Rgb; 12] = [
    Rgb(0x00, 0x00, 0x00),
    Rgb(0xFF, 0xFF, 0xFF),
    Rgb(0x0E, 0x28, 0x41),
    Rgb(0xE8, 0xE8, 0xE8),
    Rgb(0x15, 0x60, 0x82),
    Rgb(0xE9, 0x71, 0x32),
    Rgb(0x19, 0x6B, 0x24),
    Rgb(0x0F, 0x9E, 0xD5),
    Rgb(0xA0, 0x2B, 0x93),
    Rgb(0x4E, 0xA7, 0x2E),
    Rgb(0x46, 0x78, 0x86),
    Rgb(0x96, 0x60, 0x7D),
];

impl Settings {
    /// Does Word squeeze a line's spaces to keep the word that overruns it, as in a document
    /// opened from RTF? Also below compatibility mode 15 when `w:characterSpacingControl`
    /// compresses (Word writes `compressPunctuation` and mode 11 when it saves an RTF file as DOCX).
    pub fn squeezes_like_rtf(&self) -> bool {
        self.rtf_justification || (self.compat_mode < COMPAT_MODE_CURRENT && self.char_spacing != CharSpacing::DoNotCompress)
    }

    /// Do proportional fonts squeeze their spaces too (by half the font's average character
    /// width)? Not when `w:balanceSingleByteDoubleByteWidth` and `w:useWord97LineBreakRules` are
    /// both on, as in documents opened from RTF.
    pub fn squeezes_proportional_spaces(&self) -> bool {
        self.squeezes_like_rtf() && !(self.balance_sbcs_dbcs_width && self.use_word97_line_break_rules)
    }
}

/// Most sheets per booklet Word offers (`w:bookFoldPrintingSheets`).
pub const MAX_BOOKLET_SHEETS: u16 = 40;

impl Settings {
    /// Page Setup's "Multiple pages" choice these settings amount to (book fold wins over two
    /// per sheet, which wins over mirrored margins).
    pub fn multiple_pages(&self) -> section::MultiplePages {
        use section::MultiplePages as M;
        if self.book_fold {
            M::BookFold
        } else if self.two_per_sheet {
            M::TwoPerSheet
        } else if self.mirror_margins {
            M::Mirror
        } else {
            M::Normal
        }
    }

    /// Choose the "Multiple pages" mode; the booklet's sheet count and direction are kept.
    pub fn set_multiple_pages(&mut self, mode: section::MultiplePages) {
        use section::MultiplePages as M;
        self.mirror_margins = mode == M::Mirror;
        self.two_per_sheet = mode == M::TwoPerSheet;
        self.book_fold = mode == M::BookFold;
    }

    /// Margins mirror on facing pages (inside/outside): mirrored margins, or a booklet.
    pub fn mirrors(&self) -> bool {
        self.mirror_margins || self.book_fold
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            track_changes: false,
            track_moves: true,
            track_formatting: true,
            default_tab: 36.0,
            click_and_type_style: None,
            even_odd_headers: false,
            mirror_margins: false,
            gutter_at_top: false,
            borders_do_not_surround_header: false,
            borders_do_not_surround_footer: false,
            print_forms_data: false,
            print_postscript_over_text: false,
            embed_true_type_fonts: false,
            save_subset_fonts: false,
            embed_system_fonts: false,
            do_not_shade_form_data: false,
            two_per_sheet: false,
            kinsoku: KinsokuSettings::default(),
            book_fold: false,
            book_fold_reverse: false,
            book_fold_sheets: 0,
            auto_hyphenation: false,
            hyphenation_zone: DEFAULT_HYPHENATION_ZONE,
            hyphenate_caps: true,
            consecutive_hyphen_limit: 0,
            page_color: None,
            page_picture: None,
            page_gradient: None,
            page_pattern: None,
            watermark: None,
            major_font: styles::HEADING_FONT.into(),
            minor_font: styles::BODY_FONT.into(),
            theme_colors: THEME_COLORS.to_vec(),
            theme_name: "Craft".into(),
            footnote_format: section::NumFormat::Decimal,
            endnote_format: section::NumFormat::LowerRoman,
            footnote_pr: section::NoteProps::default(),
            endnote_pr: section::NoteProps::default(),
            docx_footnote_pos: None,
            protection: None,
            protect_formatting: false,
            auto_format_override: false,
            style_lock_theme: false,
            style_lock_qf_set: false,
            protect_hash: Vec::new(),
            write_protection: None,
            compat_mode: COMPAT_MODE_CURRENT,
            roman_fonts: Vec::new(),
            symbol_class_fonts: Vec::new(),
            web_divs: Vec::new(),
            rtf_compat_words: Vec::new(),
            compat_flags: CompatFlags::default(),
            modern_fonts: Vec::new(),
            font_alt_names: Vec::new(),
            listed_fonts: None,
            sum_paragraph_spacing: false,
            do_not_expand_shift_return: false,
            rtf_justification: false,
            space_before_after_page_break: false,
            wrap_trail_spaces: false,
            char_spacing: CharSpacing::DoNotCompress,
            ext_leading_2pt_only: false,
            suppress_top_spacing: false,
            split_pg_break_and_para_mark: false,
            do_not_vert_align_in_txbx: false,
            footnote_layout_like_ww8: false,
            no_leading: false,
            wp_justification: false,
            balance_sbcs_dbcs_width: false,
            use_word97_line_break_rules: false,
            word97_binary: false,
            no_tab_hang_ind: false,
            dont_use_indent_as_numbering_tab: false,
            allow_space_of_same_style_in_table: false,
            grow_autofit: false,
            do_not_suppress_indentation: false,
            adjust_line_height_in_table: false,
            grid_h: DEFAULT_GRID,
            grid_v: DEFAULT_GRID,
            // Word's blank document: a horizontal gridline every 2 units (0.25 in), none vertical.
            grid_every_h: 0,
            grid_every_v: 2,
            grid_use_margins: true,
            grid_origin_x: 0.0,
            grid_origin_y: 0.0,
            math: None,
            bib_style: None,
            attached_template: None,
            link_styles: false,
            style_pane: None,
            zoom: None,
            view: None,
            remove_personal_info: false,
            remove_date_time: false,
            odf: None,
            captions: Captions::default(),
            doc_vars: Vec::new(),
            default_table_style: None,
        }
    }
}

/// Whether a font-table entry with this character set (`chs`, `\fcharsetN`, `w:charset`) and
/// 10-byte PANOSE describes a symbol font: the PANOSE family kind (its first byte) is 5,
/// pictorial, or the character set is 2, symbol, with a PANOSE that isn't all zero (an all-zero
/// PANOSE in a .doc means none was given). Without a PANOSE an entry is never one here.
pub fn is_symbol_class_font(charset: u8, panose: &[u8; 10]) -> bool {
    panose.first() == Some(&5) || (charset == 2 && panose.iter().any(|&b| b != 0))
}

/// The PANOSE of a font-table entry written as hex digits (RTF `\panose`, DOCX `w:panose1`):
/// exactly 20 of them, else `None` (a malformed value is ignored).
pub fn panose_from_hex(hex: &str) -> Option<[u8; 10]> {
    let hex = hex.trim();
    if hex.len() != 20 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 10];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::StylePaneSort;

    #[test]
    fn style_pane_sort_reads_both_forms() {
        assert_eq!(StylePaneSort::parse("0003"), Some(StylePaneSort::Font));
        assert_eq!(StylePaneSort::parse("basedOn"), Some(StylePaneSort::BasedOn));
        assert_eq!(StylePaneSort::parse("5"), Some(StylePaneSort::Type));
        for bad in ["", "0006", "size", "00000", "zz"] {
            assert_eq!(StylePaneSort::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn wp_justification_is_off_by_default_and_saved_only_when_on() {
        let mut s = super::Settings::default();
        assert!(!s.wp_justification);
        let v = serde_json::to_value(&s).unwrap();
        assert!(v.get("wpJustification").is_none(), "skipped when false");
        s.wp_justification = true;
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["wpJustification"], serde_json::Value::Bool(true));
        let back: super::Settings = serde_json::from_value(v).unwrap();
        assert!(back.wp_justification);
    }
}

/// Word layout compatibility options kept for conversion between RTF and DOCX
/// ([`Settings::compat_flags`]). Each field is on when the DOCX option is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompatFlags {
    /// `w:spaceForUL`; RTF `\nospaceforul` turns it off.
    pub space_for_ul: bool,
    /// `w:ulTrailSpace`; RTF `\noultrlspc` turns it off.
    pub ul_trail_space: bool,
    /// `w:alignTablesRowByRow`; RTF `\alntblind` turns it off.
    pub align_tables_row_by_row: bool,
    /// `w:layoutRawTableWidth`; RTF `\lytcalctblwd` turns it off.
    pub layout_raw_table_width: bool,
    /// `w:shapeLayoutLikeWW8`; RTF `\splytwnine` turns it off.
    pub shape_layout_like_ww8: bool,
    /// `w:forgetLastTabAlignment`; RTF `\useltbaln` turns it off.
    pub forget_last_tab_alignment: bool,
    /// `w:doNotBreakWrappedTables`; RTF `\nobrkwrptbl` turns it off.
    pub do_not_break_wrapped_tables: bool,
    /// `w:doNotSnapToGridInCell`; RTF `\snaptogridincell` turns it off.
    pub do_not_snap_to_grid_in_cell: bool,
    /// `w:cachedColBalance`; RTF `\cachedcolbal` turns it off.
    pub cached_col_balance: bool,
    /// `w:displayHangulFixedWidth`; RTF `\hwelev` turns it off.
    pub display_hangul_fixed_width: bool,
    /// `w:doNotBreakConstrainedForcedTable`; RTF `\notbrkcnstfrctbl` turns it off.
    pub do_not_break_constrained_forced_table: bool,
    /// `w:doNotVertAlignCellWithSp`; RTF `\notcvasp` turns it off.
    pub do_not_vert_align_cell_with_sp: bool,
    /// `w:usePrinterMetrics`; RTF `\lytprtmet`.
    pub use_printer_metrics: bool,
    /// `w:doNotSuppressParagraphBorders`; RTF `\bdrrlswsix`.
    pub do_not_suppress_paragraph_borders: bool,
    /// `w:showBreaksInFrames`; RTF `\brkfrm`.
    pub show_breaks_in_frames: bool,
    /// `w:noSpaceRaiseLower`; RTF `\noextrasprl`.
    pub no_space_raise_lower: bool,
    /// `w:autoSpaceLikeWord95`; RTF `\oldas`.
    pub auto_space_like_word95: bool,
    /// `w:printColBlack`; RTF `\prcolbl`.
    pub print_col_black: bool,
    /// `w:suppressSpBfAfterPgBrk`; RTF `\sprsspbf`.
    pub suppress_sp_bf_after_pg_brk: bool,
    /// `w:swapBordersFacingPages`; RTF `\swpbdr`.
    pub swap_borders_facing_pages: bool,
    /// `w:noPunctuationKerning` (in `w:settings`, not `w:compat`); RTF `\nojkernpunct`.
    pub no_punctuation_kerning: bool,
}

impl CompatFlags {
    /// All options off (a DOCX file that names none of them).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
