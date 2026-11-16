//! Dialogs: Font, Paragraph, Find & Replace, Go To, Insert Table, Page Setup, Link, Bookmark,
//! Word Count, Zoom, Watermark, New/Modify Style, Manage Styles, New/Modify Table Style, Table
//! Properties, Enclose Characters, Command search, Icons, Paste Special, About, Save Changes, the password to open a
//! document and Encrypt with Password, and the mail-merge Recipient List, Insert Merge Field, Find
//! Recipient, merge rules, Match Fields, Check for Errors and Select Table (a workbook's sheet) (Customize Keyboard is in
//! `dialogs_keyboard`, Customize Ribbon in `dialogs_ribbon`). Every dialog ends by running a
//! command (or shows one's result), so agents get the same result without the dialog.

use std::collections::BTreeSet;

use egui::{Sense, Ui, vec2};
use serde::Serialize;
use serde_json::{Value, json};

use wordcraft_engine::Password;
use wordcraft_engine::cmd::mailings::{FilterOp, FilterRule, SortKey};

use crate::WordApp;
use crate::options::MeasureExt;
use crate::theme::{Tokens, semibold};

mod bookmarks;
mod building_blocks;
mod chrome;
pub mod define_number;
mod dispatch;
mod edit_links;
mod find;
mod font;
mod font_substitution;
mod forms;
mod mailings;
mod page_setup;
mod paragraph;
pub mod style_pane_options;
mod styles;

use bookmarks::bookmark_at_caret;
#[cfg(test)]
use bookmarks::bookmark_names;
pub use chrome::show;
pub(crate) use chrome::{
    block_behind, buttons, cancel_key_pressed, color_menu, drag_by_title_bar, forget_nudge, ok_cancel_responses, release_keyboard,
};
pub(crate) use dispatch::search_results;
pub(crate) use find::swallow_shortcut_text;
pub use find::{FindExtra, FindTab, GoToWhat};
#[cfg(test)]
use find::{command_matches, goto_number};
#[cfg(test)]
use font::{apply_font, preview_size};
use font::{east_asian_char, font_props};
#[cfg(test)]
use forms::custom_value_preview;
pub use forms::{CellMarginsForm, CustomPropertiesForm, TableForm, table_grid_picker};
pub use mailings::{ADDRESS_PARTS, FilterRow, NEW_LIST_FIELDS, RecipientFilter, recipient_table, rule_params};
#[cfg(test)]
pub(crate) use mailings::{hold_rows, merge_order, recipient_list, visible_recipients};
pub(crate) use page_setup::PAPER_LABELS;
#[cfg(test)]
pub(crate) use page_setup::paper_entry;
#[cfg(test)]
use paragraph::apply_paragraph;
use paragraph::{para_fields, paragraph_dialog};
pub use styles::apply_style_clicked;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum LinkKind {
    Web,
    Place,
    Email,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "dialog", rename_all = "camelCase")]
pub enum Dialog {
    RenameDocument {
        name: String,
        message: String,
        focus: bool,
    },
    Font {
        /// The font (Latin text) and the Asian text font, as the font lists name them, and their
        /// values when the dialog opened: OK changes only the ones changed (#505).
        font: String,
        font_was: String,
        font_ea: String,
        font_ea_was: String,
        /// Show the Asian text font box: a Chinese or Japanese interface, or East Asian text or
        /// an Asian font in the selection.
        asian: bool,
        size: String,
        bold: bool,
        italic: bool,
        /// Underline style: the `w:u` name ("none", "words", "double"…), or "" while the
        /// selected text mixes styles.
        underline: String,
        /// Underline color: "auto" or RRGGBB, or "" while the selected text differs.
        underline_color: String,
        strike: bool,
        double_strike: bool,
        sup: bool,
        sub: bool,
        small_caps: bool,
        caps: bool,
        hidden: bool,
        color: String,
        spacing: f32,
        /// Scale, percent (100 = normal), and Position, points (raised above zero, lowered below).
        scale: f32,
        position: f32,
        /// Kerning for fonts (`w:kern`), from the Advanced tab: `None` while the selected text
        /// differs, shown neither on nor off; `kern_at` is its Points and above size.
        kern: Option<bool>,
        kern_at: f32,
        /// OpenType Features, as `format.state` names them: the `w14:ligatures`,
        /// `w14:numSpacing` and `w14:numForm` names, the one stylistic set switched on (0 = none)
        /// and Use Contextual Alternates. `None` while the selected text differs (or, for the
        /// stylistic set, has several sets on); such a box shows nothing chosen.
        ligatures: Option<String>,
        num_spacing: Option<String>,
        num_form: Option<String>,
        stylistic_set: Option<u8>,
        contextual_alternates: Option<bool>,
        /// The properties the fields stood for when the dialog opened: OK sends only what the
        /// user changed, so formatting the dialog can't show (a double underline) or left
        /// alone stays as it is.
        #[serde(skip)]
        start: serde_json::Map<String, Value>,
    },
    Paragraph {
        /// Right-to-left reading order (Direction in Word's Paragraph dialog).
        rtl: bool,
        /// Alignment and indents as seen on the page: `left` is the left side whatever the
        /// direction (the model stores them from the paragraph's start edge).
        align: String,
        left: f32,
        right: f32,
        first: f32,
        before: f32,
        after: f32,
        /// The Line spacing box's entry (`LINE_RULES`: Single, 1.5 lines, Double,
        /// At least, Exactly, Multiple) and the At box's value, in points for At least and
        /// Exactly and in lines for Multiple.
        line_rule: u8,
        line_at: f32,
        keep_next: bool,
        keep_lines: bool,
        page_break: bool,
        widow: bool,
        /// The Outline level box: 0..8 = Level 1..9, 9 = Body Text (`w:outlineLvl`).
        outline: u8,
        /// The box is greyed: the paragraph's style is a built-in heading, whose level it keeps.
        outline_fixed: bool,
        /// Page: 0 Indents and Spacing, 1 Line and Page Breaks, 2 Asian Typography.
        tab: u8,
        /// Asian Typography as the model has it (`para.asianTypography`): kinsoku, word wrap,
        /// hanging punctuation, compress punctuation at line start, space between Asian and
        /// Latin text, space between Asian text and numbers.
        asian: [bool; 6],
        /// Mirror indents, don't add space between paragraphs of the same style, suppress line
        /// numbers, don't hyphenate (#512), automatically adjust right indent and snap to grid
        /// when a document grid is defined.
        opts: [bool; 6],
        /// The fields every selected paragraph shares, as `para_fields` names them, from when
        /// the dialog opened: OK sends only the fields that differ from these, so an untouched
        /// tab adds no direct formatting (#1346).
        #[serde(skip)]
        start: serde_json::Map<String, Value>,
        /// The fields the selected paragraphs differ in that the user hasn't set: they show
        /// blank, and OK leaves each paragraph's own value (#1346).
        mixed: BTreeSet<String>,
    },
    /// Tabs (#320).
    Tabs {
        form: Box<crate::dialogs_para::TabsForm>,
    },
    /// Borders and Shading (#320).
    Borders {
        form: Box<crate::dialogs_para::BordersForm>,
    },
    Find {
        query: String,
        replace: String,
        match_case: bool,
        whole_word: bool,
        regex: bool,
        /// Search options under "Search Options" (#543).
        extra: FindExtra,
        /// Find, Replace or Go To, one dialog as in Word (#712).
        tab: FindTab,
        goto_what: GoToWhat,
        /// Go To's box: a page number (`+2`, `-1` move from the current page) or a bookmark.
        goto_target: String,
        message: String,
        /// Put the caret in Find what on the first frame, so typing searches (#772).
        focus: bool,
    },
    Break {
        kind: &'static str,
    },
    InsertTable {
        rows: u32,
        cols: u32,
        /// AutoFit behavior: `fixed`, `contents` or `window`.
        autofit: String,
        /// Fixed column width: `Auto` or a length in the interface unit.
        col_width: String,
        /// Remember dimensions for new tables.
        remember: bool,
        /// Word's message when the column width is out of range.
        error: Option<String>,
    },
    PageSetup {
        top: f32,
        bottom: f32,
        left: f32,
        right: f32,
        landscape: bool,
        /// Mirrored margins (the whole document's): left and right become inside and outside.
        mirror: bool,
        /// Document grid: kind (0 none, 1 lines, 2 lines and characters, 3 snap to characters),
        /// lines per page and characters per line; `grid_was` as opened (applied only if changed).
        grid: (u8, u32, u32),
        grid_was: (u8, u32, u32),
        /// Section direction: right to left (`layout.sectionRtl`).
        rtl: bool,
        /// Paper width and height in the measurement unit as shown (landscape: the wide side
        /// first); `paper_was` as opened (`layout.size` runs only if it changed, #1433).
        paper: (f32, f32),
        paper_was: (f32, f32),
        /// Custom size chosen in Paper size: shown even while the numbers match a named size.
        paper_custom: bool,
        /// Why OK didn't apply (the margins don't fit the paper).
        message: String,
        /// Vertical alignment (`layout.verticalAlign`, applied only if changed).
        valign: wordcraft_doc::section::PageVAlign,
        /// Paper source: the printer tray for the first page and for the other pages
        /// (`layout.paperSource`, applied only if changed); `paper_src_was` as opened.
        paper_src: (Option<u16>, Option<u16>),
        paper_src_was: (Option<u16>, Option<u16>),
        /// Headers and footers: different odd and even pages (the document's) and a different
        /// first page (the section's), applied only if changed (#1230).
        odd_even: bool,
        first_page: bool,
        /// The gutter and the header and footer distances from the page edge, in the measurement
        /// unit as shown (`layout.margins`), and the section's break type (`layout.sectionStart`),
        /// each applied only if changed.
        gutter: f32,
        /// Gutter position Top (the document's `w:gutterAtTop`), applied with the margins.
        gutter_top: bool,
        header: f32,
        footer: f32,
        start: wordcraft_doc::section::SectionStart,
        /// The section's Suppress endnotes (`layout.suppressEndnotes`, `w:noEndnote`), changeable
        /// only while its endnotes go at the end of each section, applied only if changed.
        suppress_endnotes: bool,
    },
    Link {
        url: String,
        text: String,
        /// Focus and select the address when the dialog first opens.
        focus: bool,
        kind: LinkKind,
        email: String,
        subject: String,
        /// The document's places and e-mail links (`link.targets`), read on first use.
        targets: Option<Value>,
        /// The chosen place: the `insert.link` parameters, and the name it shows.
        pick: Option<(Value, String)>,
        /// The ScreenTip (shown on hover instead of the address), sent as `screenTip` on OK.
        tip: String,
        /// The ScreenTip the dialog opened with: OK sends `screenTip` only when `tip` differs, so a
        /// stored tip the dialog cannot send (longer than `MAX_SCREEN_TIP`) stays as it is.
        tip_opened: String,
        /// The ScreenTip being edited while Set Hyperlink ScreenTip is open.
        tip_edit: Option<String>,
    },
    Bookmark {
        name: String,
        /// Listed in document order (Word's Sort by Location) rather than by name.
        by_location: bool,
        /// Hidden bookmarks (`_Toc…`, `_Ref…`, made for tables of contents and cross-references) listed too.
        hidden: bool,
        /// A bookmark was deleted, so Cancel reads Close (as in Word).
        deleted: bool,
    },
    WordCount {
        stats: Value,
    },
    Zoom {
        percent: f32,
        /// The fit choice (`view.zoom` value: pageWidth, textWidth, onePage, multiplePages); "" = Percent.
        fit: String,
    },
    /// Select Browse Object (Alt+Ctrl+Home): what Ctrl+PageDown / Ctrl+PageUp move by.
    BrowseObject {
        /// `nav.browseBy` names, in the palette's order.
        objects: Vec<String>,
        current: String,
        /// Put the keyboard on the current object on the first frame.
        focus: bool,
    },
    Watermark {
        text: String,
        diagonal: bool,
    },
    /// Home › Font › Phonetic Guide: ruby text over the selected text (`format.phonetic`).
    Phonetic {
        base: String,
        ruby: String,
        /// OOXML alignment name (`center`, `distributeLetter`…).
        align: String,
        size: f32,
        offset: f32,
        /// The selection already has a phonetic guide (Remove is offered).
        existing: bool,
        /// Ask the Ruby text box for the keyboard on the first frame (once, so Tab and clicks still move it).
        focus: bool,
    },
    NewStyle {
        name: String,
        based_on: String,
        /// Opened from Manage Styles, which comes back when this closes.
        #[serde(skip)]
        back: bool,
    },
    ModifyStyle {
        #[serde(skip)]
        back: bool,
        /// The dialog that comes back when this closes (Table of Contents › Modify…).
        #[serde(skip)]
        resume: Option<Box<Dialog>>,
        id: String,
        name: String,
        font: String,
        size: f32,
        bold: bool,
        italic: bool,
        color: String,
        before: f32,
        after: f32,
        /// Automatically update (`w:autoRedefine`): paragraph styles only, `None` for others.
        auto_update: Option<bool>,
    },
    /// Prompt to update style: the paragraphs already have the style and carry direct formatting,
    /// so applying it again asks whether to update the style to match or reapply it.
    UpdateStylePrompt {
        id: String,
        name: String,
        /// Update the style (the default) rather than reapply it.
        update: bool,
        /// Automatically update the style from now on.
        auto_update: bool,
    },
    /// Manage Styles: every style with its preview and description; modify, create, delete and
    /// show or hide them.
    ManageStyles {
        alphabetical: bool,
        selected: String,
    },
    /// Table Design › New / Modify Table Style: one table style part at a time (#714).
    TableStyle {
        /// The style being modified; `None` creates one.
        id: Option<String>,
        name: String,
        /// Style id.
        based_on: String,
        /// Index into `regions` (see `dialogs_table_style::PARTS`).
        region: usize,
        regions: Box<[crate::dialogs_table_style::TableRegion; 13]>,
        /// What the parts showed when the dialog opened (or the base style changed): only
        /// changes are sent, so everything else stays inherited.
        #[serde(skip)]
        basis: Box<[crate::dialogs_table_style::TableRegion; 13]>,
        /// The line the border choices draw.
        pen: crate::dialogs_table_style::BorderPen,
    },
    /// View › Macros: the recorded macros to run or delete, and Record (#4327).
    Macros {
        name: String,
    },
    /// Insert › Quick Parts › Building Blocks Organizer…: the document's building blocks.
    BuildingBlocks {
        /// The entry shown (its index in the document's glossary).
        selected: Option<usize>,
        sort: building_blocks::SortBy,
        /// Asking whether to delete the selected entry.
        confirm_delete: bool,
    },
    /// Create New Building Block (Save Selection to Quick Part / AutoText Gallery…), or Modify
    /// Building Block from the organizer's Edit Properties….
    NewBuildingBlock {
        form: Box<building_blocks::BuildingBlockForm>,
    },
    Commands {
        query: String,
        /// Opened by a shortcut that may also send its key's text (Alt+Q's "q", in the same frame
        /// or the next): that text isn't typed into the box; the next key pressed ends this (#819).
        #[serde(skip)]
        swallow: bool,
    },
    /// Columns, Symbol and Field ([`crate::dialogs_insert`], #321).
    Insert(Box<crate::dialogs_insert::InsertDialog>),
    /// Caption, Index, Mark Index Entry, Table of Contents, Source Manager and Create / Edit
    /// Source ([`crate::dialogs_refs`], #402).
    Refs(Box<crate::dialogs_refs::RefsDialog>),
    /// Insert › Icons: the icon library, searchable and filtered by category (empty for all).
    Icons {
        query: String,
        category: String,
        selected: String,
    },
    /// Paste Special: the clipboard's formats and the chosen one. The clipboard payload stays out
    /// of the serialized dialog state (it can be megabytes).
    PasteSpecial {
        formats: Vec<String>,
        choice: usize,
        /// Paste link: chosen instead of Paste.
        #[serde(default)]
        link: bool,
        /// The formats Paste link offers; empty when the copy has no saved source to link to.
        #[serde(default)]
        link_formats: Vec<String>,
        #[serde(skip)]
        payload: Value,
        /// Shown when nothing can be pasted: what the clipboard holds, or that it is empty (#833).
        #[serde(skip)]
        note: String,
    },
    /// Tabs: 0 About, 1 Contributors, 2 Models.
    About {
        tab: u8,
    },
    /// Confirm before deleting a recovery copy.
    DiscardRecovery {
        id: String,
        name: String,
    },
    /// "Do you want to save changes?" before a user's New, Open, Close, Envelopes, Labels or
    /// Finish & Merge replaces the document (see [`WordApp::run`]); `then` runs once it is
    /// answered (`ui.saveChanges`), and only while the document it asked about
    /// (`Session::document_id`) is still the one open. `message`: why the last Save failed, shown
    /// in the prompt when it comes back after that failure (#1445); empty otherwise.
    SaveChanges {
        name: String,
        then: String,
        #[serde(skip)]
        params: Value,
        #[serde(skip)]
        document: u64,
        #[serde(default)]
        message: String,
    },
    /// Mailings › Select Recipients / Edit Recipient List: a table of recipients to type or
    /// edit (field names on top), or a file to load instead (#240).
    RecipientList {
        fields: Vec<String>,
        rows: Vec<Vec<String>>,
        message: String,
        /// Filter and Sort (#778): applied with `mailings.filterRecipients` on OK.
        filter: RecipientFilter,
    },
    /// Mailings › Select Recipients › Use an Existing List… picked a workbook with several sheets
    /// (#334): which sheet holds the recipients, and whether its first row names the fields.
    /// OK runs `mailings.recipients` with `params` (the file) plus `sheet` and `headers`.
    SelectTable {
        sheets: Vec<String>,
        selected: usize,
        headers: bool,
        message: String,
        #[serde(skip)]
        params: Value,
    },
    /// Mailings › Insert Merge Field: one of the recipient list's fields (or a typed name).
    InsertMergeField {
        fields: Vec<String>,
        field: String,
    },
    /// A field's code: a new field (Ctrl+F9, `edit` false) or the selected field's code to edit
    /// (double-click a field showing its code, right-click › Edit Field…).
    FieldCode {
        code: String,
        edit: bool,
        message: String,
    },
    /// Mailings › Finish & Merge › Edit Individual Documents… or Print Documents… (`print`):
    /// which records to merge (0 all, 1 the previewed one, 2 the From and To range).
    MergeRecords {
        print: bool,
        choice: u8,
        from: String,
        to: String,
        message: String,
    },
    /// Mailings › Find Recipient.
    FindRecipient {
        text: String,
        message: String,
    },
    /// Mailings › Rules › If…Then…Else… (`IF`) or Skip Record If… (`SKIPIF`): the condition, and
    /// for If the text to insert either way.
    MergeRule {
        rule: String,
        fields: Vec<String>,
        field: String,
        value: String,
        then: String,
        els: String,
    },
    /// Mailings › Match Fields: which recipient-list field fills each address part.
    MatchFields {
        fields: Vec<String>,
        address: Value,
    },
    /// Mailings › Check for Errors: merge fields the recipient list doesn't have.
    CheckErrors {
        unknown: Vec<String>,
        records: u64,
    },
    /// Table Layout › Properties: the table, the caret's row, column and cell. Only what changed
    /// from `basis` (the values when it opened) is applied, as one `table.properties` step.
    TableProperties {
        form: Box<TableForm>,
        #[serde(skip)]
        basis: Box<TableForm>,
    },
    /// Table Layout › Cell Margins: edits the table's default margins.
    CellMargins {
        form: Box<CellMarginsForm>,
        #[serde(skip)]
        basis: Box<CellMarginsForm>,
    },
    /// Opening a password-protected document (#55): the password, then the command that asked
    /// for it (`then`: `file.open`, or `file.newFromTemplate` for a protected template, #3433)
    /// with `params` again. The password is never serialised or printed.
    Password {
        name: String,
        then: String,
        #[serde(skip)]
        params: Value,
        #[serde(skip)]
        password: Password,
        /// The parameter the password goes in: `password` (an encrypted document) or
        /// `modifyPassword` (a password to modify).
        key: String,
        message: String,
    },
    /// File › Info › Protect Document › Encrypt with Password: a password typed twice
    /// (`file.encrypt`); left empty, it removes the password.
    EncryptPassword {
        #[serde(skip)]
        password: Password,
        #[serde(skip)]
        confirm: Password,
        message: String,
    },
    /// Save As › Tools › General Options: the password to modify and Read-only recommended
    /// (`file.generalOptions`). `has_password` is whether one is set already.
    GeneralOptions {
        #[serde(skip)]
        password: Password,
        #[serde(skip)]
        confirm: Password,
        recommended: bool,
        has_password: bool,
        message: String,
    },
    /// Opening a document whose file recommends read-only (`w:writeProtection w:recommended`):
    /// Word's question, answered by reopening with `readOnly: true` or carrying on.
    ReadOnlyRecommended {
        name: String,
        #[serde(skip)]
        params: Value,
    },
    /// Review › Track Changes › Lock Tracking: the password typed twice (`review.lockTracking`).
    /// `locked` is whether tracking is locked already, so the dialog offers Unlock.
    LockTracking {
        #[serde(skip)]
        password: Password,
        #[serde(skip)]
        confirm: Password,
        locked: bool,
        message: String,
    },
    /// Home › Paragraph › Multilevel List › Define New Multilevel List (#328).
    DefineList {
        form: Box<crate::dialogs_lists::ListForm>,
    },
    /// Home › Paragraph › Numbering › Define New Number Format.
    DefineNumber {
        form: Box<define_number::NumberForm>,
    },
    /// Right-click a list item › Adjust List Indents: the caret's level of the caret's list.
    AdjustListIndents {
        form: Box<crate::dialogs_lists::IndentsForm>,
    },
    /// Review › Tracking › Track Changes Options (#328).
    TrackOptions {
        form: Box<crate::dialogs_lists::TrackForm>,
    },
    /// Compare / Combine Documents and AutoCorrect Options ([`crate::dialogs_review`], #412).
    Review(Box<crate::dialogs_review::ReviewDialog>),
    /// AutoCorrect Options › Math AutoCorrect › Recognized Functions… (`tools.autocorrect`'s
    /// `addFunction` / `deleteFunction`, applied on OK).
    RecognizedFunctions {
        form: Box<crate::dialogs_review::FunctionsForm>,
        /// The AutoCorrect dialog that comes back when this closes.
        resume: Option<Box<Dialog>>,
    },
    /// Tools › Customize Keyboard (#368).
    CustomizeKeyboard {
        form: Box<crate::dialogs_keyboard::KeyboardForm>,
        /// Return to an unfinished style edit after customizing its keys.
        resume: Option<Box<Dialog>>,
    },
    /// Tools › Customize Ribbon and the Quick Access Toolbar (#379).
    CustomizeRibbon {
        form: Box<crate::dialogs_ribbon::RibbonForm>,
    },
    /// Developer › Controls › Properties.
    Control {
        form: Box<crate::dialogs_controls::ControlForm>,
    },
    /// Home › Font › Enclose Characters: the style (`none` takes the enclosure away, `shrink`,
    /// `enlarge`), the text and the shape (`circle`, `square`, `triangle`, `diamond`).
    Enclose {
        style: String,
        text: String,
        shape: String,
    },
    /// References › Footnotes › Footnote and Endnote (#385).
    NoteOptions {
        form: Box<crate::dialogs_notes::NoteForm>,
    },
    /// View › Templates › Templates and Add-ins (#377).
    Templates {
        form: Box<crate::dialogs_templates::TemplatesForm>,
    },
    /// Styles pane › Options…: which styles the pane shows and how it sorts them.
    StylePaneOptions {
        form: Box<style_pane_options::StylePaneForm>,
    },
    /// Templates and Add-ins › Organizer: copy, delete and rename styles (#377).
    Organizer {
        form: Box<crate::dialogs_templates::OrganizerForm>,
    },
    /// Line Numbers, Hyphenation, Language, Envelopes and Labels (#407).
    Layout(Box<crate::dialogs_layout::LayoutDialog>),
    /// File › Info › Properties › Advanced Properties › Custom: the document's custom
    /// properties (#2982).
    CustomProperties(Box<CustomPropertiesForm>),
    /// File › Info › Convert: confirms upgrading a document in Compatibility Mode to the current
    /// layout mode (`file.convert`).
    ConvertDocument,
    /// File › Info › Protect Document › Mark as Final: confirms marking the document as final,
    /// then marks it (`file.markAsFinal`) and saves it.
    MarkAsFinal,
    /// File › Info › Check for Issues › Check Compatibility: `file.compatibility`'s findings and
    /// the Word version the document lays out like.
    Compatibility {
        issues: Vec<String>,
        version: String,
    },
    /// File › Info › Related Documents › Edit Links to Files: the body's LINK fields
    /// (`fields.links`), each set to update automatically or manually, locked, kept formatted,
    /// pointed at another source, updated or broken (`fields.editLink`).
    EditLinks {
        form: Box<edit_links::EditLinksForm>,
    },
    /// File › Options › Advanced › Font Substitution…: the fonts the document shows that aren't
    /// installed and what each is shown in (`font.substitution`, `font.setSubstitute`,
    /// `font.convertPermanently`); a message when none is missing.
    FontSubstitution {
        form: Box<font_substitution::FontSubstitutionForm>,
    },
    /// File Conversion: a save as Plain Text asks for the encoding, the line ends and character
    /// substitution first (`ui.fileConversion`).
    FileConversion {
        form: Box<crate::file_conversion::FileConversionForm>,
    },
}

impl Dialog {
    /// Whether the dialog blocks the rest of the window while it is open. As in Word for Mac
    /// (16.114.1, #3859), all are but those you keep working beside.
    pub fn is_modal(&self) -> bool {
        use crate::dialogs_insert::InsertDialog;
        use crate::dialogs_refs::RefsDialog;
        match self {
            Dialog::Find { .. } | Dialog::InsertMergeField { .. } => false,
            Dialog::Insert(d) => !matches!(**d, InsertDialog::Symbol(_)),
            Dialog::Refs(d) => !matches!(**d, RefsDialog::MarkEntry(_) | RefsDialog::CrossRef(_)),
            _ => true,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Dialog::RenameDocument { .. } => "renameDocument",
            Dialog::Font { .. } => "font",
            Dialog::Paragraph { .. } => "paragraph",
            Dialog::Tabs { .. } => "tabs",
            Dialog::Borders { .. } => "borders",
            Dialog::Find { tab: FindTab::Find, .. } => "find",
            Dialog::Find { tab: FindTab::Replace, .. } => "replace",
            Dialog::Find { tab: FindTab::GoTo, .. } => "goto",
            Dialog::Break { .. } => "break",
            Dialog::InsertTable { .. } => "insertTable",
            Dialog::PageSetup { .. } => "pageSetup",
            Dialog::Link { .. } => "link",
            Dialog::Bookmark { .. } => "bookmark",
            Dialog::WordCount { .. } => "wordCount",
            Dialog::Zoom { .. } => "zoom",
            Dialog::BrowseObject { .. } => "browseObject",
            Dialog::Watermark { .. } => "watermark",
            Dialog::Phonetic { .. } => "phonetic",
            Dialog::NewStyle { .. } => "newStyle",
            Dialog::ModifyStyle { .. } => "modifyStyle",
            Dialog::UpdateStylePrompt { .. } => "updateStylePrompt",
            Dialog::ManageStyles { .. } => "manageStyles",
            Dialog::TableStyle { id: None, .. } => "newTableStyle",
            Dialog::TableStyle { .. } => "modifyTableStyle",
            Dialog::Commands { .. } => "commands",
            Dialog::Macros { .. } => "macros",
            Dialog::BuildingBlocks { .. } => "buildingBlocks",
            Dialog::NewBuildingBlock { form } if form.modify.is_some() => "modifyBuildingBlock",
            Dialog::NewBuildingBlock { .. } => "newBuildingBlock",
            Dialog::Insert(d) => d.name(),
            Dialog::Refs(d) => d.name(),
            Dialog::Icons { .. } => "icons",
            Dialog::PasteSpecial { .. } => "pasteSpecial",
            Dialog::About { .. } => "about",
            Dialog::SaveChanges { .. } => "saveChanges",
            Dialog::DiscardRecovery { .. } => "discardRecovery",
            Dialog::RecipientList { .. } => "recipientList",
            Dialog::SelectTable { .. } => "selectTable",
            Dialog::InsertMergeField { .. } => "insertMergeField",
            Dialog::FindRecipient { .. } => "findRecipient",
            Dialog::MergeRecords { print: false, .. } => "mergeRecords",
            Dialog::MergeRecords { .. } => "printRecords",
            Dialog::FieldCode { edit: false, .. } => "fieldCode",
            Dialog::FieldCode { .. } => "editFieldCode",
            Dialog::MergeRule { rule, .. } if rule == "SKIPIF" => "ruleSkipIf",
            Dialog::MergeRule { .. } => "ruleIf",
            Dialog::MatchFields { .. } => "matchFields",
            Dialog::CheckErrors { .. } => "checkErrors",
            Dialog::TableProperties { .. } => "tableProperties",
            Dialog::CellMargins { .. } => "tableCellMargins",
            Dialog::Password { .. } => "password",
            Dialog::EncryptPassword { .. } => "encryptPassword",
            Dialog::GeneralOptions { .. } => "generalOptions",
            Dialog::LockTracking { .. } => "lockTracking",
            Dialog::ReadOnlyRecommended { .. } => "readOnlyRecommended",
            Dialog::DefineList { .. } => "defineList",
            Dialog::DefineNumber { .. } => "defineNumber",
            Dialog::AdjustListIndents { .. } => "adjustListIndents",
            Dialog::TrackOptions { .. } => "trackChangesOptions",
            Dialog::Review(d) => d.name(),
            Dialog::RecognizedFunctions { .. } => "recognizedFunctions",
            Dialog::CustomizeKeyboard { .. } => "customizeKeyboard",
            Dialog::CustomizeRibbon { .. } => "customizeRibbon",
            Dialog::Control { .. } => "controlProperties",
            Dialog::Enclose { .. } => "enclose",
            Dialog::NoteOptions { .. } => "noteOptions",
            Dialog::Templates { .. } => "templates",
            Dialog::Organizer { .. } => "organizer",
            Dialog::StylePaneOptions { .. } => "stylePaneOptions",
            Dialog::CustomProperties(..) => "customProperties",
            Dialog::ConvertDocument => "convertDocument",
            Dialog::MarkAsFinal => "markAsFinal",
            Dialog::FileConversion { .. } => "fileConversion",
            Dialog::Compatibility { .. } => "compatibilityChecker",
            Dialog::EditLinks { .. } => "editLinks",
            Dialog::FontSubstitution { .. } => "fontSubstitution",
            Dialog::Layout(d) => d.name(),
        }
    }

    /// The dialog that shows a report command's result: Match Fields, Check for Errors.
    pub fn report(id: &str, v: &Value) -> Option<Dialog> {
        let strings = |k: &str| -> Vec<String> {
            v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
        };
        match id {
            "mailings.matchFields" => {
                Some(Dialog::MatchFields { fields: strings("fields"), address: v.get("address").cloned().unwrap_or(Value::Null) })
            }
            "mailings.checkErrors" => {
                Some(Dialog::CheckErrors { unknown: strings("unknownFields"), records: v.get("records").and_then(Value::as_u64).unwrap_or(0) })
            }
            "file.compatibility" => Some(Dialog::Compatibility {
                issues: strings("issues"),
                version: v.get("version").and_then(Value::as_str).unwrap_or_default().to_string(),
            }),
            _ => None,
        }
    }

    pub fn open(name: &str, app: &mut WordApp) -> Option<Dialog> {
        if name == "break" {
            app.status_msg = None;
            return Some(Dialog::Break { kind: "page" });
        }
        // Search opens in the title bar's box when the window shows it (#5398).
        if name == "commands" && crate::chrome::open_title_search(app) {
            return None;
        }
        if let Some(d) = crate::dialogs_insert::open(name, app) {
            return Some(Dialog::Insert(Box::new(d)));
        }
        if let Some(d) = crate::dialogs_refs::open(name, app) {
            return Some(Dialog::Refs(Box::new(d)));
        }
        if let Some(d) = crate::dialogs_layout::open(name, app) {
            return Some(Dialog::Layout(Box::new(d)));
        }
        if matches!(name, "compare" | "combine" | "autoCorrect" | "restrictEditing") {
            return crate::dialogs_review::open(name, app).map(|d| Dialog::Review(Box::new(d)));
        }
        let st = app.session.run("format.state", &json!({})).unwrap_or_default();
        let s = |k: &str| st.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let b = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(false);
        Some(match name {
            "font" => {
                let font = app.previews.font_shown(&s("font"));
                let font_ea = app.previews.font_shown(&s("fontEastAsia"));
                let lang = crate::i18n::current().code();
                let text = app.session.selected_text();
                let text = if text.is_empty() {
                    app.session.doc.para_at(&app.session.sel.focus).map(|p| p.plain_text().to_string()).unwrap_or_default()
                } else {
                    text
                };
                let asian = ["zh", "ja", "ko"].iter().any(|l| lang.starts_with(l)) || !font_ea.is_empty() || text.chars().any(east_asian_char);
                let kern = st.get("kern").and_then(Value::as_f64);
                let mut d = Dialog::Font {
                    font_was: font.clone(),
                    font,
                    font_ea_was: font_ea.clone(),
                    font_ea,
                    asian,
                    size: st.get("size").and_then(Value::as_f64).map(|v| v.to_string()).unwrap_or_default(),
                    bold: b("bold"),
                    italic: b("italic"),
                    underline: s("underlineStyle"),
                    underline_color: s("underlineColor"),
                    strike: b("strike"),
                    double_strike: b("doubleStrike"),
                    sup: b("superscript"),
                    sub: b("subscript"),
                    small_caps: b("smallCaps"),
                    caps: b("caps"),
                    hidden: b("hidden"),
                    color: s("color"),
                    spacing: st.get("spacing").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    scale: st.get("scale").and_then(Value::as_f64).unwrap_or(100.0) as f32,
                    position: st.get("position").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    kern: kern.map(|k| k > 0.0),
                    kern_at: kern.filter(|k| *k > 0.0).unwrap_or(12.0) as f32,
                    ligatures: st.get("ligatures").and_then(Value::as_str).map(str::to_string),
                    num_spacing: st.get("numSpacing").and_then(Value::as_str).map(str::to_string),
                    num_form: st.get("numForm").and_then(Value::as_str).map(str::to_string),
                    stylistic_set: st.get("stylisticSet").and_then(Value::as_u64).and_then(|n| u8::try_from(n).ok()),
                    contextual_alternates: st.get("contextualAlternates").and_then(Value::as_bool),
                    start: serde_json::Map::new(),
                };
                let props = font_props(&d);
                if let Dialog::Font { start, .. } = &mut d {
                    *start = props;
                }
                d
            }
            "paragraph" | "asianTypography" => {
                let tab = if name == "asianTypography" { 2 } else { 0 };
                let s = &app.session;
                let story = s.sel.focus.story;
                let of = |props: &wordcraft_doc::props::ParaProps| paragraph_dialog(&s.doc.styles.resolve_para(props), props.style.as_deref(), tab);
                // Every selected paragraph as the dialog would show it: what they all share is
                // shown, and what OK compares with; the rest shows blank (#1346).
                let mut each = wordcraft_engine::cmd::selected_paths(s).into_iter().filter_map(|path| s.doc.para(story, &path)).map(|p| of(&p.props));
                let mut d = each.next().or_else(|| s.doc.para_at(&s.sel.focus).map(|p| of(&p.props)))?;
                let fields = para_fields(&d);
                let mut shared = fields.clone();
                for other in each {
                    if shared.is_empty() {
                        break;
                    }
                    let other = para_fields(&other);
                    shared.retain(|k, v| other.get(k) == Some(&*v));
                }
                if let Dialog::Paragraph { start, mixed, .. } = &mut d {
                    *mixed = fields.into_iter().map(|(k, _)| k).filter(|k| !shared.contains_key(k)).collect();
                    *start = shared;
                }
                d
            }
            "tabs" => Dialog::Tabs { form: Box::new(crate::dialogs_para::TabsForm::read(app)?) },
            "borders" | "pageBorders" | "shading" => {
                let tab = match name {
                    "pageBorders" => 1,
                    "shading" => 2,
                    _ => 0,
                };
                Dialog::Borders { form: Box::new(crate::dialogs_para::BordersForm::read(app, tab)?) }
            }
            "find" | "replace" | "goto" => Dialog::Find {
                query: if app.session.sel.is_collapsed() { app.session.find.query.clone() } else { app.session.selected_text() },
                replace: app.session.find.replace.clone(),
                match_case: app.session.find.match_case,
                whole_word: app.session.find.whole_word,
                regex: app.session.find.regex,
                extra: FindExtra {
                    wildcards: app.session.find.wildcards,
                    prefix: app.session.find.match_prefix,
                    suffix: app.session.find.match_suffix,
                    ignore_punct: app.session.find.ignore_punct,
                    ignore_space: app.session.find.ignore_space,
                    match_diacritics: !app.session.find.ignore_diacritics,
                    match_kashida: !app.session.find.ignore_kashida,
                    match_alef_hamza: !app.session.find.ignore_alef_hamza,
                    more: app.session.find.wildcards
                        || app.session.find.match_prefix
                        || app.session.find.match_suffix
                        || app.session.find.ignore_punct
                        || app.session.find.ignore_space
                        || app.session.find.format.is_some()
                        || app.session.find.replace_format.is_some()
                        || app.session.find.ignore_diacritics
                        || app.session.find.ignore_kashida
                        || app.session.find.ignore_alef_hamza,
                    to_replace: false,
                    format: app.session.find.format.clone(),
                    replace_format: app.session.find.replace_format.clone(),
                },
                tab: match name {
                    "replace" => FindTab::Replace,
                    "goto" => FindTab::GoTo,
                    _ => FindTab::Find,
                },
                goto_what: GoToWhat::Page,
                goto_target: String::new(),
                message: String::new(),
                focus: true,
            },
            "insertTable" => {
                // Remembered dimensions, else Word's 2 x 5 with Auto fixed columns.
                let p = &app.session.prefs.insert_table;
                let autofit = if matches!(p.autofit.as_str(), "contents" | "window") { p.autofit.clone() } else { "fixed".into() };
                let col_width = if p.col_width.is_finite() && p.col_width > 0.0 { crate::options::length(p.col_width) } else { tl!("Auto").into() };
                Dialog::InsertTable { rows: p.rows.clamp(1, 1000), cols: p.cols.clamp(1, 63), autofit, col_width, remember: p.remember, error: None }
            }
            "pageSetup" => {
                let sp = wordcraft_engine::cmd::page::sect(&app.session);
                use wordcraft_doc::section::DocGridType;
                let kind = match sp.doc_grid.map(|g| g.kind) {
                    Some(DocGridType::Lines) => 1,
                    Some(DocGridType::LinesAndChars) => 2,
                    Some(DocGridType::SnapToChars) => 3,
                    _ => 0,
                };
                let size = app.session.doc.styles.resolve_char(Some("Normal"), &Default::default()).size;
                let grid = (kind, sp.grid_lines_per_page().min(1000), sp.grid_chars_per_line(size).min(1000));
                let paper = (sp.page_w / crate::options::unit().pt_per_unit(), sp.page_h / crate::options::unit().pt_per_unit());
                Dialog::PageSetup {
                    paper,
                    paper_was: paper,
                    paper_custom: false,
                    message: String::new(),
                    top: sp.margin_top / crate::options::unit().pt_per_unit(),
                    bottom: sp.margin_bottom / crate::options::unit().pt_per_unit(),
                    left: sp.margin_left / crate::options::unit().pt_per_unit(),
                    right: sp.margin_right / crate::options::unit().pt_per_unit(),
                    landscape: sp.landscape,
                    mirror: app.session.doc.settings.mirror_margins,
                    grid,
                    grid_was: grid,
                    rtl: sp.rtl,
                    valign: sp.valign,
                    paper_src: (sp.paper_src_first, sp.paper_src_other),
                    paper_src_was: (sp.paper_src_first, sp.paper_src_other),
                    odd_even: app.session.doc.settings.even_odd_headers,
                    first_page: sp.title_page,
                    gutter: sp.gutter / crate::options::unit().pt_per_unit(),
                    gutter_top: app.session.doc.settings.gutter_at_top,
                    header: sp.header / crate::options::unit().pt_per_unit(),
                    footer: sp.footer / crate::options::unit().pt_per_unit(),
                    start: sp.start,
                    suppress_endnotes: sp.no_endnote == Some(true),
                }
            }
            "link" => Dialog::Link {
                url: "https://".into(),
                text: app.session.selected_text(),
                kind: LinkKind::Web,
                email: String::new(),
                subject: String::new(),
                targets: None,
                pick: None,
                tip: wordcraft_engine::cmd::insert::selected_link_tip(&app.session),
                tip_opened: wordcraft_engine::cmd::insert::selected_link_tip(&app.session),
                tip_edit: None,
                focus: true,
            },
            "bookmark" => Dialog::Bookmark { name: bookmark_at_caret(&app.session), by_location: false, hidden: false, deleted: false },
            "wordCount" => Dialog::WordCount { stats: app.session.run("review.wordCount", &json!({})).unwrap_or_default() },
            "browseObject" => {
                let st = app.session.run("nav.selectBrowseObject", &json!({})).unwrap_or_default();
                let objects = st
                    .get("objects")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                    .unwrap_or_default();
                Dialog::BrowseObject { objects, current: st.get("current").and_then(Value::as_str).unwrap_or("find").into(), focus: true }
            }
            "zoom" => Dialog::Zoom {
                percent: (app.session.view.zoom * 100.0).round(),
                fit: match app.session.view.fit.as_str() {
                    f @ ("pageWidth" | "textWidth" | "onePage" | "multiplePages") => f.to_string(),
                    _ => String::new(),
                },
            },
            "watermark" => Dialog::Watermark { text: "CONFIDENTIAL".into(), diagonal: true },
            "phonetic" => {
                let v = wordcraft_engine::cmd::phonetic::state(&app.session);
                let f = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                Dialog::Phonetic {
                    base: s("base"),
                    ruby: s("ruby"),
                    align: s("align"),
                    size: f("size"),
                    offset: f("offset"),
                    existing: v.get("existing").and_then(Value::as_bool).unwrap_or(false),
                    focus: true,
                }
            }
            "newStyle" => Dialog::NewStyle { name: "Style1".into(), based_on: "Normal".into(), back: false },
            "manageStyles" => Dialog::ManageStyles { alphabetical: false, selected: s("style") },
            "newTableStyle" | "modifyTableStyle" => crate::dialogs_table_style::open(app, name)?,
            "commands" => Dialog::Commands { query: String::new(), swallow: true },
            "macros" => Dialog::Macros { name: String::new() },
            "buildingBlocks" => Dialog::BuildingBlocks { selected: None, sort: building_blocks::SortBy::default(), confirm_delete: false },
            "newBuildingBlock" | "newAutoText" => {
                let gallery = if name == "newAutoText" { wordcraft_doc::AUTO_TEXT_GALLERY } else { wordcraft_doc::QUICK_PARTS_GALLERY };
                Dialog::NewBuildingBlock { form: Box::new(building_blocks::BuildingBlockForm::create(app, gallery)) }
            }
            "icons" => Dialog::Icons { query: String::new(), category: String::new(), selected: String::new() },
            "tableProperties" => {
                let form = Box::new(TableForm::read(app)?);
                Dialog::TableProperties { basis: form.clone(), form }
            }
            "tableCellMargins" => {
                let form = Box::new(CellMarginsForm::read(app)?);
                Dialog::CellMargins { basis: form.clone(), form }
            }
            "enclose" => {
                // The selection's text and its enclosure, if it has one.
                let t = wordcraft_engine::cmd::format::enclose_target(&app.session).ok();
                let cur = t.as_ref().and_then(|t| t.current.clone());
                Dialog::Enclose {
                    style: cur.as_ref().map_or("shrink", |e| e.style.name()).into(),
                    shape: cur.as_ref().map_or("circle", |e| e.shape.name()).into(),
                    text: t.map(|t| t.text).unwrap_or_default(),
                }
            }
            "pasteSpecial" => Dialog::paste_special(app, &json!({})),
            "renameDocument" => Dialog::RenameDocument { name: app.title_stem(), message: String::new(), focus: true },
            "about" => Dialog::About { tab: 0 },
            "contributors" => Dialog::About { tab: 1 },
            "models" => Dialog::About { tab: 2 },
            "languageData" => Dialog::About { tab: 3 },
            // The current list to edit, or a new one to type.
            "recipientList" | "newRecipientList" => {
                let m = &app.session.merge;
                if name == "recipientList" && !m.headers.is_empty() {
                    // Every record (not only the filtered ones), with the filter to edit.
                    Dialog::RecipientList {
                        fields: m.headers.clone(),
                        rows: m.source.clone(),
                        message: String::new(),
                        filter: RecipientFilter::from_session(m),
                    }
                } else {
                    let fields: Vec<String> = NEW_LIST_FIELDS.iter().map(ToString::to_string).collect();
                    let rows = vec![vec![String::new(); fields.len()]];
                    Dialog::RecipientList { fields, rows, message: String::new(), filter: RecipientFilter::default() }
                }
            }
            "insertMergeField" => {
                let fields = app.session.merge.headers.clone();
                Dialog::InsertMergeField { field: fields.first().cloned().unwrap_or_default(), fields }
            }
            "findRecipient" => Dialog::FindRecipient { text: String::new(), message: String::new() },
            "mergeRecords" | "printRecords" => Dialog::MergeRecords {
                print: name == "printRecords",
                choice: 0,
                from: "1".into(),
                to: app.session.merge.rows.len().to_string(),
                message: String::new(),
            },
            "fieldCode" => Dialog::FieldCode { code: String::new(), edit: false, message: String::new() },
            "editFieldCode" => {
                let field = wordcraft_engine::cmd::fields::selected(&app.session).into_iter().next()?;
                Dialog::FieldCode { code: field.instr, edit: true, message: String::new() }
            }
            "encryptPassword" => Dialog::EncryptPassword { password: Password::default(), confirm: Password::default(), message: String::new() },
            "generalOptions" => {
                // Read the state directly: `file.generalOptions` is an edit, and opening the
                // dialog must not mark the document changed.
                let wp = app.session.doc.settings.write_protection.as_ref();
                Dialog::GeneralOptions {
                    password: Password::default(),
                    confirm: Password::default(),
                    recommended: wp.is_some_and(|w| w.recommended),
                    has_password: wp.is_some_and(|w| !w.hash.is_empty()),
                    message: String::new(),
                }
            }
            "lockTracking" => Dialog::LockTracking {
                password: Password::default(),
                confirm: Password::default(),
                locked: app.session.doc.settings.protection.as_deref() == Some("trackedChanges"),
                message: String::new(),
            },
            "ruleIf" | "ruleSkipIf" => {
                let fields = app.session.merge.headers.clone();
                Dialog::MergeRule {
                    rule: if name == "ruleSkipIf" { "SKIPIF" } else { "IF" }.into(),
                    field: fields.first().cloned().unwrap_or_default(),
                    fields,
                    value: String::new(),
                    then: String::new(),
                    els: String::new(),
                }
            }
            "matchFields" | "checkErrors" => {
                let id = if name == "matchFields" { "mailings.matchFields" } else { "mailings.checkErrors" };
                return Self::report(id, &app.session.run(id, &json!({})).unwrap_or_default());
            }
            "defineList" => Dialog::DefineList { form: Box::new(crate::dialogs_lists::ListForm::read(app)) },
            "defineNumber" => Dialog::DefineNumber { form: Box::new(define_number::NumberForm::read(app)) },
            "trackChangesOptions" => Dialog::TrackOptions { form: Box::new(crate::dialogs_lists::TrackForm::read(app)) },
            "recognizedFunctions" => Dialog::RecognizedFunctions { form: Box::new(crate::dialogs_review::FunctionsForm::new(app)), resume: None },
            "customizeKeyboard" => Dialog::CustomizeKeyboard { form: Box::new(crate::dialogs_keyboard::KeyboardForm::read(app)), resume: None },
            "customizeRibbon" => {
                Dialog::CustomizeRibbon { form: Box::new(crate::dialogs_ribbon::RibbonForm::read(app, crate::dialogs_ribbon::Page::Ribbon)) }
            }
            "customizeQuickAccess" => {
                Dialog::CustomizeRibbon { form: Box::new(crate::dialogs_ribbon::RibbonForm::read(app, crate::dialogs_ribbon::Page::QuickAccess)) }
            }
            "noteOptions" => Dialog::NoteOptions { form: Box::new(crate::dialogs_notes::NoteForm::read(app)) },
            "templates" => Dialog::Templates { form: Box::new(crate::dialogs_templates::TemplatesForm::read(app)) },
            "stylePaneOptions" => Dialog::StylePaneOptions { form: Box::new(style_pane_options::StylePaneForm::read(app)) },
            "organizer" => Dialog::Organizer { form: Box::new(crate::dialogs_templates::OrganizerForm::read(app, None)) },
            "customProperties" => Dialog::CustomProperties(Box::new(CustomPropertiesForm::read(app))),
            "convertDocument" => Dialog::ConvertDocument,
            "markAsFinal" => Dialog::MarkAsFinal,
            "editLinks" => Dialog::EditLinks { form: Box::new(edit_links::EditLinksForm::read(app)) },
            "fontSubstitution" => Dialog::FontSubstitution { form: Box::new(font_substitution::FontSubstitutionForm::read(app)) },
            "compatibilityChecker" => {
                return Self::report("file.compatibility", &app.session.run("file.compatibility", &json!({})).unwrap_or_default());
            }
            "adjustListIndents" => match crate::dialogs_lists::IndentsForm::read(app) {
                Some(form) => Dialog::AdjustListIndents { form: Box::new(form) },
                None => {
                    app.status(tl!("Put the caret in a list first."));
                    return None;
                }
            },
            "controlProperties" => match crate::dialogs_controls::ControlForm::read(app) {
                Some(form) => Dialog::Control { form: Box::new(form) },
                None => {
                    app.status(tl!("Put the caret in a content control first."));
                    return None;
                }
            },
            _ => return None,
        })
    }

    /// Paste Special for a clipboard payload (`text`, `html`, `rtf`; empty = WordCraft's own copy).
    pub fn paste_special(app: &WordApp, payload: &Value) -> Dialog {
        let formats: Vec<String> = wordcraft_engine::cmd::paste::available(&app.session, payload).into_iter().map(str::to_string).collect();
        let mut kept = json!({});
        for k in ["text", "html", "rtf", "picture"] {
            if let Some(t) = payload.get(k).and_then(Value::as_str) {
                kept[k] = json!(t);
            }
        }
        if let Some(own) = payload.get("privateClipboard").and_then(Value::as_bool) {
            kept["privateClipboard"] = json!(own);
        }
        let link_formats = wordcraft_engine::cmd::paste::link_formats(&app.session, payload).into_iter().map(str::to_string).collect();
        let note = if formats.is_empty() { crate::system_clipboard::nothing_to_paste(app) } else { String::new() };
        Dialog::PasteSpecial { formats, choice: 0, link: false, link_formats, payload: kept, note }
    }

    pub fn modify_style(app: &WordApp, id: &str) -> Option<Dialog> {
        let st = app.session.doc.styles.get(id)?;
        let rc = app.session.doc.styles.resolve_char(
            if st.kind == wordcraft_doc::StyleKind::Paragraph { Some(id) } else { None },
            &wordcraft_doc::CharProps {
                style: if st.kind == wordcraft_doc::StyleKind::Character { Some(id.into()) } else { None },
                ..Default::default()
            },
        );
        let rp = app.session.doc.styles.resolve_para(&wordcraft_doc::ParaProps { style: Some(id.into()), ..Default::default() });
        Some(Dialog::ModifyStyle {
            back: false,
            resume: None,
            id: id.into(),
            name: st.name.clone(),
            font: rc.font,
            size: rc.size,
            bold: rc.bold,
            italic: rc.italic,
            color: match rc.color {
                wordcraft_doc::TextColor::Rgb(c) => c.hex(),
                wordcraft_doc::TextColor::Auto => "auto".into(),
            },
            before: rp.space_before,
            after: rp.space_after,
            auto_update: (st.kind == wordcraft_doc::StyleKind::Paragraph).then_some(st.auto_redefine),
        })
    }
}

pub mod dialogs_chart;
pub mod dialogs_controls;
pub mod dialogs_insert;
pub mod dialogs_keyboard;
pub mod dialogs_layout;
pub mod dialogs_lists;
pub mod dialogs_notes;
pub mod dialogs_para;
pub mod dialogs_refs;
pub mod dialogs_review;
pub mod dialogs_ribbon;
pub mod dialogs_smart_art;
pub mod dialogs_table_style;
pub mod dialogs_templates;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_border_options;
#[cfg(test)]
mod tests_define_number;
#[cfg(test)]
mod tests_define_number_font;
#[cfg(test)]
mod tests_define_number_size;
#[cfg(test)]
mod tests_define_number_size_typed;
#[cfg(test)]
mod tests_font_opentype;
#[cfg(test)]
mod tests_font_spacing;
#[cfg(test)]
mod tests_font_underline;
#[cfg(test)]
mod tests_insert_table;
#[cfg(test)]
mod tests_note_formats;
#[cfg(test)]
mod tests_page_layout;
#[cfg(test)]
mod tests_page_suppress_endnotes;
#[cfg(test)]
// The acceptance tests pick a check box with `iter_mut().nth(i)`, which clippy prefers as `get_mut`.
#[allow(clippy::iter_nth)]
mod tests_para_grid;
#[cfg(test)]
mod tests_para_line;
#[cfg(test)]
mod tests_para_outline;
#[cfg(test)]
mod tests_paste_special_link;
#[cfg(test)]
mod tests_table_props;
#[cfg(test)]
mod tests_zoom;

#[cfg(test)]
<<<<<<< ours
#[path = "dialogs/tests_sections.rs"]
mod tests_sections;
=======
mod tests {
    use super::*;
    use wordcraft_doc::Pos;
    use wordcraft_doc::props::Align;
    use wordcraft_engine::Session;

    /// Go To's page box (#712): a number, +n / -n from the current page (a typographic minus
    /// too), empty for the next page; anything else is refused.
    #[test]
    fn go_to_reads_its_page_box() {
        assert_eq!(goto_page("7"), Some(json!({"page": 7})));
        assert_eq!(goto_page(" +2 "), Some(json!({"pageBy": 2})));
        assert_eq!(goto_page("-1"), Some(json!({"pageBy": -1})));
        assert_eq!(goto_page("\u{2212}3"), Some(json!({"pageBy": -3})));
        assert_eq!(goto_page(""), Some(json!({"pageBy": 1})));
        for junk in ["0", "abc", "+x", "1.5", "99999999999999999999999"] {
            assert_eq!(goto_page(junk), None, "{junk}");
        }
    }

    /// Insert › Bookmark (#1236), as in Word: it opens on the bookmark around the caret, lists by
    /// name, Go To selects a bookmark's text and Delete removes one — both leaving the dialog
    /// open, Cancel then reading Close — and one undo brings the bookmark back.
    #[test]
    fn the_bookmark_dialog_goes_to_and_deletes_bookmarks() {
        fn press(h: &mut egui_kittest::Harness<'_, WordApp>, label: &str) {
            use egui_kittest::kittest::Queryable;
            let dialog = h.ctx.memory(|m| m.area_rect(egui::Id::new(("dialog", "Bookmark")))).expect("the dialog is open");
            h.query_all_by_label(label).find(|n| dialog.contains(n.rect().center())).expect(label).click();
            for _ in 0..3 {
                h.step();
            }
        }
        let mut app = app_with("Alpha beta gamma");
        for (word, name) in [("Alpha", "_Hidden"), ("beta", "Zulu"), ("gamma", "Yankee")] {
            let _ = app.run("select.text", json!({"text": word}));
            let _ = app.run("insert.bookmark", json!({"name": name}));
        }
        let doc = &app.session.doc;
        assert_eq!(bookmark_names(doc, false, false), ["Yankee", "Zulu"], "by name, hidden ones left out");
        assert_eq!(bookmark_names(doc, true, false), ["Zulu", "Yankee"], "by location");
        assert_eq!(bookmark_names(doc, false, true), ["_Hidden", "Yankee", "Zulu"]);
        let _ = app.run("select.text", json!({"text": "gamma"}));
        app.dialog = Dialog::open("bookmark", &mut app);
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        for _ in 0..4 {
            h.step();
        }
        assert!(matches!(&h.state().dialog, Some(Dialog::Bookmark { name, .. }) if name == "Yankee"), "opens on the caret's bookmark");
        press(&mut h, "Zulu");
        press(&mut h, "Go To");
        assert_eq!(h.state().session.selected_text(), "beta");
        press(&mut h, "Delete");
        let names: Vec<String> = h.state().session.doc.bookmarks().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["_Hidden", "Yankee"]);
        assert!(matches!(&h.state().dialog, Some(Dialog::Bookmark { name, deleted: true, .. }) if name.is_empty()), "still open");
        assert_eq!(h.state().session.selected_text(), "beta", "the text stays selected");
        press(&mut h, "Close");
        assert!(h.state().dialog.is_none());
        let _ = h.state_mut().run("edit.undo", json!({}));
        assert_eq!(h.state().session.doc.bookmarks().len(), 3, "one undo step");
    }

    /// #1904: with no bookmarks the list says so instead of a blank box.
    #[test]
    fn the_bookmark_dialog_says_when_there_are_no_bookmarks() {
        let mut app = app_with("Alpha beta gamma");
        app.dialog = Dialog::open("bookmark", &mut app);
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        for _ in 0..4 {
            h.step();
        }
        let texts: Vec<String> = h
            .output()
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t.contains("The document has no bookmarks yet.")), "placeholder shown");
    }

    /// Find, Replace and Go To are one dialog with three tabs (#712).
    #[test]
    fn find_replace_and_go_to_are_one_dialog() {
        let mut app = app_with("One");
        for (name, tab) in [("find", FindTab::Find), ("replace", FindTab::Replace), ("goto", FindTab::GoTo)] {
            let _ = app.run("ui.dialog", json!({"name": name}));
            assert!(matches!(&app.dialog, Some(Dialog::Find { tab: t, .. }) if *t == tab), "{name}");
            assert_eq!(app.dialog.as_ref().map(|d| d.name()), Some(name));
        }
    }

    fn app_with(text: &str) -> WordApp {
        let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        let _ = app.run("document.setText", json!({"text": text}));
        app
    }

    fn props(app: &WordApp) -> wordcraft_doc::props::ParaProps {
        app.session.doc.para_at(&app.session.sel.focus).map(|p| p.props.clone()).unwrap_or_default()
    }

    /// #819: the text a shortcut sends with its key isn't typed into the box it opened, whether it
    /// comes in the same frame or the next; real typing (a key press first) is.
    #[test]
    fn shortcut_text_is_swallowed_once() {
        let key = |key, alt| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers { alt, ..Default::default() },
        };
        let text = |t: &str| egui::Event::Text(t.into());
        let run = |events: &[egui::Event]| {
            let mut swallow = true;
            events.iter().filter(|e| !swallow_shortcut_text(&mut swallow, e)).cloned().collect::<Vec<_>>()
        };
        assert_eq!(run(&[key(egui::Key::Q, true), text("q")]), vec![key(egui::Key::Q, true)], "Alt+Q's q, same frame");
        assert_eq!(run(&[text("q"), text("b")]), vec![text("b")], "the q a frame late; then typing");
        assert_eq!(run(&[key(egui::Key::B, false), text("b")]), vec![key(egui::Key::B, false), text("b")], "a click-opened box takes typing");
    }

    /// #819: Search matches every word anywhere in the label, location or id, in any order.
    #[test]
    fn command_search_matches_every_word() {
        let app = app_with("");
        let reg = app.session.registry.clone();
        let table = reg.get("insert.table").unwrap();
        assert!(command_matches(table, "insert table"), "the box's own example");
        assert!(command_matches(table, "  Table   INSERT "), "any order, any case, extra spaces");
        assert!(!command_matches(table, "insert chart"), "every word has to match");
        assert!(!command_matches(table, ""), "an empty box lists nothing");
        assert!(!command_matches(table, "   "));
    }

    /// Ordinary Turkish queries must find dotted-I labels, while canonical English labels and
    /// ASCII command IDs retain their old case-insensitive search in every interface language.
    #[test]
    fn command_search_respects_turkish_i_pairs_and_keeps_canonical_matches() {
        use egui_kittest::kittest::Queryable;
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
            move |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                crate::i18n::set_current(crate::i18n::Lang::from_pref(&app.ui.language));
                if fonts {
                    show(app, &ctx);
                } else {
                    crate::theme::install_fonts_for(&ctx, false);
                    fonts = true;
                }
            },
            app_with("Unchanged document"),
        );
        let before = serde_json::to_value(&h.state().session.doc).unwrap();
        for (language, query, expected) in [
            ("tr", "italik", "İtalik   —   Giriş › Yazı Tipi"),
            ("tr", "İTALİK", "İtalik   —   Giriş › Yazı Tipi"),
            ("tr", "içindekiler", "İçindekiler Tablosu   —   Başvurular › İçindekiler Tablosu"),
            ("tr", "YAZI TİPİ", "İtalik   —   Giriş › Yazı Tipi"),
            // Dozens of commands match a lone INSERT and the box shows 14, in registry order: the
            // witness is an early one; Table is checked below, past the box's limit.
            ("tr", "INSERT", "Bölünemez Boşluk   —   Ekle › Semboller"),
            ("tr", "INSERT.TABLE", "Tablo   —   Ekle › Tablolar"),
            ("tr", "FORMAT.ITALIC", "İtalik   —   Giriş › Yazı Tipi"),
            ("tr", "TABLE OF CONTENTS", "İçindekiler Tablosu   —   Başvurular › İçindekiler Tablosu"),
            ("en", "ITALIC", "Italic   —   Home › Font"),
            ("en", "FORMAT.ITALIC", "Italic   —   Home › Font"),
            ("en", "INSERT.TABLE", "Table   —   Insert › Tables"),
        ] {
            h.state_mut().ui.language = language.into();
            h.state_mut().dialog = Some(Dialog::Commands { query: query.into(), swallow: false });
            h.run_steps(4);
            assert!(
                h.query(egui_kittest::kittest::By::new().role(egui::accesskit::Role::Button).label_contains(expected)).is_some(),
                "{language}: {query}\n{:?}",
                h.query_all_by_role(egui::accesskit::Role::Button).collect::<Vec<_>>()
            );
            assert_eq!(crate::i18n::lowercase("Iİıi"), if language == "tr" { "ıiıi" } else { "ii\u{307}ıi" });
        }
        assert_eq!(serde_json::to_value(&h.state().session.doc).unwrap(), before, "search does not change the document");
        crate::i18n::set_current(crate::i18n::Lang::from_pref("tr"));
        let reg = h.state().session.registry.clone();
        assert!(command_matches(reg.get("insert.table").unwrap(), "INSERT"), "tr: INSERT finds Table");
        crate::i18n::set_current(crate::i18n::Lang::EN);
    }

    /// Open the Paragraph dialog and press OK without changing anything.
    fn ok_unchanged(app: &mut WordApp) {
        ok_edit(app, |_| {});
    }

    /// Open the Paragraph dialog, change its options (`opts`) with `edit` and press OK.
    fn ok_with(app: &mut WordApp, edit: impl FnOnce(&mut [bool; 4])) {
        ok_edit(app, |d| {
            if let Dialog::Paragraph { opts, .. } = d {
                edit(opts);
            }
        });
    }

    /// Open the Paragraph dialog, change it with `edit` and press OK.
    fn ok_edit(app: &mut WordApp, edit: impl FnOnce(&mut Dialog)) {
        let Some(mut d) = Dialog::open("paragraph", app) else { panic!("no paragraph dialog") };
        edit(&mut d);
        apply_paragraph(app, &d);
    }

    /// The `i`th paragraph's own formatting.
    fn para_props(app: &WordApp, i: usize) -> wordcraft_doc::props::ParaProps {
        app.session.doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(i)).map(|p| p.props.clone()).unwrap_or_default()
    }

    /// Three paragraphs, the first centred, indented, 30 pt after, kept with the next and with a
    /// line spacing of 6 (more than the dialog's box goes up to), all of them selected.
    fn mixed_selection() -> WordApp {
        let mut app = app_with("One\nTwo\nThree");
        let _ = app.run("caret.docStart", json!({}));
        let props = json!({"align": "center", "indentLeft": 36, "spaceAfter": 30, "keepNext": true, "lineSpacing": {"rule": "multiple", "value": 6}});
        let _ = app.run("para.set", json!({ "props": props }));
        let _ = app.run("select.all", json!({}));
        app
    }

    #[test]
    fn paragraph_dialog_leaves_what_the_selected_paragraphs_differ_in() {
        // #1346: OK gave every selected paragraph the caret paragraph's formatting, as three
        // undo steps.
        let mut app = mixed_selection();
        let was: Vec<_> = (0..3).map(|i| para_props(&app, i)).collect();
        let Some(Dialog::Paragraph { mixed, .. }) = Dialog::open("paragraph", &mut app) else { panic!() };
        let differ = ["align", "keepNext", "left", "lineSpacing", "spaceAfter"].map(String::from);
        assert_eq!(mixed, BTreeSet::from(differ), "the fields the paragraphs differ in show blank");
        let depth = app.session.undo_depth();
        ok_unchanged(&mut app);
        assert_eq!((0..3).map(|i| para_props(&app, i)).collect::<Vec<_>>(), was, "an unchanged OK changes nothing");
        assert_eq!(app.session.undo_depth(), depth, "nor adds an undo step");
        // One field changed: just that one, in every paragraph, as one undo step.
        ok_edit(&mut app, |d| {
            if let Dialog::Paragraph { before, .. } = d {
                *before = 6.0;
            }
        });
        assert_eq!(app.session.undo_depth(), depth + 1, "one undo step");
        for (i, was) in was.iter().enumerate() {
            assert_eq!(para_props(&app, i), wordcraft_doc::props::ParaProps { space_before: Some(6.0), ..was.clone() }, "paragraph {i}");
        }
        let _ = app.run("edit.undo", json!({}));
        assert_eq!((0..3).map(|i| para_props(&app, i)).collect::<Vec<_>>(), was, "undo takes all of it back");
    }

    /// #1346: a check box the selected paragraphs differ in shows as neither on nor off; a click
    /// and OK turn it on in all of them, and the other fields they differ in stay as they were.
    #[test]
    fn paragraph_dialog_sets_a_mixed_check_box_for_all() {
        use egui_kittest::kittest::{NodeT, Queryable};
        let mut app = mixed_selection();
        app.dialog = Dialog::open("paragraph", &mut app);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        for _ in 0..4 {
            h.step();
        }
        // The line spacing box doesn't pull 6 into its range: still blank, still left alone.
        let Some(Dialog::Paragraph { mixed, .. }) = &h.state().dialog else { panic!("no paragraph dialog") };
        assert!(mixed.contains("lineSpacing"), "{mixed:?}");
        if let Some(Dialog::Paragraph { tab, .. }) = &mut h.state_mut().dialog {
            *tab = 1;
        }
        for _ in 0..4 {
            h.step();
        }
        // Screen readers hear it as mixed.
        let toggled = |label: &str| format!("{:?}", h.get_by_label(label).accesskit_node().toggled());
        assert_eq!(toggled("Keep with next"), "Some(Mixed)", "neither on nor off");
        assert_eq!(toggled("Keep lines together"), "Some(False)", "shared");
        h.get_by_label("Keep with next").click();
        for _ in 0..2 {
            h.step();
        }
        h.get_by_role_and_label(egui::accesskit::Role::Button, "OK").click();
        for _ in 0..2 {
            h.step();
        }
        let app = h.state();
        assert!(app.dialog.is_none(), "OK closes the dialog");
        let p: Vec<_> = (0..3).map(|i| para_props(app, i)).collect();
        assert_eq!(p.iter().map(|p| p.keep_next).collect::<Vec<_>>(), [Some(true); 3]);
        assert_eq!(p.iter().map(|p| p.align).collect::<Vec<_>>(), [Some(Align::Center), None, None], "alignment untouched");
        assert_eq!(p.iter().map(|p| p.space_after).collect::<Vec<_>>(), [Some(30.0), None, None], "spacing untouched");
        assert_eq!(p[0].line_spacing, Some(wordcraft_doc::props::LineSpacing::Multiple(6.0)), "line spacing untouched");
    }

    #[test]
    fn paragraph_dialog_sets_only_the_options_that_changed() {
        // #512: mirror indents, same-style spacing, suppress line numbers, don't hyphenate.
        let mut app = app_with("Hello");
        ok_unchanged(&mut app);
        let p = props(&app);
        assert_eq!((p.mirror_indents, p.contextual_spacing, p.suppress_line_numbers, p.suppress_hyphens), (None, None, None, None));
        ok_with(&mut app, |o| *o = [true; 4]);
        let p = props(&app);
        assert_eq!(
            (p.mirror_indents, p.contextual_spacing, p.suppress_line_numbers, p.suppress_hyphens),
            (Some(true), Some(true), Some(true), Some(true))
        );
        let Some(Dialog::Paragraph { opts, .. }) = Dialog::open("paragraph", &mut app) else { panic!() };
        assert_eq!(opts, [true; 4], "the dialog shows what is set");
        ok_with(&mut app, |o| o[3] = false);
        assert_eq!(props(&app).suppress_hyphens, Some(false));
        assert_eq!(props(&app).mirror_indents, Some(true));
    }

    #[test]
    fn paragraph_dialog_shows_direction_and_visual_alignment() {
        let mut app = app_with("سلام دنیا");
        let _ = app.run("para.rtl", json!({}));
        let _ = app.run("para.set", json!({"props": {"indentLeft": 36.0}}));
        let Some(Dialog::Paragraph { rtl, align, left, right, .. }) = Dialog::open("paragraph", &mut app) else { panic!() };
        assert!(rtl);
        assert_eq!(align, "right", "a start-aligned right-to-left paragraph shows as right aligned");
        assert_eq!((left, right), (0.0, 0.5), "the start indent is the right one");
    }

    #[test]
    fn paragraph_dialog_ok_keeps_what_it_shows() {
        for (rtl, align) in [(false, "para.alignCenter"), (false, "para.alignRight"), (true, "para.alignLeft"), (true, "para.alignRight")] {
            let mut app = app_with("متن");
            let _ = app.run(if rtl { "para.rtl" } else { "para.ltr" }, json!({}));
            let _ = app.run(align, json!({}));
            let _ = app.run("para.set", json!({"props": {"indentLeft": 18.0, "indentRight": 9.0}}));
            let before = props(&app);
            ok_unchanged(&mut app);
            let after = props(&app);
            assert_eq!((after.bidi, after.align), (before.bidi, before.align), "{align} in rtl={rtl}");
            assert_eq!((after.indent_left, after.indent_right), (Some(18.0), Some(9.0)), "{align} in rtl={rtl}");
        }
    }

    #[test]
    fn paragraph_dialog_keeps_fixed_line_spacing() {
        use wordcraft_doc::props::LineSpacing;
        for (cmd, rule) in [(json!({"exactly": 24}), LineSpacing::Exactly(24.0)), (json!({"atLeast": 24}), LineSpacing::AtLeast(24.0))] {
            // OK without changes, and OK after changing only Keep with next (#467).
            let mut app = app_with("Example");
            let _ = app.run("para.lineSpacing", cmd.clone());
            ok_unchanged(&mut app);
            assert_eq!(props(&app).line_spacing, Some(rule), "unchanged OK, {cmd}");
            ok_edit(&mut app, |d| {
                if let Dialog::Paragraph { keep_next, .. } = d {
                    *keep_next = true;
                }
            });
            let p = props(&app);
            assert_eq!((p.line_spacing, p.keep_next), (Some(rule), Some(true)), "Keep with next, {cmd}");
        }
        // A changed value still sets a multiple.
        let mut app = app_with("Example");
        let _ = app.run("para.lineSpacing", json!({"exactly": 24}));
        ok_edit(&mut app, |d| {
            if let Dialog::Paragraph { line, .. } = d {
                *line = 1.5;
            }
        });
        assert_eq!(props(&app).line_spacing, Some(LineSpacing::Multiple(1.5)));
    }

    #[test]
    fn font_dialog_sets_the_asian_and_latin_fonts_separately() {
        // #505: the Asian text font box and the Latin text font box each set their own font, and
        // OK leaves the one not changed as it was.
        let mut app = app_with("Hello 你好");
        let _ = app.run("select.all", json!({}));
        let fonts = |app: &WordApp| {
            let c = app.session.doc.para_at(&Pos::body(0, 0)).map(|p| p.props_of_char(0).clone()).unwrap_or_default();
            (c.font, c.font_ea)
        };
        let latin = fonts(&app).0;
        let Some(mut d) = Dialog::open("font", &mut app) else { panic!("no font dialog") };
        let Dialog::Font { asian, font_ea, .. } = &mut d else { panic!() };
        assert!(*asian, "Chinese text in the selection shows the Asian text font box");
        *font_ea = "SimSun".into();
        apply_font(&mut app, &d);
        assert_eq!(fonts(&app), (latin, Some("SimSun".into())));
        let Some(mut d) = Dialog::open("font", &mut app) else { panic!() };
        let Dialog::Font { font, font_ea, .. } = &mut d else { panic!() };
        assert_eq!(font_ea, "SimSun");
        *font = "Georgia".into();
        apply_font(&mut app, &d);
        assert_eq!(fonts(&app), (Some("Georgia".into()), Some("SimSun".into())));
        // One undo step each.
        let _ = app.run("edit.undo", json!({}));
        assert_eq!(fonts(&app).1.as_deref(), Some("SimSun"));
        assert_ne!(fonts(&app).0.as_deref(), Some("Georgia"));
    }

    #[test]
    fn paragraph_dialog_changes_direction() {
        let mut app = app_with("Hello");
        // Right to left, aligned right on the page, 1" from the right edge.
        ok_edit(&mut app, |d| {
            if let Dialog::Paragraph { rtl, align, right, .. } = d {
                *rtl = true;
                *align = "right".into();
                *right += 1.0;
            }
        });
        let p = props(&app);
        assert_eq!(p.bidi, Some(true));
        assert_eq!(p.align, Some(Align::Left), "right on the page is the start edge");
        assert_eq!(p.indent_left, Some(72.0), "the right indent is the start indent");
        // A new direction alone keeps the alignment and indents where the dialog shows them.
        ok_edit(&mut app, |d| {
            if let Dialog::Paragraph { rtl, .. } = d {
                *rtl = false;
            }
        });
        let p = props(&app);
        assert_eq!((p.bidi, p.align, p.indent_left, p.indent_right), (Some(false), Some(Align::Right), Some(0.0), Some(72.0)));
    }

    /// Switching the Paragraph dialog's tabs re-centred it, so the tab strip jumped up and down
    /// by half the height difference (#507): the top edge now stays put and only the bottom moves.
    #[test]
    fn switching_paragraph_tabs_keeps_the_top_edge() {
        use egui_kittest::kittest::Queryable;
        let mut app = app_with("Some text");
        app.dialog = Dialog::open("paragraph", &mut app);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        let mut tops = vec![];
        let mut oks = vec![];
        for page in [0u8, 1, 2, 0] {
            if let Some(Dialog::Paragraph { tab, .. }) = &mut h.state_mut().dialog {
                *tab = page;
            }
            for _ in 0..4 {
                h.step();
            }
            tops.push(h.get_by_label("Indents and Spacing").rect().top());
            oks.push(h.get_by_role_and_label(egui::accesskit::Role::Button, "OK").rect().top());
        }
        assert!((oks[0] - oks[1]).abs() > 10.0, "the tabs differ in height: {oks:?}");
        for t in &tops {
            assert!((t - tops[0]).abs() <= 0.5, "the tab strip stays put: {tops:?}");
        }
    }

    #[test]
    fn font_dialog_ok_keeps_what_the_user_left_alone() {
        // Issue #466: OK sent every field, clearing small caps, spacing and double underline
        // when only the size changed.
        let mut app = app_with("Example");
        let _ = app.run("select.all", json!({}));
        let _ = app.run("format.set", json!({"props": {"smallCaps": true, "caps": true, "hidden": true, "spacing": 2, "underline": "double"}}));
        let Some(mut d) = Dialog::open("font", &mut app) else { panic!("no font dialog") };
        if let Dialog::Font { size, small_caps, spacing, .. } = &mut d {
            assert!(*small_caps, "the dialog shows small caps");
            assert_eq!(*spacing, 2.0);
            *size = "14".into();
        }
        apply_font(&mut app, &d);
        let c = app.session.doc.para_at(&wordcraft_doc::Pos::body(0, 0)).map(|p| p.props_of_char(0).clone()).unwrap_or_default();
        assert_eq!(c.size, Some(14.0));
        assert_eq!((c.small_caps, c.caps, c.hidden, c.spacing), (Some(true), Some(true), Some(true), Some(2.0)));
        assert_eq!(c.underline, Some(wordcraft_doc::props::Underline::Double));
        // A field the user does change still applies.
        let Some(mut d) = Dialog::open("font", &mut app) else { panic!("no font dialog") };
        if let Dialog::Font { small_caps, .. } = &mut d {
            *small_caps = false;
        }
        apply_font(&mut app, &d);
        let c = app.session.doc.para_at(&wordcraft_doc::Pos::body(0, 0)).map(|p| p.props_of_char(0).clone()).unwrap_or_default();
        assert_eq!((c.small_caps, c.caps, c.size), (Some(false), Some(true), Some(14.0)));
    }

    /// #1178: Modify Style's font box is the ribbon's font box, so typing part of a name picks the
    /// installed family instead of storing the typed text.
    #[test]
    fn modify_style_font_box_finds_the_family() {
        use egui_kittest::kittest::{By, Queryable};
        let mut app = app_with("Example");
        app.dialog = Dialog::modify_style(&app, "Normal");
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
            move |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                if fonts {
                    show(app, &ctx);
                } else {
                    crate::theme::install_fonts_for(&ctx, false);
                    fonts = true;
                }
            },
            app,
        );
        h.run_steps(3);
        h.get(By::new().role(egui::accesskit::Role::TextInput).value(wordcraft_doc::styles::BODY_FONT)).focus();
        h.step();
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        h.event(key(egui::Key::A, egui::Modifiers::COMMAND));
        h.step();
        h.event(egui::Event::Text("aptos disp".into()));
        h.step();
        // Enter both picks the highlighted family and presses OK, as in the Font dialog.
        h.event(key(egui::Key::Enter, egui::Modifiers::NONE));
        h.run_steps(2);
        assert!(h.state().dialog.is_none(), "Enter pressed OK");
        let rc = h.state().session.doc.styles.resolve_char(Some("Normal"), &wordcraft_doc::CharProps::default());
        assert_eq!(rc.font, wordcraft_doc::styles::HEADING_FONT);
    }

    /// A dialog was pinned by its anchor, so dragging its title bar did nothing (#732).
    #[test]
    fn dragging_a_dialog_title_bar_moves_it() {
        let mut app = app_with("Some text");
        app.dialog = Dialog::open("paragraph", &mut app);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        for _ in 0..4 {
            h.step();
        }
        let id = egui::Id::new(("dialog", "Paragraph"));
        let before = h.ctx.memory(|m| m.area_rect(id)).expect("dialog is open");
        let screen = h.ctx.content_rect();
        assert!((before.center().x - screen.center().x).abs() <= 1.0, "opens centred: {before:?} in {screen:?}");
        let grab = egui::pos2(before.center().x, before.top() + 10.0);
        let drop = grab + vec2(-200.0, 120.0);
        let button =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        h.event(egui::Event::PointerMoved(grab));
        h.step();
        h.event(button(grab, true));
        h.step();
        h.event(egui::Event::PointerMoved(drop));
        h.step();
        h.event(button(drop, false));
        for _ in 0..4 {
            h.step();
        }
        let after = h.ctx.memory(|m| m.area_rect(id)).expect("dialog is still open");
        assert!((after.min.x - (before.min.x - 200.0)).abs() <= 1.0, "moved left: {before:?} -> {after:?}");
        assert!((after.min.y - (before.min.y + 120.0)).abs() <= 1.0, "moved down: {before:?} -> {after:?}");
    }

    /// #1885: the close control is the whole box at the title bar's right end, as on a Windows
    /// dialog, not only the ✕. A click 6 px from the window's right edge, mid title bar, closes
    /// the dialog; one just under the title bar leaves it open; a drag that starts on the box
    /// doesn't move the dialog. The box spans the title bar egui lays out.
    #[test]
    fn the_title_bar_close_box_is_the_whole_corner() {
        fn press(h: &mut egui_kittest::Harness<'_, WordApp>, from: egui::Pos2, to: egui::Pos2) {
            let button =
                |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            h.event(egui::Event::PointerMoved(from));
            h.step();
            h.event(button(from, true));
            h.step();
            if to != from {
                h.event(egui::Event::PointerMoved(to));
                h.step();
            }
            h.event(button(to, false));
            for _ in 0..4 {
                h.step();
            }
        }
        let mut app = app_with("Some text");
        app.dialog = Dialog::open("wordCount", &mut app);
        let mut h = app_harness(app);
        for _ in 0..4 {
            h.step();
        }
        let id = egui::Id::new(("dialog", "Word Count"));
        let before = h.ctx.memory(|m| m.area_rect(id)).expect("dialog is open");
        let bx = crate::window_close::close_rect(before, 1.0, crate::window_close::geometry(&h.ctx));
        let title = h.ctx.read_response(id.with("__title_click")).expect("egui's title bar").rect;
        assert!((bx.top() - before.top()).abs() <= 1.5 && (bx.bottom() - title.bottom()).abs() <= 1.5, "box {bx:?} spans the title bar {title:?}");
        assert!(bx.width() >= 1.5 * bx.height() && bx.right() + 1.5 >= before.right(), "a wide box at the right end: {bx:?} in {before:?}");
        let under = egui::pos2(before.right() - 6.0, bx.bottom() + 4.0);
        press(&mut h, under, under);
        assert!(h.state().dialog.is_some(), "a click under the title bar keeps the dialog");
        let at = egui::pos2(before.right() - 6.0, bx.center().y);
        press(&mut h, at, at + vec2(-150.0, 90.0));
        assert!(h.state().dialog.is_some(), "a drag from the box isn't a click");
        let after = h.ctx.memory(|m| m.area_rect(id)).expect("dialog is still open");
        assert!((after.min - before.min).length() <= 1.0, "the box isn't a drag handle: {before:?} -> {after:?}");
        press(&mut h, at, at);
        assert!(h.state().dialog.is_none(), "a click in the box, away from the X, closes the dialog");
    }

    fn app_harness(app: WordApp) -> egui_kittest::Harness<'static, WordApp> {
        egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        )
    }

    /// The Page Setup paper size as opened, in points, and the Paper size entry it shows.
    fn opened_paper(app: &mut WordApp) -> ((f32, f32), Option<&'static str>) {
        let Some(Dialog::PageSetup { paper, .. }) = Dialog::open("pageSetup", app) else { panic!("no page setup dialog") };
        let ppu = crate::options::unit().pt_per_unit();
        ((paper.0 * ppu, paper.1 * ppu), paper_entry(paper))
    }

    /// #1433: Page Setup's Paper size shows the named size the section has, in either
    /// orientation, and Custom size (None) for anything else.
    #[test]
    fn page_setup_reads_the_paper_size() {
        let mut app = app_with("Page");
        let sect = |app: &WordApp| wordcraft_engine::cmd::page::sect(&app.session);
        let ((w, h), entry) = opened_paper(&mut app);
        assert!((w - sect(&app).page_w).abs() < 0.01 && (h - sect(&app).page_h).abs() < 0.01, "{w}×{h}");
        assert_eq!(entry, wordcraft_geom::paper_name(w, h));
        assert!(entry.is_some(), "a new document has a named size");
        let _ = app.run("layout.size", json!({"name": "A4"}));
        let _ = app.run("layout.orientation", json!({"value": "landscape"}));
        let ((w, h), entry) = opened_paper(&mut app);
        assert!(w > h, "landscape shows the wide side as the width: {w}×{h}");
        assert_eq!(entry, Some("A4"));
        let _ = app.run("layout.size", json!({"width": 300.0, "height": 500.0}));
        assert_eq!(opened_paper(&mut app).1, None, "Custom size");
    }

    /// #1433: a custom width and height applied with OK set the section's size (before the
    /// orientation, so a wide custom size ends up landscape); an unchanged size doesn't run
    /// `layout.size`, and switching orientation alone only turns the page.
    #[test]
    fn page_setup_applies_a_custom_paper_size() {
        use egui_kittest::kittest::Queryable;
        let ppu = crate::options::unit().pt_per_unit();
        let size_steps = |app: &WordApp| app.session.undo_labels().iter().filter(|l| l.as_str() == "Size").count();
        let sect = |app: &WordApp| {
            let s = wordcraft_engine::cmd::page::sect(&app.session);
            (s.page_w.round(), s.page_h.round(), s.landscape)
        };
        // OK on an unchanged dialog leaves the size alone.
        let mut h = app_harness(app_with("Page"));
        let before = sect(h.state());
        h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
        h.run_steps(3);
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert!(h.state().dialog.is_none());
        assert_eq!((sect(h.state()), size_steps(h.state())), (before, 0), "no layout.size for an unchanged size");

        for ((w, ht), want) in [((400.0, 600.0), (400.0, 600.0, false)), ((800.0, 400.0), (800.0, 400.0, true))] {
            h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
            h.run_steps(2);
            if let Some(Dialog::PageSetup { paper, landscape, .. }) = h.state_mut().dialog.as_mut() {
                *paper = (w / ppu, ht / ppu);
                *landscape = w > ht;
            }
            h.run_steps(2);
            h.get_by_label("OK").click();
            h.run_steps(3);
            assert_eq!(sect(h.state()), want, "{w}×{ht}");
        }
        assert_eq!(size_steps(h.state()), 2);

        // Portrait again with the same paper: the dialog swaps width and height, which is no new size.
        h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
        h.run_steps(2);
        if let Some(Dialog::PageSetup { paper, landscape, .. }) = h.state_mut().dialog.as_mut() {
            *paper = (paper.1, paper.0);
            *landscape = false;
        }
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert_eq!(sect(h.state()), (400.0, 800.0, false));
        assert_eq!(size_steps(h.state()), 2, "turning the page isn't a new size");
    }

    /// #1433: the Paper group's own widgets: choosing A4 in Paper size fills Width and Height,
    /// Landscape swaps them, OK gives an A4 landscape section; typing a width wider than the
    /// height turns the orientation to Landscape and shows Custom size; choosing Custom size
    /// keeps the numbers and stays chosen.
    #[test]
    fn page_setup_paper_widgets_work_together() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::Queryable;
        let ppu = crate::options::unit().pt_per_unit();
        let mut h = app_harness(app_with("Page"));
        h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
        h.run_steps(3);
        let state = |h: &egui_kittest::Harness<'_, WordApp>| match &h.state().dialog {
            Some(Dialog::PageSetup { paper, landscape, .. }) => {
                ((paper.0 * ppu * 100.0).round() / 100.0, (paper.1 * ppu * 100.0).round() / 100.0, *landscape)
            }
            _ => panic!("no page setup dialog"),
        };
        let combo = |h: &egui_kittest::Harness<'_, WordApp>| h.get_by_role_and_label(Role::ComboBox, "Paper size:").value();
        assert_eq!(combo(&h).as_deref(), Some("Letter"));
        h.get_by_role_and_label(Role::ComboBox, "Paper size:").click();
        h.run_steps(3);
        h.get_by_label("A4").click();
        h.run_steps(3);
        assert_eq!(state(&h), (595.28, 841.89, false), "A4 fills the fields");
        assert_eq!(combo(&h).as_deref(), Some("A4"));
        h.get_by_label("Landscape").click();
        h.run_steps(3);
        assert_eq!(state(&h), (841.89, 595.28, true), "Landscape swaps them");
        assert_eq!(combo(&h).as_deref(), Some("A4"));
        h.get_by_label("OK").click();
        h.run_steps(3);
        let sect = wordcraft_engine::cmd::page::sect(&h.state().session);
        assert_eq!(((sect.page_w * 100.0).round() / 100.0, (sect.page_h * 100.0).round() / 100.0, sect.landscape), (841.89, 595.28, true));

        // Portrait A4 again; a width wider than the height turns it to Landscape, Custom size.
        h.state_mut().run("layout.orientation", json!({"value": "portrait"})).unwrap();
        h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
        h.run_steps(3);
        h.get_by_value("8.27\"").focus();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.event(egui::Event::Text("15".into()));
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        assert_eq!(state(&h), (1080.0, 841.89, true), "wider than tall: Landscape");
        assert_eq!(combo(&h).as_deref(), Some("Custom size"));

        // Back to A4, then Custom size: the numbers stay and so does the choice.
        h.get_by_role_and_label(Role::ComboBox, "Paper size:").click();
        h.run_steps(3);
        h.get_by_label("A4").click();
        h.run_steps(3);
        h.get_by_role_and_label(Role::ComboBox, "Paper size:").click();
        h.run_steps(3);
        h.get_by_label("Custom size").click();
        h.run_steps(3);
        assert_eq!(state(&h), (841.89, 595.28, true));
        assert_eq!(combo(&h).as_deref(), Some("Custom size"));
    }

    /// #1433: Page Setup checks the new size and margins together: a page its margins don't fit
    /// keeps the dialog open with a message and applies nothing; a smaller page with smaller
    /// margins applies (margins first, so no step is refused on the way).
    #[test]
    fn page_setup_refuses_margins_that_dont_fit_and_applies_smaller_ones_first() {
        use egui_kittest::kittest::Queryable;
        let ppu = crate::options::unit().pt_per_unit();
        let mut h = app_harness(app_with("Page"));
        let before = wordcraft_engine::cmd::page::sect(&h.state().session);
        let undo = h.state().session.undo_depth();
        h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
        h.run_steps(2);
        if let Some(Dialog::PageSetup { paper, .. }) = h.state_mut().dialog.as_mut() {
            *paper = (100.0 / ppu, 500.0 / ppu);
        }
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert!(
            matches!(&h.state().dialog, Some(Dialog::PageSetup { message, .. }) if message.contains("margins don't fit")),
            "stays open with a message"
        );
        assert_eq!((wordcraft_engine::cmd::page::sect(&h.state().session), h.state().session.undo_depth()), (before, undo), "nothing applied");

        if let Some(Dialog::PageSetup { top, bottom, left, right, .. }) = h.state_mut().dialog.as_mut() {
            (*top, *bottom, *left, *right) = (18.0 / ppu, 18.0 / ppu, 18.0 / ppu, 18.0 / ppu);
        }
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert!(h.state().dialog.is_none());
        let s = wordcraft_engine::cmd::page::sect(&h.state().session);
        assert_eq!((s.page_w.round(), s.page_h.round(), s.margin_left.round(), s.margin_top.round()), (100.0, 500.0, 18.0, 18.0));
    }

    /// Open Page Setup in `h`, set its paper and margins (points) and press OK.
    fn page_setup_ok(h: &mut egui_kittest::Harness<'_, WordApp>, (w, ht): (f32, f32), (t, b, l, r): (f32, f32, f32, f32)) {
        use egui_kittest::kittest::Queryable;
        let ppu = crate::options::unit().pt_per_unit();
        h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
        h.run_steps(2);
        if let Some(Dialog::PageSetup { paper, landscape, top, bottom, left, right, .. }) = h.state_mut().dialog.as_mut() {
            *paper = (w / ppu, ht / ppu);
            *landscape = w > ht;
            (*top, *bottom, *left, *right) = (t / ppu, b / ppu, l / ppu, r / ppu);
        }
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(3);
    }

    /// #1433: one OK in Page Setup is one undo step, whichever order its commands run in (the
    /// size first; the margins first; margins of 0 in between), and Undo restores the section.
    #[test]
    fn page_setup_ok_is_one_undo_step() {
        let sect = |h: &egui_kittest::Harness<'_, WordApp>| wordcraft_engine::cmd::page::sect(&h.state().session);
        // Size first, then orientation and margins.
        let mut h = app_harness(app_with("Page"));
        let (before, depth) = (sect(&h), h.state().session.undo_depth());
        page_setup_ok(&mut h, (400.0, 600.0), (36.0, 36.0, 36.0, 36.0));
        assert!(h.state().dialog.is_none());
        assert_eq!((sect(&h).page_w, sect(&h).margin_left), (400.0, 36.0));
        assert_eq!(h.state().session.undo_depth(), depth + 1, "one step");
        h.state_mut().run("edit.undo", json!({})).unwrap();
        assert_eq!(sect(&h), before, "one undo restores the section");

        // Neither size first nor margins first fits on the way: margins of 0 in between.
        h.state_mut().run("layout.margins", json!({"top": 72.0, "bottom": 72.0, "left": 250.0, "right": 250.0})).unwrap();
        let (before, depth) = (sect(&h), h.state().session.undo_depth());
        page_setup_ok(&mut h, (300.0, 900.0), (400.0, 400.0, 36.0, 36.0));
        assert!(h.state().dialog.is_none());
        let s = sect(&h);
        assert_eq!((s.page_w, s.page_h, s.margin_top, s.margin_left), (300.0, 900.0, 400.0, 36.0));
        assert_eq!(h.state().session.undo_depth(), depth + 1, "one step");
        h.state_mut().run("edit.undo", json!({})).unwrap();
        assert_eq!(sect(&h), before, "one undo restores the section");
    }

    /// #1433: a command the dialog runs that fails (here `layout.size`, refused by the second
    /// selected section's margins) shows its error, keeps the dialog open and leaves the
    /// document and the undo stack as they were.
    #[test]
    fn page_setup_shows_a_refused_command_and_applies_nothing() {
        let mut app = app_with("one");
        app.run("layout.break", json!({"kind": "nextPage"})).unwrap();
        app.run("text.insert", json!({"text": "two"})).unwrap();
        app.run("layout.margins", json!({"left": 150.0, "right": 150.0})).unwrap();
        // Both sections selected, the first one's settings in the dialog.
        app.run("select.all", json!({})).unwrap();
        let sel = &mut app.session.sel;
        std::mem::swap(&mut sel.anchor, &mut sel.focus);
        let doc = app.session.doc.sections().iter().map(|(_, x)| (*x).clone()).collect::<Vec<_>>();
        let depth = app.session.undo_depth();
        let mut h = app_harness(app);
        page_setup_ok(&mut h, (300.0, 500.0), (72.0, 72.0, 72.0, 72.0));
        assert!(
            matches!(&h.state().dialog, Some(Dialog::PageSetup { message, .. }) if message.contains("margins don't fit")),
            "stays open with the error"
        );
        let after = h.state().session.doc.sections().iter().map(|(_, x)| (*x).clone()).collect::<Vec<_>>();
        assert_eq!((after, h.state().session.undo_depth()), (doc, depth), "nothing applied");
    }

    /// #1433: Layout › Size › More Paper Sizes… opens Page Setup with Custom size selected.
    #[test]
    fn more_paper_sizes_opens_page_setup() {
        use egui_kittest::kittest::Queryable;
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 600.0))
            .build_ui_state(|ui, app: &mut WordApp| crate::ribbon::size_menu(ui, app), app_with("Page"));
        h.run_steps(2);
        h.get(egui_kittest::kittest::By::new().label_contains("More Paper Sizes…")).click();
        h.run_steps(2);
        assert!(matches!(h.state().dialog, Some(Dialog::PageSetup { paper_custom: true, .. })));
    }

    /// Layout › Size shows a checked Custom size entry when the section uses non-standard
    /// dimensions, and its inline Width and Height fields change the page size directly.
    #[test]
    fn size_menu_supports_inline_and_checked_custom_size() {
        use egui_kittest::kittest::{By, NodeT, Queryable};
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 700.0))
            .build_ui_state(|ui, app: &mut WordApp| crate::ribbon::size_menu(ui, app), app_with("Page"));
        h.run_steps(2);
        h.get_by_value("8.50\"").focus();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.event(egui::Event::Text("6".into()));
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        let sect = wordcraft_engine::cmd::page::sect(&h.state().session);
        assert_eq!((sect.page_w.round(), sect.page_h.round()), (432.0, 792.0));
        let checked: Vec<String> = h
            .query_all(By::new().predicate(|n| n.toggled() == Some(egui::accesskit::Toggled::True)))
            .filter_map(|n| n.accesskit_node().label())
            .collect();
        assert_eq!(checked.len(), 1);
        assert!(checked[0].contains("Custom size") && checked[0].contains("6\""), "{checked:?}");
    }

    /// #1320: Page Setup shows the section's vertical alignment, and OK applies a change.
    #[test]
    fn page_setup_dialog_sets_vertical_alignment() {
        use egui_kittest::kittest::Queryable;
        use wordcraft_doc::section::PageVAlign;
        let mut app = app_with("Some text");
        let _ = app.run("layout.verticalAlign", json!({"value": "bottom"}));
        app.dialog = Dialog::open("pageSetup", &mut app);
        assert!(matches!(app.dialog, Some(Dialog::PageSetup { valign: PageVAlign::Bottom, .. })), "shows the section's value");
        if let Some(Dialog::PageSetup { valign, .. }) = &mut app.dialog {
            *valign = PageVAlign::Justify;
        }
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        for _ in 0..4 {
            h.step();
        }
        assert!(h.query_by_label("Vertical alignment:").is_some(), "the dialog has the control");
        h.get_by_role_and_label(egui::accesskit::Role::Button, "OK").click();
        for _ in 0..4 {
            h.step();
        }
        assert_eq!(wordcraft_engine::cmd::page::sect(&h.state().session).valign, PageVAlign::Justify);
    }
}
>>>>>>> theirs
