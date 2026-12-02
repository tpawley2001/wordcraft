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

use wordcraft_doc::section::MultiplePages;
use wordcraft_engine::Password;
use wordcraft_engine::cmd::mailings::{FilterOp, FilterRule, SortKey};

use crate::WordApp;
use crate::options::MeasureExt;
use crate::theme::{Tokens, semibold};

mod asian_layout;
mod bookmarks;
mod building_blocks;
mod chrome;
pub mod define_number;
mod dispatch;
mod edit_links;
mod find;
pub mod find_duplicates;
mod font;
mod font_substitution;
mod forms;
mod mailings;
mod page_setup;
mod paragraph;
pub mod style_pane_options;
mod styles;
pub mod text_effects;

use bookmarks::bookmark_at_caret;
#[cfg(test)]
use bookmarks::bookmark_names;
pub use chrome::show;
pub(crate) use chrome::{
    block_behind, buttons, buttons_with_cancel, cancel_key_pressed, color_choices_field, color_field, color_menu, drag_by_title_bar, forget_nudge,
    ok_cancel_responses, release_keyboard,
};
pub(crate) use dispatch::search_results;
pub(crate) use find::swallow_shortcut_text;
pub use find::{FindExtra, FindTab, GoToWhat};
#[cfg(test)]
use find::{command_matches, goto_number};
pub use font::font_for_bullet;
#[cfg(test)]
use font::{apply_font, preview_size};
use font::{east_asian_char, font_props};
#[cfg(test)]
use forms::custom_value_preview;
pub use forms::{CellMarginsForm, CustomPropertiesForm, TableForm, table_grid_picker};
pub use mailings::{
    ADDRESS_PARTS, FieldPromptForm, FilterRow, NEW_LIST_FIELDS, RULE_COMPARISONS, RecipientFilter, WordFieldForm, answer_field_prompt,
    ask_before_update, ask_new_field, field_prompt, recipient_table, rule_params,
};
#[cfg(test)]
pub(crate) use mailings::{hold_rows, merge_order, recipient_list, visible_recipients};
pub(crate) use page_setup::PAPER_LABELS;
#[cfg(test)]
use page_setup::booklet_sheet_choices;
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
        /// Formatting a bullet for Define New Bullet (#2786): OK hands the font, size, bold,
        /// italic and colour back to that dialog instead of formatting the text, and Cancel goes
        /// back to it unchanged.
        #[serde(skip)]
        bullet: Option<Box<crate::dialogs_bullet::DefineBulletForm>>,
        /// Text Effects…: the Format Text Effects form its OK kept, applied with this dialog's
        /// OK, and the one open above this dialog.
        #[serde(skip)]
        effects: Option<Box<text_effects::TextEffectsForm>>,
        #[serde(skip)]
        effects_edit: Option<Box<text_effects::TextEffectsForm>>,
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
        /// Whether `left`, `right` and `first` are in characters (`2 ch`, `w:leftChars` and so
        /// on) rather than in the measurement unit (#6065).
        chars: [bool; 3],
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
        /// Asian Typography's Text alignment box (`w:textAlignment`): how characters of
        /// different sizes line up on a line.
        text_align: wordcraft_doc::props::TextAlignment,
        /// Mirror indents, don't add space between paragraphs of the same style, suppress line
        /// numbers, don't hyphenate (#512), automatically adjust right indent and snap to grid
        /// when a document grid is defined.
        opts: [bool; 6],
        /// Collapsed by default (#1745): only for an outline level other than body text.
        collapsed: bool,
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
        /// Replace All's result, in a message box over the dialog until OK, as in Word (#4414).
        notice: Option<String>,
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
    /// Home › Paragraph › Numbering › Set Numbering Value: the number the caret's list item
    /// shows, the rest of the list counting on from it.
    NumberingValue {
        value: u32,
        /// The number as opened: OK on an unchanged box changes nothing (a list numbered past
        /// the box's 100000 keeps its numbers).
        was: u32,
    },
    PageSetup {
        top: f32,
        bottom: f32,
        left: f32,
        right: f32,
        landscape: bool,
        /// Multiple pages (the whole document's): Mirror margins and Book fold turn left and right
        /// into inside and outside; `multiple_was` as opened (applied only if changed, #1836).
        multiple: MultiplePages,
        multiple_was: MultiplePages,
        /// The mode at the end of the previous frame, to spot the switch to Book fold.
        multiple_prev: MultiplePages,
        /// Sheets per booklet for a Book fold; 0 = all.
        sheets: u16,
        /// "Reverse book fold": a Book fold whose booklet reads right to left.
        reverse: bool,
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
        /// The gutter, header and footer as opened. OK sends only the ones that differ, so the
        /// other sections of a selection keep their own values and an unchanged distance isn't
        /// rounded through the measurement unit.
        gutter_header_footer_was: (f32, f32, f32),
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
        /// The link at the caret is being edited, not a new one added.
        edit: bool,
        /// That link holds a picture or field, so its text stays as it is.
        fixed_text: bool,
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
    /// Design › Page Color › Fill Effects…: the page's gradient or pattern background.
    FillEffects {
        fill: crate::format_background::DraftFill,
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
    /// Home › Styles gallery › Rename…: the style's new name. A custom style is renamed
    /// (`styles.rename`); a built-in one gets the name as its display name, as the Modify Style
    /// dialog's Name box gives it (`styles.modify`).
    RenameStyle {
        id: String,
        name: String,
        message: String,
        focus: bool,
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
    /// The document's missing fonts that can be downloaded, and how ([`crate::font_download`]).
    FontDownload {
        fonts: Vec<crate::font_download::Row>,
        /// "Don't show this again".
        dont_show: bool,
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
    /// Ctrl/Cmd+click on a link to a local document WordCraft opens (#6844): open `path`
    /// here? A document's link never opens a file the user hasn't seen named.
    OpenLinkedFile {
        path: String,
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
    /// Whether to update the fields of a document the user just opened whose fields are marked
    /// as out of date (`w:dirty`), as Word asks when it opens one (#6771): Update updates every
    /// story's fields, Don't Update keeps their stored results. Scripts opening it are never asked.
    UpdateFields,
    /// Mailings › Select Recipients / Edit Recipient List: a table of recipients to type or
    /// edit (field names on top), or a file to load instead (#240).
    RecipientList {
        fields: Vec<String>,
        rows: Vec<Vec<String>>,
        message: String,
        /// Filter and Sort (#778): applied with `mailings.filterRecipients` on OK.
        filter: RecipientFilter,
        /// Type a New List: the list is new, so its columns can be customized.
        new_list: bool,
        /// Customize Address List, while it is open over a new list.
        #[serde(skip)]
        customize: Option<Box<mailings::CustomizeColumnsForm>>,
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
    /// Mailings › Edit Recipient List › Find duplicates…: the duplicate records, grouped, each
    /// with a check box to leave it out of the merge.
    FindDuplicates(Box<find_duplicates::FindDuplicates>),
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
        /// The comparison (`mailings.rules`' `op`).
        op: String,
        value: String,
        then: String,
        els: String,
    },
    /// Mailings › Address Block: Insert Address Block (name format, company, postal address,
    /// country/region, preview).
    AddressBlock {
        form: Box<mailings::AddressBlockForm>,
    },
    /// Mailings › Greeting Line: Insert Greeting Line (salutation, name, punctuation, the greeting
    /// for invalid names, preview).
    GreetingLine {
        form: Box<mailings::GreetingLineForm>,
    },
    /// Mailings › Rules › Ask…, Fill-in…, Set Bookmark… and Next Record If…: Insert Word Field.
    WordField(Box<mailings::WordFieldForm>),
    /// The prompt box of a FILLIN or ASK field, on Update Field or right after one is inserted.
    FieldPrompt(Box<mailings::FieldPromptForm>),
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
    /// Right-click a citation › Edit Citation: its pages and the Suppress Author, Year and Title
    /// switches (`references.editCitation`).
    EditCitation {
        form: Box<crate::dialogs_refs::EditCitationForm>,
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
    /// Home › Paragraph › Asian Layout › Fit Text: the new width, points; `has` = the selection
    /// already has fit text (Remove is enabled).
    FitText {
        width: f32,
        has: bool,
    },
    /// Home › Paragraph › Asian Layout › Combine Characters: the characters (up to six), the font
    /// and size (as typed), and whether the selection is combined characters already (Remove).
    CombineCharacters {
        text: String,
        font: String,
        size: String,
        has: bool,
    },
    /// Home › Paragraph › Asian Layout › Two Lines in One: on, enclosed in brackets, the bracket
    /// pair (`round`, `square`, `angle`, `curly`), the selected text for the preview, and whether
    /// the selection is two lines in one already (Remove).
    TwoLinesInOne {
        on: bool,
        enclose: bool,
        pair: String,
        text: String,
        has: bool,
    },
    /// Home › Paragraph › Asian Layout › Horizontal in Vertical: Fit in one line, the selected text
    /// for the preview, and whether the selection has it already (Remove).
    HorizontalInVertical {
        fit: bool,
        text: String,
        has: bool,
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
    /// Design › Customize Colors… and Customize Fonts… (#1869).
    Themes(Box<crate::dialogs_themes::ThemeDialog>),
    /// File › Info › Properties › Advanced Properties › Custom: the document's custom
    /// properties (#2982).
    CustomProperties(Box<CustomPropertiesForm>),
    /// File › Info › Convert: confirms upgrading a document in Compatibility Mode to the current
    /// layout mode (`file.convert`).
    ConvertDocument,
    /// File › Info › Protect Document › Mark as Final: confirms marking the document as final,
    /// then marks it (`file.markAsFinal`) and saves it.
    MarkAsFinal,
    /// Table Design › Table Styles › (right-click a style) Set as Default: the "Default Table
    /// Style" question; "This document only" runs `table.setDefaultStyle`. `id` is the style's
    /// id, `name` its display name.
    DefaultTableStyle {
        id: String,
        name: String,
    },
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
    /// The Define New Bullet form a Font or Symbol dialog opened from it carries (#2786).
    fn bullet_form(&mut self) -> Option<crate::dialogs_bullet::DefineBulletForm> {
        match self {
            Dialog::Font { bullet, .. } => bullet.take().map(|b| *b),
            Dialog::Insert(i) => match i.as_mut() {
                crate::dialogs_insert::InsertDialog::Symbol(f) => f.bullet.take().map(|b| *b),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether the dialog blocks the rest of the window while it is open. As in Word for Mac
    /// (16.114.1, #3859), all are but those you keep working beside. Symbol opened from Define
    /// New Bullet picks the bullet for it, so it blocks the window as that dialog does (#2786).
    pub fn is_modal(&self) -> bool {
        use crate::dialogs_insert::InsertDialog;
        use crate::dialogs_refs::RefsDialog;
        match self {
            Dialog::Find { .. } | Dialog::InsertMergeField { .. } => false,
            Dialog::Insert(d) => !matches!(&**d, InsertDialog::Symbol(f) if f.bullet.is_none()),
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
            Dialog::NumberingValue { .. } => "numberingValue",
            Dialog::PageSetup { .. } => "pageSetup",
            Dialog::Link { .. } => "link",
            Dialog::Bookmark { .. } => "bookmark",
            Dialog::WordCount { .. } => "wordCount",
            Dialog::Zoom { .. } => "zoom",
            Dialog::BrowseObject { .. } => "browseObject",
            Dialog::Watermark { .. } => "watermark",
            Dialog::FillEffects { .. } => "fillEffects",
            Dialog::Phonetic { .. } => "phonetic",
            Dialog::NewStyle { .. } => "newStyle",
            Dialog::ModifyStyle { .. } => "modifyStyle",
            Dialog::UpdateStylePrompt { .. } => "updateStylePrompt",
            Dialog::RenameStyle { .. } => "renameStyle",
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
            Dialog::FontDownload { .. } => "fontDownload",
            Dialog::SaveChanges { .. } => "saveChanges",
            Dialog::OpenLinkedFile { .. } => "openLinkedFile",
            Dialog::UpdateFields => "updateFields",
            Dialog::DiscardRecovery { .. } => "discardRecovery",
            Dialog::RecipientList { .. } => "recipientList",
            Dialog::SelectTable { .. } => "selectTable",
            Dialog::InsertMergeField { .. } => "insertMergeField",
            Dialog::FindRecipient { .. } => "findRecipient",
            Dialog::FindDuplicates(_) => "findDuplicates",
            Dialog::MergeRecords { print: false, .. } => "mergeRecords",
            Dialog::MergeRecords { .. } => "printRecords",
            Dialog::FieldCode { edit: false, .. } => "fieldCode",
            Dialog::FieldCode { .. } => "editFieldCode",
            Dialog::MergeRule { rule, .. } if rule == "SKIPIF" => "ruleSkipIf",
            Dialog::MergeRule { .. } => "ruleIf",
            Dialog::AddressBlock { .. } => "addressBlock",
            Dialog::GreetingLine { .. } => "greetingLine",
            Dialog::WordField(f) => f.name(),
            Dialog::FieldPrompt(_) => "fieldPrompt",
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
            Dialog::EditCitation { .. } => "editCitation",
            Dialog::Review(d) => d.name(),
            Dialog::RecognizedFunctions { .. } => "recognizedFunctions",
            Dialog::CustomizeKeyboard { .. } => "customizeKeyboard",
            Dialog::CustomizeRibbon { .. } => "customizeRibbon",
            Dialog::Control { .. } => "controlProperties",
            Dialog::Enclose { .. } => "enclose",
            Dialog::FitText { .. } => "fitText",
            Dialog::CombineCharacters { .. } => "combineCharacters",
            Dialog::TwoLinesInOne { .. } => "twoLinesInOne",
            Dialog::HorizontalInVertical { .. } => "horizontalInVertical",
            Dialog::NoteOptions { .. } => "noteOptions",
            Dialog::Templates { .. } => "templates",
            Dialog::Organizer { .. } => "organizer",
            Dialog::StylePaneOptions { .. } => "stylePaneOptions",
            Dialog::CustomProperties(..) => "customProperties",
            Dialog::ConvertDocument => "convertDocument",
            Dialog::MarkAsFinal => "markAsFinal",
            Dialog::DefaultTableStyle { .. } => "defaultTableStyle",
            Dialog::FileConversion { .. } => "fileConversion",
            Dialog::Compatibility { .. } => "compatibilityChecker",
            Dialog::EditLinks { .. } => "editLinks",
            Dialog::FontSubstitution { .. } => "fontSubstitution",
            Dialog::Layout(d) => d.name(),
            Dialog::Themes(d) => d.name(),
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

    /// Insert › Link, holding the link at the selection when there is one.
    fn link(app: &WordApp) -> Dialog {
        let found = wordcraft_engine::cmd::insert::link_at_selection(&app.session);
        // A selection or link that can't be shown as one line of text (breaks, several
        // paragraphs, pictures or fields) shows a read-only placeholder and keeps its text.
        let fixed_text = match &found {
            Some(l) => l.has_objects,
            None => !wordcraft_engine::cmd::insert::selection_fits_one_line(&app.session),
        };
        let edit = found.is_some();
        let (url, text) = found.map_or_else(|| ("https://".to_string(), app.session.selected_text()), |l| (l.url, l.text));
        let text = if fixed_text { tl!("<<Selection in Document>>").to_string() } else { text };
        let tip = wordcraft_engine::cmd::insert::selected_link_tip(&app.session);
        Dialog::Link {
            url,
            text,
            kind: LinkKind::Web,
            email: String::new(),
            subject: String::new(),
            targets: None,
            pick: None,
            tip_opened: tip.clone(),
            tip,
            tip_edit: None,
            edit,
            fixed_text,
            focus: true,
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
        if let Some(d) = crate::dialogs_themes::open(name, app) {
            return Some(Dialog::Themes(Box::new(d)));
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
                    size: st.get("size").and_then(Value::as_f64).map(|v| crate::font_sizes::label(v, crate::i18n::current())).unwrap_or_default(),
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
                    bullet: None,
                    effects: None,
                    effects_edit: None,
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
                    sounds_like: app.session.find.sounds_like,
                    all_word_forms: app.session.find.all_word_forms,
                    match_diacritics: !app.session.find.ignore_diacritics,
                    match_kashida: !app.session.find.ignore_kashida,
                    match_alef_hamza: !app.session.find.ignore_alef_hamza,
                    more: app.session.find.wildcards
                        || app.session.find.match_prefix
                        || app.session.find.match_suffix
                        || app.session.find.ignore_punct
                        || app.session.find.ignore_space
                        || app.session.find.sounds_like
                        || app.session.find.all_word_forms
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
                notice: None,
                focus: true,
            },
            "insertTable" => {
                // Remembered dimensions, else Word's 2 x 5 with Auto fixed columns.
                let p = &app.session.prefs.insert_table;
                let autofit = if matches!(p.autofit.as_str(), "contents" | "window") { p.autofit.clone() } else { "fixed".into() };
                let col_width = if p.col_width.is_finite() && p.col_width > 0.0 { crate::options::length(p.col_width) } else { tl!("Auto").into() };
                Dialog::InsertTable { rows: p.rows.clamp(1, 1000), cols: p.cols.clamp(1, 63), autofit, col_width, remember: p.remember, error: None }
            }
            "numberingValue" => {
                let v = app.session.run("para.getNumberingValue", &json!({})).ok()?;
                let value = v.get("value").and_then(Value::as_u64)?.min(100_000) as u32;
                Dialog::NumberingValue { value, was: value }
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
                    multiple: app.session.doc.settings.multiple_pages(),
                    multiple_was: app.session.doc.settings.multiple_pages(),
                    multiple_prev: app.session.doc.settings.multiple_pages(),
                    sheets: app.session.doc.settings.book_fold_sheets,
                    reverse: app.session.doc.settings.book_fold && app.session.doc.settings.book_fold_reverse,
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
                    gutter_header_footer_was: (
                        sp.gutter / crate::options::unit().pt_per_unit(),
                        sp.header / crate::options::unit().pt_per_unit(),
                        sp.footer / crate::options::unit().pt_per_unit(),
                    ),
                    start: sp.start,
                    suppress_endnotes: sp.no_endnote == Some(true),
                }
            }
            "link" => Self::link(app),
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
            "fillEffects" => Dialog::FillEffects { fill: crate::format_background::DraftFill::from_doc(&app.session.doc) },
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
            "fitText" | "twoLinesInOne" | "horizontalInVertical" | "combineCharacters" => asian_layout::open(name, app),
            "pasteSpecial" => Dialog::paste_special(app, &json!({})),
            "renameDocument" => Dialog::RenameDocument { name: app.title_stem(), message: String::new(), focus: true },
            "about" => Dialog::About { tab: 0 },
            "fontDownload" => crate::font_download::open(app),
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
                        new_list: false,
                        customize: None,
                    }
                } else {
                    let fields: Vec<String> = NEW_LIST_FIELDS.iter().map(ToString::to_string).collect();
                    let rows = vec![vec![String::new(); fields.len()]];
                    Dialog::RecipientList {
                        fields,
                        rows,
                        message: String::new(),
                        filter: RecipientFilter::default(),
                        new_list: true,
                        customize: None,
                    }
                }
            }
            "insertMergeField" => {
                let fields = app.session.merge.headers.clone();
                Dialog::InsertMergeField { field: fields.first().cloned().unwrap_or_default(), fields }
            }
            "findDuplicates" => Dialog::FindDuplicates(Box::new(find_duplicates::FindDuplicates::open(app))),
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
                    op: "=".into(),
                    value: String::new(),
                    then: String::new(),
                    els: String::new(),
                }
            }
            "addressBlock" => Dialog::AddressBlock { form: Box::default() },
            "greetingLine" => Dialog::GreetingLine { form: Box::default() },
            "ruleAsk" | "ruleFillin" | "ruleSet" | "ruleNextIf" => {
                let rule = match name {
                    "ruleAsk" => "ASK",
                    "ruleFillin" => "FILLIN",
                    "ruleSet" => "SET",
                    _ => "NEXTIF",
                };
                Dialog::WordField(Box::new(mailings::WordFieldForm::read(rule, app)))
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
            "editCitation" => match crate::dialogs_refs::EditCitationForm::read(app) {
                Some(form) => Dialog::EditCitation { form: Box::new(form) },
                None => {
                    app.status(tl!("Put the caret in a citation first."));
                    return None;
                }
            },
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

pub mod dialogs_bullet;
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
pub mod dialogs_themes;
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
mod tests_find_format;
#[cfg(test)]
mod tests_font_opentype;
#[cfg(test)]
mod tests_font_spacing;
#[cfg(test)]
mod tests_font_underline;
#[cfg(test)]
mod tests_goto_location;
#[cfg(test)]
mod tests_insert_table;
#[cfg(test)]
mod tests_kashida_align;
#[cfg(test)]
mod tests_link_selection;
#[cfg(test)]
mod tests_mailing_blocks;
#[cfg(test)]
mod tests_new_address_list;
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
mod tests_para_text_alignment;
#[cfg(test)]
mod tests_paste_special_link;
#[cfg(test)]
mod tests_table_props;
#[cfg(test)]
mod tests_text_effects;
#[cfg(test)]
mod tests_zoom;

#[cfg(test)]
#[path = "dialogs/tests_sections.rs"]
mod tests_sections;
