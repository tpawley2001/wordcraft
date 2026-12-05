# Typing parity with Word

> **Last updated:** 2026-12-01 · **Change:** trivial (Left/Right and Ctrl+Left/Right step over tracked text No Markup, Simple Markup or Original hides, #8268; earlier: Ctrl+Left/Right and Ctrl+Backspace/Delete take a word with a typographic apostrophe, `l’anno`, whole, #6588, from storytold/wordcraft#6897; earlier: a typographic apostrophe is part of the word at the caret for character formats, double-click and the thesaurus, #6517, from storytold/wordcraft#6520)

> **Last updated:** 2026-11-20 · **Change:** trivial (P0753: Left/Right, Shift+Left/Right and Ctrl+Left/Right step over bookmark, comment-range and permission markers in one keypress, as in Word; Backspace, Delete, Ctrl+Backspace and Ctrl+Delete remove the visible text and keep every marker (from storytold/wordcraft#6220). Readiness estimates unchanged; earlier: P0767: whole paragraphs pasted in front of a bookmarked paragraph (a heading's hidden _Toc/_Ref bookmark) go in front of its bookmarks, so the paragraph keeps them, as in Word (from storytold/wordcraft#5435). Readiness estimates unchanged; earlier: P0765: Paste: a table pasted over a selection of table cells (cells copied from a spreadsheet, say) fills those cells from the top-left one, adding rows below as needed, as Word's Overwrite Cells does, instead of nesting a small table in the first cell; a caret in one cell still nests the table, and Merge Formatting overwrites the same way (from storytold/wordcraft#5738). Readiness estimates unchanged)

> **Last updated:** 2026-11-20 · **Change:** trivial (P0753: Left/Right, Shift+Left/Right and Ctrl+Left/Right step over bookmark, comment-range and permission markers in one keypress, as in Word; Backspace, Delete, Ctrl+Backspace and Ctrl+Delete remove the visible text and keep every marker (from storytold/wordcraft#6220). Readiness estimates unchanged; earlier: P0712: a named function keeps its argument's visible parentheses through equation build-up, conversion and DOCX save, as in Word, #4674. Readiness estimates unchanged; earlier: P0666: with Track Changes on, Delete Rows and Delete Table mark each row a tracked deletion (`w:trPr/w:del`) under the text's revision; Accept removes the rows (and a table left without rows), Reject keeps them, and Accept on a selection takes a row's deletion only when the selection covers the row or the caret is in it, as in Word (#4647). Readiness estimates unchanged)

> **Last updated:** 2026-11-16 · **Change:** trivial (P0656: Correct TWo INitial CApitals uses the word’s spelling language and accepts only known corrected words or active AutoCorrect replacements; DMs stays as typed, while THe and TWo are corrected (#4248, #4829). Readiness estimates unchanged; earlier: a paragraph break pasted over tracked text survives Accept All, #4530; earlier: a list item that changes level drops its direct indent and takes the new level's indents, as in Word, #4287)

> **Last updated:** 2026-11-16 · **Change:** trivial (P0650: Enter keeps a selected picture or shape; line, page and column breaks go before it and keep it selected (#4126, from storytold/wordcraft#4188). Readiness estimates unchanged; earlier: a list item that changes level drops its direct indent and takes the new level's indents, as in Word, #4287; earlier: P0638: Ctrl+Enter (Cmd+Enter on macOS) at paragraph end adds an empty paragraph after the page break and moves the caret there; ribbon Page Break uses the same command behavior. Mid-paragraph and table-cell insertion stay unchanged. Readiness estimates unchanged)

> **Last updated:** 2026-11-14 · **Change:** trivial (P0517: applying a paragraph style clears direct paragraph formatting and a direct bullet or number.)

> **Last updated:** 2026-11-14 · **Change:** trivial (P0513: Change Case preserves words in capitals and follows Word’s word and sentence boundaries; earlier: P0516: underline shortcuts and exclusive font effects follow Word; earlier: P0514: Ctrl+Space and Clear All Formatting keep highlighting; Ctrl+Space also removes the character style and Ctrl+Q a directly applied bullet or number, as measured in Word. Readiness estimates unchanged. Earlier: P0511: Select Sentence, F8 and Delete Previous Sentence recognize closing quotes/brackets, tabs, line breaks and terminator runs. Readiness estimates unchanged)


> **Last reviewed:** 2026-10-11 · **Last updated:** 2026-11-21 · **Change:** minor (Numbering continues the matching list above past plain paragraphs; Restart at 1 and Set Numbering Value carry the rest of the list, #5245; earlier: German text: smart quotes „…“ / «…» when typing and in AutoFormat Now, the apostrophe ’, and German abbreviations and ordinals that don't end a sentence, #735, from storytold/wordcraft#2664; earlier: File › Options › Proofing › Space between sentences: one space, two spaces or don't check, so two spaces after a sentence need not be marked, #5648)

What Word does when you type, observed black-box (same keystrokes typed into Word and
WordCraft, results read back paragraph by paragraph) and pinned by tests in
`crates/engine/src/tests/typing.rs`. When typing behaviour changes, change it here and in the
tests together. Line breaking and pagination are in [`layout-parity.md`](layout-parity.md); the
overall picture is in [`target-app-parity.md`](target-app-parity.md).

## Page Break (Ctrl+Enter / Cmd+Enter)

As in Word 2013 and later, `text.pageBreak`, `insert.pageBreak`, `insert.blankPage` and
Layout › Breaks › Page give the break a paragraph of its own: the paragraph is split before
and after it (at its start only after it, at its end an empty paragraph follows), and the
caret goes on at the start of the paragraph after it, on the next page, so one Enter starts a
line there. A selection is replaced first and counts from its start. The paragraphs split off
keep the paragraph's formatting, as Enter does. In a table cell, a header, footer, note or
text box, and in a one-line content control, the break stays inside the paragraph. Backspace
and Delete by the break join paragraphs as usual. Insertion and the splits form one undo
step; tracked, the break and both marks are insertions. Repeated presses each start another
page. Files with a break inside a paragraph are read and laid out as before. Regressions: `tests/page_break_caret.rs`, `tests/typing.rs`, and the
UI test `mod_enter_moves_the_caret_to_the_next_page`.

## Additional editing command: Delete Previous Sentence (#3693)

`text.deleteSentenceBack` is a WordCraft extension requested for Ctrl+Shift+Backspace
(Cmd+Shift+Backspace on macOS), not an observed Word default. It deletes from the caret
back to the start of its sentence; at the start of a sentence it deletes the previous
sentence, including its trailing spaces. It uses the same boundaries as Select Sentence
(`.`, `!`, `?` runs, closing `”`, `)` and `]`, then spaces, tabs or line breaks).
Select Sentence (Ctrl+click) and F8 share these boundaries, including closers without a following space (`sentence_bounds_word::closing_quotes_and_brackets_end_the_sentence`, `a_closer_ends_the_sentence_even_without_a_space`, `tabs_and_line_breaks_after_the_end_belong_to_the_sentence`, `terminator_runs_abbreviations_and_quotes_as_word`).
An existing selection is deleted normally. At the start of a paragraph or table cell it
does nothing: paragraph marks and cell boundaries are preserved. Deletion uses the normal
undo, tracked-changes and protection paths. The shortcut can be reassigned in Customize Keyboard.

Evidence: `crates/engine/src/tests/typing.rs::delete_previous_sentence_respects_caret_boundaries_and_unicode`,
`delete_previous_sentence_keeps_paragraph_boundaries_and_deletes_selections`,
`delete_previous_sentence_tracks_changes_and_respects_read_only`,
`delete_previous_sentence_does_not_cross_a_table_cell_boundary`, and
`crates/ui-egui/src/keys/tests.rs::delete_previous_sentence_shortcut_dispatches_and_can_be_reassigned`.

## Finding smart-quoted text (#5388)

Ordinary Find and Replace treat a keyboard apostrophe (`'`) as a straight or typographic single quote (`‘`, `’`), so a search for `Tau'va` finds `Tau’va` typed with smart quotes. Partial queries, case options and whole-word matching still apply. Wildcards, regular expressions, literal searches (`special: false`) and numeric character codes such as `^u39` remain exact. A curly-quote query also stays exact, and the modifier-letter apostrophe `ʼ` is distinct. Replacement `^&` keeps the original matched spelling. This behavior is covered by original engine and CLI/MCP controls; no fresh Word or native desktop comparison is claimed.

## Smart quotes in Replace with (#7307)

With AutoFormat As You Type's smart quotes on, a `"` or `'` typed in Replace with is inserted curly by the typing rule: the character before the match decides (or the replacement's own text before the quote, or in Replace All the previous match's replacement when it touches). A quote given by code (`^034`, `^039`, `^u34`) or escaped in a wildcard replacement stays straight; so does a typed quote with smart quotes off, with a regular expression, or with special characters off. A match that already is the replacement with a curly quote of the same kind is left and not counted, so a deliberate `’90s` stays. Pinned by `tests/find_apostrophes.rs`; not compared with Word again. The quotes are English ones whatever the text's language.



## Reset formatting shortcuts (P0514)

Measured in Microsoft 365 Word through its object model. Ctrl+Space (`format.resetChar`)
removes direct character formatting and the character style (Emphasis, Strong) but keeps
highlighting and hyperlinks. Ctrl+Q (`para.reset`) returns the paragraph to its style's
alignment, indents, spacing, tabs, borders and shading and removes a directly applied bullet or
number; the paragraph style stays. Clear All Formatting (`format.clear`) also keeps highlighting.
Regressions: `crates/engine/src/tests/reset_formatting_word.rs`.
## Equation nesting (#3618)

Equation structure insertion, typing and caret-triggered build-up share a conservative nesting budget derived from the existing math-reader limit. Empty and hidden arguments reserve room for later text. Matrices and lists of arguments use extra budget for their native-format arrays, and enclosing table cells reduce the available budget. A request that would grow beyond the limit returns an error before committing its candidate tree. Refusal preserves content, the math caret, document revision and undo/redo history, including build-up during otherwise pure navigation. Existing deeper equations may be made shallower; property-only edits remain available. Parser grammar and import limits are unchanged. These are engine safety bounds, with no new native Word comparison.

## Highlight shortcut (#4085)

On Windows/Linux, Ctrl+Alt+H toggles the last chosen highlighter colour (yellow in a
new session). If every character in the formatting target already has that colour,
it applies explicit No Color; otherwise it applies the chosen colour to the target.
Choosing another colour applies it, and choosing No Color makes that the current choice.
Explicit `format.highlight {"color": ...}` remains an idempotent setter; omitting `color`
uses the toggle. Ribbon and mini-toolbar colour buttons remain setters, not toggles.
The highlight decision checks the complete target, including mixed colours after 10,000 runs;
formatting-state queries retain their existing sampling limit. Fully selected paragraph marks
(including whole cells and empty paragraphs) participate in that decision; partial text
columns ignore marks outside the selected range. Palette state is outside document undo; the formatting itself is undoable.
Highlighting formats the selection only: with a caret, even inside a word, it sets the
colour for what is typed next and leaves the word alone, as in Word (#4086; Bold and other
character formats still take the word at the caret).
The word at the caret, for Bold and the other character formats and for double-click,
takes a typographic apostrophe (`’`, as AutoCorrect types it) like a straight one, also at
either end: `don’t`, `dogs’` and `’tis` are whole words, while a hyphen still ends one
(`well-known`). The thesaurus looks up that word without the quotes around it (`‘good’` is
`good`), and a chosen synonym replaces it and keeps them. Observed in Word for Windows on #6517;
pinned in `crates/engine/src/tests/typographic_apostrophe.rs`. Ctrl+arrow word moves are unchanged.

Regressions: `highlight_shortcut_toggles_the_last_colour` and
`highlight_toggle_handles_mixed_inherited_and_pending_formatting`. Synthetic command/key
qualification, with additional large-selection, non-mutating preview, whole-cell mark,
empty-paragraph mark and partial-column controls. Native Word comparison has not been
performed for this change.

## Sample text (#1067)

Enter at the end of a paragraph containing exactly `=rand()` or `=lorem()` replaces
the formula with five paragraphs of three sentences and leaves the caret in a following
empty paragraph. `=rand(p)` / `=lorem(p)` set the paragraph count; `(p,s)` sets both
counts. WordCraft accepts integers from 1 to 200 for each count; if either parameter
is invalid or outside that range, both revert to 5/3. Other text, a selection or Enter
inside the formula follows ordinary Enter behaviour. The English text is original to
WordCraft; lorem ipsum uses traditional pseudo-Latin. This implements the issue's
requested defaults; the exact numerical limits have not been compared in Word.

The replacement and its paragraph breaks are one undo step. Typing and paragraph
formatting use the existing editing primitives. Tests: `sample_text_formulas_expand_on_enter`,
`sample_text_invalid_parameters_use_defaults`, `sample_text_requires_an_exact_paragraph_and_caret_at_end`,
`sample_text_preserves_typing_and_paragraph_formatting`, `sample_text_replacement_tracks_changes`.

## Collapsed headings (#1745)

A heading (a paragraph with an outline level) can be "Collapsed by default" (Paragraph dialog,
`para.collapsed`, the fold arrow beside it, or the heading context menu): it then hides everything
after it up to the next heading of its level or higher. Word-checked in Word for Mac 16.113.4
(2026-10-15 and 2026-10-16) unless marked.

| Keys | Word's result | Test |
|---|---|---|
| End, Right at the end of a collapsed heading, then `X` | the caret goes to the start of the next heading shown: `XNext` | `arrows_skip_what_a_collapsed_heading_hides` |
| Left at the start of that heading; Down/Up, Ctrl+Down/Up, Word Right, Shift+Right across the fold | skip the hidden text both ways, Left landing at the heading's end even when the last hidden paragraph is empty (WordCraft; Word for Mac checked for Right only) | `arrows_skip_what_a_collapsed_heading_hides`, `left_across_a_collapsed_heading_fold_ending_in_an_empty_paragraph_lands_at_its_end` |
| Typing at the end of a collapsed heading | the heading stays collapsed | `typing_at_the_end_of_a_collapsed_heading_keeps_it_collapsed` |
| Enter at the end of a collapsed heading | only expands it: no new paragraph, the caret stays at the heading's end; the next Enter splits as usual | `enter_at_the_end_of_a_collapsed_heading_only_expands_it` |
| Delete at the end of a collapsed heading | the first press only expands it; the second joins the next paragraph | `delete_at_the_end_of_a_collapsed_heading_first_expands_it` |
| Backspace at the start of the paragraph after a fold | the first press only expands the heading; the second joins | `backspace_after_a_collapsed_heading_first_expands_it` |
| Find landing in hidden text | expands the heading to show the match. WordCraft does the same for Go To, `select.text` and `caret.set` (not checked in Word); Undo folds it again (Word's Undo doesn't restore the folded display; ours does) | `find_and_selection_commands_open_a_collapsed_heading` |
| Pasting paragraphs at the end of a collapsed heading | WordCraft: the heading opens first, so the pasted text and the caret show (not checked in Word) | `pasting_paragraphs_into_a_collapsed_heading_opens_it` |
| Select All, Delete | deletes the hidden text too | — |

Outline view shows collapsed headings expanded, as in Word.

## Lists

Bullets and Numbering decide whether to toggle off from the selected paragraphs' effective numbering, including numbering inherited from a paragraph style or its `basedOn` chain. An explicit `numId=0` override remains unlisted until a list is applied. The effective list level and any level override determine the list kind, including an explicitly requested gallery kind. Toggling preserves custom styles, including a ListParagraph style that supplies numbering, list definitions and paragraphs outside the selection. A directly applied list still clears the automatic ListParagraph style. Original command and DOCX round-trip tests cover this narrow case related to #3459; it is not a new Word UI measurement. Tests: `toggle_style_inherited_list_off_preserves_other_paragraphs_and_round_trips`, `explicit_list_off_override_is_not_toggled_off_again`, `list_toggle_uses_effective_level_and_override`, `list_paragraph_style_survives_inherited_toggle_off`, `direct_list_toggle_still_clears_the_automatic_list_paragraph_style`.

| Keys | Word's result | Test |
|---|---|---|
| `* item` Enter Enter `text` | the second Enter ends the list; `text` is a **Normal** paragraph (no list indent left behind) | `enter_twice_after_a_list_item_ends_the_list`, `the_paragraph_after_a_list_is_normal_text` |
| … Enter ×3, ×4 | each further Enter adds a blank Normal paragraph (never swallowed) | `more_enters_after_a_list_make_blank_paragraphs` |
| Enter on an empty **nested** item | moves it up one level; only a top-level empty item leaves the list. The same when the list comes from the paragraph style (List Number 2 in a Word file, #2143) | `enter_on_an_empty_nested_item_moves_it_up_a_level_first`, `enter_on_an_empty_item_numbered_by_its_style_moves_it_up_a_level` |
| `* ` Enter (nothing typed) | list cancelled, Normal paragraph | `enter_right_after_starting_a_list_cancels_it` |
| Tab / Shift+Tab at the start of an item | demote / promote | `shift_tab_and_tab_change_list_levels` |
| Change List Level, Tab or Shift+Tab on an item with a direct indent (ruler drag, pasted block, a Word file's `w:ind`) | the direct left, hanging and first-line indent is dropped and the item takes the new level's indents (#4287) | `changing_a_list_level_drops_a_direct_indent` |
| Tab with a whole paragraph (or several paragraphs) selected | indents the paragraph(s) by one default tab stop; the text stays. A partial selection inside one paragraph is replaced by a tab character | `tab_with_a_whole_paragraph_selected_indents_it`, `tab_with_a_partial_selection_still_inserts_a_tab` |
| Backspace at the start of an item | 1st: number removed, indent kept; 2nd: Normal paragraph — **not** joined to the one above | `backspace_at_the_start_of_an_item_removes_the_number_then_the_indent` |
| Enter mid-item / at item start | splits the item / inserts an empty item above | `enter_in_the_middle_or_at_the_start_of_an_item` |
| Shift+Enter in an item | line break inside the same item | `shift_enter_stays_inside_the_list_item` |
| Paste: Keep Text Only `A`, empty line, `B` into an empty item | three paragraphs `A`, empty, `B`: pasted paragraph breaks are text, not Enter (they never end the list) | `plain_text_paste_keeps_an_empty_paragraph_in_a_list` |
| `* ` `- ` `1. ` `1) ` `a. ` `a) ` `A. ` `i. ` `I. ` + text | bullet, dash bullet, 1. 1) a. a) A. i. I. lists | `list_autoformat_triggers` |
| `- ` typed at the start of an already-written paragraph (checked in Word for Windows, 2026-10-21) | still becomes a list item; the rest of the paragraph's text is kept after it, not only when the trigger is the whole paragraph | `list_autoformat_triggers_in_front_of_existing_text` |
| `> ` `-> ` `=> ` + text | bulleted list with an arrow bullet (➢ ➔ ⇨; Word takes them from a symbol font, we use the Unicode arrows) ¹ | `arrow_bullets` |
| `1. ` after other text | a new list restarting at 1 (never continues an earlier list) | `typing_1_dot_starts_numbering_again` |
| Heading 1 `One`, Heading 2 `Two`, Heading 1 `Three`, the caret in `Three`, Multilevel List › the "1 / 1.1 / 1.1.1" heading list, then at the end Enter, Heading 2, `Four` Enter `Body` | One = 1, Two = 1.1, Three = 2, styles kept; the new Heading 2 is numbered 2.1 by itself (the heading styles carry the list); `Body` (Normal) stays unnumbered | `a_new_heading_after_a_heading_linked_list_is_numbered` |
| `1. One` Enter Enter `Between` Enter `Two`, Numbering (also Bullets, Multilevel List) | `Two` continues the list above as **2.**, past the plain paragraph, and the next item numbered the same way is 3.; right after a list item it continues whatever list that is. Across a gap only a list that looks like the button's kind is continued (the plain Numbering button continues 1. 2. 3., not `a)`), and a heading numbered by its style in between is the nearest list, so numbering after it starts again at 1. (WordCraft's rule, #5245; not yet compared with Word) | `numbering_after_a_plain_paragraph_continues_the_list_above`, `numbering_across_a_gap_needs_a_matching_list_and_stops_at_a_numbered_heading` |
| Restart at 1, or Set Numbering Value… (Numbering menu), on an item | that item starts at 1 (or the value typed, 0–100000) and every later item of the same list counts on from it, past plain paragraphs in between, to the end of the story; items numbered by their paragraph style move with it and keep their level. The levels above a nested item keep counting. Set Numbering Value is greyed out where the caret's item shows no number (WordCraft's rule, #5245; not yet compared with Word) | `restart_at_1_carries_the_rest_of_the_list`, `set_numbering_value_numbers_from_any_value_and_the_list_counts_on` |
| Numbering on a Heading 1 | "1. One", still Heading 1 | `numbering_a_heading_keeps_the_heading_style` |
| Numbering over lines that already start with a typed label (`1. alpha`, `2. beta`; also `1)`, `a.`, `a)` and a paragraph starting with spaces; checked in Word for Windows, 2026-11-08) | the typed label the list repeats is removed, so the items read `alpha`, `beta` with the list's own numbers; a label the list does not give that paragraph (a jump such as `5.` after `1.`, `2.` where the list says `1.`, a lone `2.`) stays as text, and a version number such as `1.2.3.` is not a label | `numbering_removes_the_typed_numbers_it_repeats`, `numbering_removes_typed_paren_dot_and_letter_labels`, `numbering_keeps_a_typed_number_the_list_does_not_give` |
| Bullets over lines with a typed label (checked in Word for Windows, 2026-11-08) | the typed text stays: Word keeps `- alpha` as `- alpha` and also keeps a typed `1.` there | `bullets_keep_typed_labels` |
| A paragraph holding only its typed label (`1.`), or no space after it (`1.Foo`) | stays as text; nothing is removed | `numbering_leaves_paragraphs_without_a_usable_label_alone` |
| Undo after Numbering over typed labels | one step: the typed labels and the list both come back | `undo_after_numbering_puts_the_typed_numbers_back` |
| Track Changes on, Numbering over a typed label | the label is marked deleted, so Reject All brings it back | `numbering_strips_a_typed_label_as_a_tracked_deletion` |
| Numbering over typed labels with the caret or a selection after them | the caret and selection stay on the same text | `the_caret_stays_on_its_text_after_the_typed_label_is_removed`, `a_selection_after_the_typed_label_moves_with_the_text` |
| The "1 / 1.1 / 1.1.1" heading list with a caret or a selection | paragraphs already in a Heading style keep their style and level; every other paragraph style (Normal, Quote, Title…) becomes Heading 1. One H1 / Body / Two H2 → 1, Body H1 "2", Two H2 "2.1"; Two H2 + Three H3 with no Heading 1 above → 1.1, 1.1.1; caret in a Heading 2 → stays Heading 2 "1.1"; Normal alone → Heading 1 "1" (checked in Word for Mac, 2026-10-16) | `a_heading_preset_keeps_headings_and_makes_other_paragraphs_heading_1`, `a_heading_preset_on_a_lone_normal_paragraph_makes_it_heading_1` |
| Undo after a heading list | one step: paragraph styles and the heading styles' numbers come back | `undo_takes_a_heading_preset_back_in_one_step` |
| A paragraph whose numbering was switched off, then Heading 2 from a heading-linked list | numbered (1.1) by the style | `applying_a_numbered_heading_style_numbers_the_paragraph` |
| A paragraph with direct indents, alignment, spacing, line spacing, keeps, tabs, a border, shading, an outline level or a bullet/number from the Bullets/Numbering buttons, then a paragraph style (Heading 1, Normal, Quote, any) | the paragraph is as the style defines it: all direct paragraph formatting and the direct list go; a drop cap stays; a character style leaves it alone (Microsoft 365 Word, 2026-11-14) | `tests/apply_style_resets_para.rs` |
| `1. ` typed in a Heading 1 (also `a) ` in a Heading 2, `1. ` in a Subtitle) | numbered, the style kept; only body text becomes List Paragraph (checked in Word for Mac, 2026-10-15) | `typing_1_dot_in_a_heading_keeps_the_heading_style` |
| `---` or `+--+--+` Enter in a heading numbered by a heading-linked list, at the top of the document or below another paragraph | stays text, with no border or table, and the heading keeps its number, as in a paragraph numbered directly (WordCraft's rule; not compared with Word) | `border_and_table_lines_stay_text_in_a_style_numbered_heading` |
| ⌘Z right after an AutoFormat | undoes only the AutoFormat (`* ` comes back as text) | `undo_right_after_autoformat_undoes_only_the_autoformat` |

## Undo

| Keys | Word's result | Test |
|---|---|---|
| type, select some of it, type over it | two undo steps: the first ⌘Z brings the selected text back (still selected), the second removes the typing. Uninterrupted typing stays one step | `typing_then_selecting_then_typing_are_two_undo_steps` |
| ⌘B with nothing selected, ⌘Z, type | the text isn't bold (Undo takes the waiting caret formatting back too); ⌘Y brings it back | `undoing_bold_at_the_caret_turns_bold_typing_off_again` |
| ⌫ at the start of the document, or typing nothing | nothing happens: no undo step is added, the document is not marked edited, and the redo stack survives ³ | `backspace_at_the_start_of_the_document_is_not_an_edit`, `a_command_that_changes_nothing_is_not_an_edit`, `a_no_op_command_keeps_the_redo_stack` |
| ⌫ right after a floating shape's anchor at the paragraph start (In Front of Text, Square…) | joins the paragraph above and keeps the shape; the anchor is not a character to delete (checked in Word for Windows, #4592) | `backspace_after_a_floating_shape_anchor_joins_paragraphs_and_keeps_the_shape` |

³ Not re-observed side by side in Word for this change: Word's undo list does not grow when a
key changes nothing, and the document is not marked edited. The gap was found by the read-only
audit, which measured WordCraft's own history.

## Paste

| Keys | Word's result | Test |
|---|---|---|
| Paste (⌘V) of plain text with several lines from another program, in the middle of a right-to-left paragraph | pasted as Keep Text Only pastes it: every line becomes a paragraph formatted like the paragraph it lands in (direction, style, alignment, indents, list), and so does the text after the caret. One ⌘Z takes the whole paste out ² | `plain_text_paste_gives_every_line_the_formatting_of_its_paragraph` |
| … with empty lines, or a line break at the end | each empty line is an empty paragraph with that formatting too, in a list an empty item. The text takes the formatting before the caret (bold there makes it bold) ² | `plain_text_paste_keeps_empty_lines_as_paragraphs`, `plain_text_paste_keeps_an_empty_paragraph_in_a_list` |
| Paste Formatting (Ctrl/⌘+Shift+V) | pastes the formatting picked up with Ctrl/⌘+Shift+C (or the Format Painter) onto the selection, again on every press until the next Ctrl/⌘+Shift+C or Format Painter pick replaces it; the target keeps its own hyperlink and tracked-change marks. With no formatting picked up it pastes the clipboard as Keep Text Only, as in Word for Windows, so the text takes the formatting where it lands. Ctrl/⌘+Shift+C does not arm the Format Painter brush. On the web the browser's paired Paste event after the key is dropped; with no formatting copied the text comes from that event, so a browser that sends none leaves no text paste there; with formatting copied the event is dropped only if it arrives within about a second of the key, a later one pastes its text too. On desktop the chord's V release (Shift may go up first) never pastes a second time | ui-egui `mod_shift_v_released_shift_first_pastes_once`, `ctrl_shift_c_and_v_copy_and_paste_formatting_not_text`, `ctrl_shift_v_without_copied_formatting_pastes_text_only`, `a_paste_event_after_mod_shift_v_pasted_formatting_is_ignored`; engine `a_caret_paste_formatting_keeps_the_targets_link_and_tracked_marks`, `a_range_paste_formatting_keeps_the_targets_link_and_tracked_marks` |
| Paste (⌘V) of whole paragraphs with the caret in front of the first word of a paragraph bookmarked whole (a heading's hidden _Toc/_Ref bookmark) | the pasted paragraphs go in front of the bookmarks: the paragraph keeps them and the pasted paragraphs take none. Pasting inside one paragraph is unchanged | doc `pasted_paragraphs_leave_the_bookmarks_that_start_a_paragraph`; engine `pasting_in_front_of_a_bookmarked_paragraph_leaves_its_bookmark` |
| Paste (⌘V) of several formatted paragraphs (two HTML Heading 2 paragraphs, say) into a paragraph with its own style | the first pasted paragraph brings its paragraph mark, so it keeps the source's paragraph formatting (Heading 2) like the ones after it, instead of taking the destination's style; a single run of text with no paragraph mark still takes the destination's style | engine `pasted_html_keeps_first_paragraph_character_formatting` |

² From Microsoft's description of the paste options: Word offers no options for text without
formatting, and Keep Text Only gives text the style of the paragraph where it is pasted and the
formatting of the text before the cursor. Not yet compared side by side in Word.

## Track Changes

| Keys | Word's result | Test |
|---|---|---|
| Left / Right, Shift+Left / Right, Ctrl+Left / Right with Display for Review set to No Markup or Simple Markup (deletions hidden) or Original (insertions hidden) | the caret moves over the text shown: hidden tracked text is crossed in the same keypress as the next shown character, and Ctrl+arrows skip a hidden word. All Markup still steps through deleted text (#8268) | `tests::caret_hidden_changes` |
| Left / Right, Shift+Left / Right across a wholly deleted paragraph with deletions hidden (No Markup) | the paragraph is skipped: its text and paragraph mark are both deleted, so it is not shown and has no caret stop; Shift extends across the same gap. A shown empty paragraph and deletions shown inline keep their stops. Ctrl+Left / Right (and Shift) pass over it the same way at a paragraph's edge (#8743, #9031) | `arrow_keys_skip_wholly_deleted_paragraphs_in_no_markup`, `arrow_keys_stop_in_a_visible_empty_paragraph_in_no_markup`, `tests::word_caret_skips_hidden_tracked_deletions`, `tests::word_caret_keeps_stops_in_shown_paragraphs` |
| Ctrl+Left / Right, Shift+Ctrl+Left / Right across a tracked deletion the view leaves out (No Markup, deletions in balloons, deletion mark Hidden) | the word stops are those of the text shown: hidden text takes no stop and the shown text on either side reads as one, so `foot ball` with the space deleted is one word; a deleted word is crossed in one press. Deleted text shown inline keeps its stops. Right-to-left text follows the same rule (#8772, #9030) | `tests::word_caret_skips_hidden_tracked_deletions`, `tests::word_caret_skips_deletions_the_view_leaves_out`, `tests::bidi::word_moves_skip_hidden_deletions_in_rtl_text` |
| Enter (tracking on) | the new paragraph mark is a tracked insertion; Reject All joins the paragraphs again, Accept All keeps them | `tracked_enter_and_backspace_track_the_paragraph_mark`, `tests::reject_all_removes_a_tracked_paragraph_break` |
| Replace Document Text (`document.setText`, agents; tracking on) | the old text is a tracked deletion and the new text a tracked insertion, as Replace All makes (#88); Reject All restores the old text; one Undo step. Accept All keeps the new text when the old text was one paragraph; over several paragraphs it also joins the inserted ones (#4530). A body with a table is refused, unchanged: a tracked deletion can't remove a table. Off, the whole body is replaced untracked | `tests::set_text_is_tracked`, `tests::tracked_set_text_refuses_a_body_with_a_table` |
| Paste of several paragraphs (tracking on) | every paragraph mark the paste adds is a tracked insertion; Reject All restores the one paragraph, Accept All keeps the pasted ones | `reject_all_takes_out_the_paragraph_breaks_a_tracked_paste_inserted` |
| Backspace at a paragraph start / Delete at a paragraph end (tracking on) | the paragraph mark is marked deleted (still shown); the caret moves before it (Backspace) or past it (Delete). Accept joins the paragraphs, Reject keeps them. A mark you inserted yourself is just removed | `tracked_enter_and_backspace_track_the_paragraph_mark`, `tests::tracked_backspace_and_delete_mark_a_paragraph_break_deleted` |
| Delete a range from the end of one paragraph into a later one (tracking on) | the paragraph marks and text in the range are tracked deletions. Accept All removes exactly those, so the paragraph after the range stays a paragraph of its own; Reject All restores everything. Typing into an empty paragraph and rejecting leaves that paragraph | `tests::accept_all_after_a_tracked_delete_from_a_paragraph_end_keeps_the_next_paragraph`, `tests::reject_all_after_typing_into_an_empty_paragraph_keeps_the_paragraph` |
| Backspace just after a section break / Delete just before it | the break goes and the two paragraphs join; the text before it takes the following section's page setup (Word's documented behaviour: a break holds the setup of the section before it); headers and footers the following section showed by linking to the previous one stay. Delete at the end of the last paragraph removes a break on its mark too, with no paragraph to join (with Track Changes on it still does nothing there). Undo brings the break back. Breaks read from a .docx and breaks inserted here alike (#2127) | `backspace_and_delete_remove_a_section_break`, `delete_removes_a_section_break_on_the_last_paragraph` |
| Accept All / Reject All of a paragraph left empty, whose mark carries a section break (tracking on, or a Compare result) | the paragraph goes whole and its section joins the following one, as when the break is deleted; the next paragraph keeps its own style and numbering, as for an empty paragraph without a break (#5667) | `resolving_away_an_empty_paragraph_with_a_section_break_keeps_the_next_paragraphs_properties` |
| Enter at the very start of a table that opens the document (first cell, first paragraph, offset 0, nothing selected) | an empty paragraph goes in above the table and the caret moves into it; the cell is unchanged; one Undo step. Anywhere else, or when anything comes before the table, Enter breaks the cell as before (from #8143) | `tests::enter_above_table` |
| Select All, then Delete or Backspace | the whole document goes, tables included, also when it starts with a table; one empty paragraph is left | `select_all_then_delete_removes_tables` |
| Backspace / Delete with a whole table selected (Select Table, or every cell dragged over) | Backspace removes the table, like Delete Table (one undo step; with tracking on its text is marked deleted and the structure stays); the caret goes to the paragraph after it. Delete clears the cells and keeps the table (each cell as below). A nested table goes on its own and leaves the cell's paragraph; a table that was the only block leaves one empty paragraph | `backspace_with_the_whole_table_selected_removes_the_table`, `delete_with_the_whole_table_selected_clears_the_cells_and_keeps_the_table`, `backspace_on_a_selected_nested_table_removes_only_it`, `backspace_on_a_selected_table_that_is_the_only_block_leaves_an_empty_paragraph`, `tracked_backspace_on_a_selected_table_marks_its_text_deleted_like_delete_table` |
| Backspace / Delete with a table and the paragraph before or after it selected | both remove the table, whatever end the selection starts in; the text around joins. Any table the selection covers whole goes, at any nesting level | `delete_or_backspace_with_the_table_and_the_paragraph_after_selected_removes_the_table`, `delete_or_backspace_with_the_paragraph_before_and_the_table_selected_removes_the_table` |
| Backspace / Delete with whole rows or columns selected | Backspace deletes the rows or columns (Delete Rows / Delete Columns); Delete clears their cells. One selected cell is just that cell, also in a one-row or one-column table: Backspace clears it. A cleared cell is left with one empty paragraph, however many it had, with the formatting of its last paragraph (whose mark ends the cell); a table nested in it goes too (checked against Word 2019 for Windows, #2802). With Track Changes on, Delete still marks the cells' text deleted as before. **Differs:** in a 1×1 table, Select Cell then Backspace removes the table (WordCraft has no end-of-row mark to tell the cell from the whole table; the end-of-row caret position is still missing, #1844) | `backspace_deletes_selected_rows_and_delete_clears_them`, `backspace_deletes_selected_columns_and_delete_clears_them`, `backspace_on_one_selected_cell_of_a_one_row_or_one_column_table_clears_it`, `delete_on_whole_cells_leaves_one_empty_paragraph_in_each`; `delete_range` edge cases: `edit::tests::a_range_ending_at_the_end_of_a_cell_that_isnt_the_last_keeps_the_table` and five more (other tables, nested tables, story ends, headers and footnotes, content controls, nesting past the paragraph walk) |
| Table Layout › Delete Table / Rows / Columns / Cells (tracking on) | like Word deleting a selected table: the cells' text is marked deleted and the table structure stays (Delete Rows and Delete Table also mark each row a tracked deletion, `w:trPr/w:del`, under the text's revision: Accept removes the rows and a table left without rows, Reject keeps them; Accept on a selection takes a row's deletion only when it covers the whole row or the caret is in one of its cells; columns have no tracked deletion, so a deleted column keeps its cells); text you inserted yourself is just removed; Reject All restores the text. A table, row or column with no text at all (empty, or its deletion already accepted) is removed as with tracking off; one whose text is all already marked deleted is left alone with a message (accept or reject first). Delete Columns leaves a merged cell that also spans a kept column alone (it narrows, keeping its text). A content control locked against deletion, or content locked against editing, refuses the delete with tracking on or off | `tests::revision_checks::tracked_table_delete_marks_the_text_deleted_and_reject_all_restores_it`, `tracked_row_column_and_cell_deletes_mark_their_text_deleted`, `tracked_table_delete_over_tracked_insertions_rejects_back_to_the_original`, `table_deletes_refuse_a_control_locked_against_deletion`, `tracked_delete_table_removes_a_table_with_no_live_text`, `delete_columns_leaves_a_merged_cell_that_keeps_a_column_alone`, `tracked_row_and_column_deletes_over_tracked_changes_reject_back_to_the_original`, `tracked_delete_rows_and_table_mark_the_rows_deleted_like_word`, `accepting_a_partial_first_cell_selection_does_not_accept_row_deletion`, `accepting_a_deleted_row_from_any_cell_removes_it`, `accepting_a_full_row_selection_accepts_its_row_deletion`, `accepting_the_only_deleted_row_removes_its_table_and_keeps_a_valid_selection` |
| Change Case (Shift+F3, Home › Aa) (tracking on) | Word shows no insertion or deletion markup (checked with Formatting markup set to none, so Word may record it as a hidden formatting revision). **Differs:** WordCraft records the changed letters as a tracked deletion of the old and insertion of the new, since case isn't a run property a formatting revision could hold; Reject All restores the old case, Accept All keeps the new. Your own tracked insertion is rewritten in place; already-deleted text is left alone and doesn't count (with tracking off too), so changing case again (or Shift+F3) works from the visible text. Refused in content locked against editing | `tests::revision_checks::tracked_change_case_rejects_back_to_the_original_case`, `tracked_change_case_of_own_insertion_stays_an_insertion`, `tracked_change_case_twice_reads_only_the_live_text`, `tracked_change_case_handles_sharp_s_and_mixed_formatting`, `change_case_refuses_content_locked_against_editing` |
| Unlink Fields (Ctrl+Shift+F9) (tracking on) | not tracked, like Word: the field's result stays as ordinary text. Refused in content locked against editing | `tests::revision_checks::tracked_unlink_keeps_the_result_as_plain_text`, `unlink_refuses_a_field_in_content_locked_against_editing` |

> **Three-column preset update:** 2026-10-15 · `blankThree` headers/footers start the caret in the first of three table cells (#2197). `text.tab` reaches the next cell and `text.insert` edits it through the existing command path. `crates/engine/tests/it/three_column_headers.rs` checks cell navigation, independent formatting, preset/text undo/redo and repeated DOCX save/reopen.

## Editing keys

Word's documented keyboard behaviour (Microsoft's shortcut list, feature names only); the
Windows/Linux keys are given first, macOS second.

Within a paragraph, WordCraft's Left and Right keys skip deleted text the editor leaves out
of the line (#8746). This includes body deletions shown in balloons and revisions suppressed
by the Hidden deletion or moved-from mark. Deletions still shown inline keep their caret stops,
including in headers and notes when the body uses balloons. Shift extends across the same stops.

| Keys | Word's result | Test |
|---|---|---|
| Delete or Backspace over a selection holding the start of a comment (or bookmark) but not its end | the comment stays on the text left: its range now starts where the deletion was. A selection holding both ends removes the anchor; a comment end left with no start shades nothing (#3504, from storytold/wordcraft#3529) | `deleting_first_line_of_commented_paragraph_keeps_comment_on_remainder` |
| Enter (Return) on a selected picture or shape, inline or floating | nothing: the object stays, still selected, and no paragraph is added, however many times it is pressed (Word for Mac, observed 2026-10-24; #4126). On a selected text box, Enter puts the caret in its text | `enter_on_a_selected_picture_does_nothing` |
| Shift+Enter (⇧Return), Insert › Page Break (⌘Return) on a selected picture or shape | the break goes in front of it (in front of a content control around it) and the object stays selected: each Shift+Enter moves an inline picture down a line (with a floating picture, the text after its anchor), and a page break moves it to the next page (Word for Mac, observed 2026-10-24; #4126). A column break does the same (not observed) | `a_break_on_a_selected_picture_goes_in_front_of_it`, `a_break_on_a_picture_in_a_picture_control_keeps_the_picture_selected` |
| select text right to left (from its end), type | the new text takes the first selected character's formatting (font, size…), as with a selection made left to right; not the text's before it (#2879) | `typing_over_backward_selection_keeps_its_font` |
| Down / Up (↓ / ↑) from a line beside a table | into the table's nearest row: the cell under the caret, or the nearest one when the caret is left or right of the cells' text (the start of the line above a table is left of the first cell's text); never past the table to the paragraph beyond it | `down_and_up_from_a_line_start_beside_a_table_go_into_it` |
| Down / Up (↓ / ↑) in a table broken across pages | the same column of the row continued on the next (previous) page; a repeated header row there is skipped, and a cell split by the break goes on to its continuation lines. Shift+Down / Shift+Up extend the selection the same way and never change the document | `table_page_arrows_keep_the_column_and_document_unchanged`, `vertical_table_page_break_*` (layout) |
| Arrows in vertical text (top-to-bottom, lines stacking leftwards, #8986) | Up / Down step to the previous / next character along the line; Left / Right go to the next / previous line (the column to the left / right), keeping the distance along the line. In bottom-to-top text Up steps forward and Left goes to the previous line. Left / Right stay within the text flow of the caret (a vertical section's paragraphs, or one table cell's) and go on to the next / previous page's column at a page break (#9151): only at the whole flow's first or last line (a table cell's only line, say) they step along the text, as in horizontal text | `turned_line_steps_to_the_adjacent_column`, `turned_line_stays_in_its_table_cell`, `turned_line_crosses_a_page_break` (layout); `vertical_arrows_pages` (engine) |
| Alt+Shift+Up / Down (⌃⇧↑ / ⌃⇧↓) | the paragraphs the selection touches swap with the paragraph above / below, keeping style and list membership; the selection moves with them; one undo step. A selection ending at the start of a paragraph doesn't take it along. Refused at the top or bottom of the story, next to a table and across a section break. In a table the rows the selection touches move instead, from any paragraph of a cell; at the table's first (last) row they leave it as a table of their own above (below) the paragraph next to it; refused with nothing or a table there, and across a vertical merge | `alt_shift_down_then_up_moves_a_paragraph_and_back_and_undoes`, `tests/table_keys.rs` |
| Ctrl+Shift+Enter in a table | splits the table before the caret's row with an empty paragraph between, which takes the caret; in the first row an empty paragraph goes in above the table instead (Split Table does the same). Outside tables it is a column break | `tests/table_keys.rs` |
| Alt+Shift+Left / Right (⌃⇧← / ⌃⇧→) | Promote / Demote: a heading goes up or down one level (Heading 1 and Heading 9 are the ends); promoted body text becomes a heading at the level of the heading before it; a list item changes level like Shift+Tab / Tab | `alt_shift_left_and_right_promote_and_demote_headings_and_list_items` |
| Outline view: Alt+Shift+Up / Down, Left / Right | as above, but a collapsed heading takes what is hidden under it along: moving passes whole shown paragraphs with their hidden content; promote/demote shifts the hidden subheadings too | `outline_collapse_hides_descendants_and_expand_restores` |
| Outline view: Alt+Shift+Plus / Minus, Alt+Shift+1–9, Alt+Shift+A | Expand / Collapse the heading (one level at a time); Show Level 1–9; show all levels. The caret never stays in hidden text: it moves on to the next shown paragraph | `outline_show_level_filters_paragraphs` |
| Ctrl+Left / Right (⌥← / ⌥→); Home / End (⌘← / ⌘→) | one word left / right; the start / end of the line. A word or a run of punctuation (`!!`, `...`, `_`) is one stop with the spaces after it, and an apostrophe stays in its word (`don't`), as Word measured. On macOS ⌘← / ⌘→ go to the line's ends, as in every Mac text field, and ⌥ moves by word (#954); Shift extends the selection. A typographic apostrophe (`’`, what AutoCorrect types for `'`) is part of the word as `'` is, so `dell’Italia` is one word for Ctrl+arrows and Ctrl+Backspace / Delete (#6588). This follows Word's word unit as #6520 observed it (`Selection.Expand(wdWord)` gives `don’t `); the stops and deletions are not yet keystroke-compared with Word | `word_default_shortcuts_resolve`, `word_moves_and_deletes_take_a_typographic_apostrophe` |
| Shift+F5 | Go Back: the caret cycles through the last four places edited, most recent first | `shift_f5_goes_back_through_the_last_edits` |
| Alt+X (no macOS default) | the hex code before the caret (up to six digits, `U+` optional) or the selected code becomes its character; otherwise the character before the caret becomes its code (`é` ↔ `00E9`); one undo step | `alt_x_toggles_between_a_character_and_its_code` |
| Ctrl+' / Ctrl+` / Ctrl+Shift+^ / Ctrl+Shift+~ / Ctrl+Shift+: / Ctrl+Shift+@ / Ctrl+Shift+& / Ctrl+, / Ctrl+/, then a letter (no macOS defaults) | acute, grave, circumflex, tilde, diaeresis, ring, ligature, cedilla or stroke composition: Ctrl+' then e types é, Ctrl+Shift+& then a types æ, and so on; an unlisted letter is unchanged, and another command cancels the pending accent. Ctrl+Alt+Shift+? / ! directly type ¿ / ¡ | `tests::accent_compose` |
| Shift+Backspace / Shift+Delete | Shift+Backspace erases like Backspace (#707). Shift+Delete cuts the selection to the clipboard and does nothing without one (Word for Windows, observed 2026-10-14). Windows delivers Shift+Delete as a Cut; macOS and Linux deliver the key, which did nothing (#1669) | `shift_delete_cuts_the_selection_and_shift_backspace_erases` |
| Alt+numpad code (Windows and Linux; not macOS) | hold Alt, type a decimal code, release Alt: the character appears at the caret as typed text (one undo step). With a leading 0 the code is the ANSI code page — Windows-1252 by default (`0233` → é, `0128` → €); without one, 1–255 is the OEM code page — 437 by default and in US English (`233` → Θ, `1` → ☺, `7` → •), 850 for Western European locales and English outside the US (`155` → ø; `233` is Ú there, per the CP850 mapping file — é is `130` in both). On Windows the system locale picks both pages (`text.typeCode` `ansi`/`oem`): Central European 1250/852 (Polish `0185` and `165` → ą), Cyrillic 1251/866, Greek 1253/737, Turkish 1254/857, and for codes up to 255 the character Windows composes itself replaces ours (it knows every code page, double-byte ones too); Linux keeps 1252 and 437/850. Above 255, with or without the 0, the Unicode character with that decimal value (`8364` → €). Control characters, 0, unassigned bytes and values past Unicode type nothing; auto-repeat of a held digit adds nothing, and switching windows drops a half-typed code. Word counts only keypad digits; egui reports keypad and top-row digits alike, so top-row digits with Alt alone compose codes too. An Alt code never opens KeyTips. A text box (Find what, a dialog's field, the ribbon's boxes) takes the same codes: its character, not the digits (#4403) | `alt_numpad_codes_map_like_word_on_windows`, `alt_numpad_code_types_one_character`, ui-egui `alt_numpad_code_types_its_character_without_keytips`, `alt_code_types_its_character_in_a_text_box` |
| AltGr (Right Alt on Polish, German, Czech… layouts) | AltGr+letter types the layout's character (AltGr+S → ś, AltGr+L → ł) and a bare AltGr tap does nothing; neither opens KeyTips. On Linux AltGr is the Right Alt key with Level 3 Shift, not Alt, so its modifiers event no longer reads as Alt let go (#2388); on Windows it is Ctrl+Alt. Right Alt on a layout without AltGr (US) is Alt and opens KeyTips like Left Alt | ui-egui `altgr_types_its_characters_without_keytips` |
| Up / Down (↑ / ↓) with a selection | Up leaves it from its start and Down from its end, then moves one line; a selection ending at the start of a line (as after Shift+Down) covers only the line above, so Down goes to the line where it ends | `up_and_down_leave_a_selection_from_its_start_and_its_end` |
| Tab / Shift+Tab in a table | moves to the next / previous cell and selects its content (from its first paragraph to its last, also when the cell starts with a nested table); Shift+Tab in the first cell stays | `tab_and_shift_tab_select_the_next_and_previous_cell` |
| Shift+End (⇧⌘→) on a paragraph's last line | the selection takes in the paragraph mark too: it ends at the start of the next paragraph, also from just before the mark. A second Shift+End leaves it there. Shift+Home then goes to that line's start, as from any forward selection that ends after a mark (Shift+Down from a line start, for one). On the other lines of a wrapped paragraph it stops at the line's end. In the last paragraph of the document or of a cell, and before a table, it still stops at the end of the text (Word selects the last mark or the cell there). Checked in Word for Windows (Microsoft 365), 2026-10-31, with and without smart paragraph selection | `shift_end_on_a_paragraphs_last_line_selects_its_mark` |
| Home / End (⌘← / ⌘→) with a selection | the selection collapses: Home to the start of the line where it starts, End to the end of the line where it ends, whichever way it was made. An end after a paragraph mark counts as the end of the line before, so End after Shift+End stays on that line. Checked in Word for Windows (Microsoft 365), 2026-10-31 | `home_and_end_collapse_a_selection_as_in_word` |
| Typing, Delete or Backspace over a selection that ends with a paragraph mark (it ends at the next paragraph's start) | typing keeps that mark: the text goes in before it and the next paragraph stays a paragraph of its own. Delete and Backspace keep it too when the selection starts after its paragraph's start, so Shift+End then Delete leaves the line's start in a paragraph of its own. Whole paragraphs selected from their start, and the mark alone, still go (the paragraphs join). Enter replaces the whole selection, mark included. With Track Changes on, only the text is marked deleted. Checked in Word for Windows (Microsoft 365), 2026-10-31, with its default options (Word joins on Delete with *smart cut and paste* off; WordCraft now exposes that option; mark preservation here follows the measured default behavior) | `typing_or_deleting_over_a_selection_that_ends_with_a_mark_keeps_the_paragraph` |
| Shift+Right (⇧→) at the end of a cell's text | the whole cell is selected first (its end-of-cell mark); the next Shift+Right selects the next cell with it. In an empty cell the first press selects the cell | `shift_right_at_the_end_of_a_cell_selects_the_cell_first` |
| Left / Right (← / →) next to an equation | the arrow steps into the equation instead of over it: Right from just before it opens it at its start, Left from just after it opens it at its end. The arrows then move inside it; past its far end the caret leaves on that side, so the same arrow goes on to the text (or, with two equations side by side, steps into the next one: not yet compared with Word). With text selected, the arrow only collapses the selection, as elsewhere; Shift+Left / Right still selects over the equation as one character. **Differs:** not in right-to-left or mixed-direction paragraphs yet (see Known gaps) (#4138) | `left_and_right_keys_step_into_and_out_of_an_equation`, `right_out_of_an_equation_steps_into_the_one_beside_it`; `cmd::equation::tests::left_and_right_step_into_an_equation_next_to_the_caret` |

## AutoCorrect and AutoFormat as you type

Equation build-up retains visible parentheses around named function arguments, including `ln(3x-2)`, `sin(x+1)` and `log_2(x)` (#4667). Spaces, later edits, conversion to Linear and back, and DOCX save/reopen keep those brackets. Compound arguments without visible brackets use invisible `〖〗` grouping when needed in linear output, so converting them does not add visible parentheses. Fraction and radical operand grouping is unchanged. Converting more than 20,000 Unicode characters to Professional form now returns an error without changing content, caret or history. The existing UnicodeMath and LaTeX parser bounds stay in place, and Convert All rolls back every equation if one exceeds the cap (#4674). Space-triggered build-up also leaves overlong serialized regions unbuilt, so typing a space keeps every existing function and the space. A refused build-up preserves ancestor nodes, manual breaks and the caret. LaTeX-mode build-up writes existing structures as LaTeX and keeps raw typed commands, so invisible grouping stays invisible. Function-name scripts remain attached to their LaTeX command. Structures without a lossless LaTeX spelling remain unbuilt instead of changing on Space.

This follows [UnicodeMath 3.3, section 3.5](https://www.unicode.org/notes/tn28/UTN28-PlainTextMath-v3.3.pdf). The original key-by-key regression is `equation_build_up_preserves_function_parentheses` in `crates/engine/src/tests/typing.rs`; parser/writer round-trip tests live in `crates/doc/src/math.rs`. These are synthetic Linux checks, not a new native Word observation.

The `-->` replacement produces `→` when completed with a space (#2223), including
at paragraph start without creating a list. It respects AutoCorrect preferences, user
entries and undo. The existing `-> ` paragraph-start arrow bullet is unchanged.

Applied when a word is finished by a space, punctuation **or Enter** (`enter_finishes_a_word_for_autocorrect`).
The word starts after the last white-space character before it, also when that is a no-break space, a narrow
no-break space, a figure space or an ideographic space (`autocorrect_finds_the_word_after_a_wide_space`):

- First letter of a sentence (paragraph or list item start, after `. ! ?`) is capitalised; not
  after abbreviations (`e.g.`, `Dr.`, …) or initials (`J.`), and not for mixed-case words
  (`iPhone`) or single-letter labels (`a.`). `teh`→`the`, `i`→`I`, `(c)`→`©`, `(tm)`→`™`,
  `wait...`→`wait…`, smart quotes (`autocorrect_as_you_type`); a quote opens after a space,
  an opening bracket, a dash, `«` `‹` `„` `‚`, or the other kind of opening quote, so nested
  quotes curl correctly (`smart_quotes_nested_and_opening_delimiters`).
  Smart quotes in Hebrew (and other right-to-left text) are chosen from the characters around
  the quote in logical order, whatever the display direction: `"` after a space or at the start
  is “ (U+201C) even though it shows on the right of the word, after a letter ” (U+201D); in an
  acronym (`צה"ל`) it becomes ” as in Word for Mac 16.113.4, not gershayim (״); `'` after a letter
  (`ג'ירפה`) is ’ as after any letter, with no geresh conversion (not yet checked in Word; `smart_quotes_in_hebrew_use_logical_order`, #1670).
- Add a period with double-space (File › Options › Proofing › AutoCorrect Options › AutoFormat As
  You Type, `tools.autocorrect {"doubleSpacePeriod"}`; **off by default**, as macOS's system switch
  is a per-user choice): a second Space after a letter, a digit or a closing bracket or quote turns
  the first into a period (`Hello  world`→`Hello. world`). Other punctuation before the spaces,
  a lone space, the start of a paragraph, a tab, a selection typed over and a third space are left
  as typed; Undo puts the two spaces back (`double_space_adds_a_period_when_asked`, #2848). Not
  observed in Word; Word for Mac follows the macOS setting.
- German text (the run's language, else its style's, the document default or the editing
  language, as for the replacement list, #735): smart quotes are „…“ and ‚…‘, in Swiss and
  Liechtenstein German «…» and ‹…›; a single quote after a letter or digit is the apostrophe ’
  (`geht’s`) unless it closes an open ‚; a letter typed right after such a closing ‘ (Swiss ›)
  makes it the apostrophe, so `'Wie geht's?'` gives ‚Wie geht’s?‘; with Track Changes on only
  inside the author's own tracked insertion, because the swap itself isn't tracked. Whether a ‚ is open is decided
  within the paragraph; a quote left open at Enter doesn't carry into the next one. German abbreviations (`z.B.`, `bzw.`, `vgl.`, `ggf.`,
  `usw.`, …) and ordinal numbers (`3.`) don't end a sentence; a German one deleted from the
  exceptions (`deleteException`) ends one again. A full stop inside closing quotes ends a
  sentence in German and Swiss text too (`„Hallo.“ Danach`, `«Hallo.» Danach`). A language
  set at the caret applies to the next quote, and `de-Latn-CH` counts as Swiss. A German sentence
  that starts with a quote is capitalised at its first letter (`„hallo“` → `„Hallo“`; English keeps
  `“hello”` as typed, not yet compared with Word), and
  TWo INitial CApitals is corrected inside „…“ and «…»; empty quotes are „“ and «». Word itself was not observed for
  this; the quotes are the Duden's and the Swiss conventions
  AutoFormat Now (Ctrl+Alt+K) converts straight quotes the same way
  (`smart_quotes_follow_the_texts_language`, `german_abbreviations_and_ordinals_dont_end_sentences`,
  `german_quotes_capitalise_and_fix_two_initial_capitals`, `autoformat_now_uses_german_quotes_in_german_text`;
  from storytold/wordcraft#2664).
- Correct TWo INitial CApitals: a finished word of three or more letters with two capitals and
  the rest lowercase loses its second capital (`WOrd`→`Word`, `TEh`→`The`); not the exceptions
  (`IDs`, `CDs`, `PCs`, `TVs`, … plus the user's, `tools.autocorrect {"addInitialCapsException"}`)
  (`two_initial_capitals_are_corrected`). As in Word, only into a word that the spelling check of
  the word's language accepts or the replacement list has (`TEh`→`Teh`→`The`): `DMs`, `MBps`,
  `PDfs` and `HEllox` stay as typed, and a language without a dictionary fixes every word (#4248,
  checked in Word for Windows, `two_initial_capitals_are_kept_unless_the_fixed_word_is_spelled_right`).
  The language is the first letter's, not an opening quote's; an entry may include the quotes or
  brackets (`(Wcraft)`).
- Reversing an automatic capital makes an exception (Word's "Automatically add words to list",
  observed on the Mac, #1857): Undo of the sentence capital's own step adds the word before it
  to the First Letter list (`there.`; only words ending in a full stop, the one form seen in
  Word), and so does Backspacing over the capitalised word and typing it again; the word is then
  not capitalised after `there.` any more. Any other Undo (of later typing, of a paste) adds
  nothing, and the capital is forgotten once another Undo runs, a new document is opened, or the
  undo history is cleared. Each list has its own switch
  (`tools.autocorrect {"autoAddFirstLetter", "autoAddInitialCaps"}`, on by default); words over
  255 characters or with spaces are never added. Undoing a replacement (`teh`→`the`) adds
  nothing: Word doesn't either. Undoing a TWo INitial CApitals fix adds the word to the INitial
  CAps list (as in Word, checked on the Mac: `TWo ` typed again isn't corrected; same switch rule as First Letter). The first word of a
  paragraph has no word before it, so nothing is added there; Word also left the retyped first
  word ("hello") lowercase in that paragraph, which WordCraft doesn't (paragraph-level
  suppression, only for the paragraph where the Undo happened: Word capitalises the first word
  of a new paragraph again; a separate follow-up). Word adds nothing in bulleted-list paragraphs; not covered
  (`undoing_a_sentence_capital_adds_a_first_letter_exception`,
  `backspacing_a_sentence_capital_and_retyping_adds_a_first_letter_exception`,
  `automatic_exceptions_can_be_turned_off`, `undoing_a_replacement_adds_no_exception`,
  `undoing_an_initial_caps_fix_adds_an_initial_caps_exception`,
  `undoing_other_edits_after_a_capital_adds_no_exception`,
  `a_full_undo_history_does_not_match_later_undos`, `a_new_document_forgets_the_capital`,
  `an_overlong_word_is_not_added_as_an_exception`).
- Correct accidental usage of cAPS LOCK: `wORD`→`Word` (three or more letters; not `iOS`,
  `mRNA`, …). Word also switches Caps Lock off; we only correct the word
  (`accidental_caps_lock_is_corrected`).
- Capitalize first letter of table cells: the first word typed in a cell is capitalised like a
  sentence start, under its own option (`first_letter_of_a_table_cell_is_capitalised`).
- Each fix is one undo step right after it, and each has its own switch (`twoInitialCaps`,
  `capsLock`, `capCells` on `tools.autocorrect`; on by default)
  (`capitalisation_fixes_undo_and_turn_off`).
- `1/2 1/4 3/4` → `½ ¼ ¾`; `1st 22nd 13th` get superscript suffixes (`ordinals_become_superscript`).
- With `*Bold* and _italic_ as real formatting` on (`tools.autocorrect {"boldItalic": true}`;
  off by default), `*word*` becomes bold `word` and `_word_` italic `word`, without the marks,
  when the word is finished ¹. The rest of this item is WordCraft's own rule: the marks may
  enclose several words; WordCraft converts a span only when the opening mark starts a word and
  the text inside holds a letter or digit and does not start or end with a space, so `2*3*`,
  `file_name_` and `*?!*` stay as typed, and so do marks around a picture, field or content
  control. A closing bracket or quote right after the closing mark finishes the word as a space
  does, so `(*see note*)` converts (#4098,
  `bold_and_italic_marks_convert_before_a_closing_bracket_or_quote`). AutoCorrect then goes on with the word without its marks, so `*teh* ` becomes bold
  `The `, and it corrects the first word of a span of several words as it is typed, so
  `*teh end* ` becomes bold `The end `. Undo right after brings the marks
  back (after Enter, the Enter stays). With Track Changes on, WordCraft converts only marks the
  current author typed as tracked insertions, and it converts nothing while formatting is
  limited to the document's styles (`bold_and_italic_marks_become_formatting`,
  `bold_and_italic_marks_stay_as_typed_unless_they_enclose_words`,
  `autocorrect_goes_on_after_bold_and_italic_marks`).
- `word -- word` → en dash, `word - word` → en dash, `word--word` → em dash (`dashes`).
- Web addresses become links; following text isn't linked (`web_addresses_become_links`).
- A hyperlink covers only its own text: typing at either end of it, or after Enter at its end,
  isn't linked; typing inside it is. Linking a whole paragraph doesn't link its mark, so the
  paragraphs Enter makes from it aren't links (#413; `a_link_covers_only_its_own_text`,
  `typing_at_either_end_of_a_link_is_not_linked`).
- Ctrl+K on selected text with a changed Text to display retypes the selection with that text,
  keeping its formatting (tracked with Track Changes on), and links it. The same text, text with
  a line break (typed or selected), a selection over several paragraphs, one holding a picture
  or field, or one inside a field's result keeps its text and is only linked, as Word shows
  `<<Selection in Document>>` there (WordCraft's rule for those; not compared live). The
  dialog's Text to display shows that placeholder, read-only, for a selection of more than one
  line or holding a picture or field, and for a link holding one (#8286;
  `two_paragraphs_show_the_placeholder_and_keep_their_text`). A changed Text to display that
  is not applied is reported: the status line says so and `insert.link` returns a `warning` (#8541)
  (`a_link_on_a_selection_shows_the_text_to_display`, `a_link_over_two_paragraphs_keeps_their_text`,
  `a_retyped_link_text_is_tracked`, `a_link_keeps_a_selection_it_cannot_retype`).
- A field covers only its own result: text typed or pasted with the caret just after a field
  (a Zotero citation at the end of a paragraph, the caret put there with a click) goes after
  the field, not into its result (#898; `typing_after_a_citation_goes_outside_its_field`).
- With Track Changes on, the border-line and table AutoFormats below mark the characters
  deleted, so Reject All brings them back; characters the same author inserted are removed.
  The border is a tracked formatting change, at the top of a story too
  (`a_tracked_border_line_is_a_deletion_and_a_formatting_change`), and at the top it replaces
  another author's earlier formatting change on the paragraph
  (`a_tracked_border_line_at_the_top_supersedes_another_authors_formatting`); the table is inserted
  untracked, as Insert › Table inserts one
  (`a_tracked_table_line_keeps_its_characters_as_a_deletion`). A line holding a tracked
  deletion stays as it is, so Enter after the deleted characters is a plain Enter. This is
  WordCraft's own rule.
- With formatting left out of the Track Changes markup, the border at the top of a story is not
  a formatting change and Reject All keeps it
  (`a_border_line_at_the_top_with_formatting_markup_off_is_not_a_formatting_change`); the
  author's own earlier formatting change on that paragraph stays the one change, holding the
  formatting from before it (`a_border_line_at_the_top_keeps_the_authors_own_earlier_formatting_change`).
  Reject All keeps the table of a `+---+` line. The border-line and table AutoFormats delete
  their characters as Backspace does, tracked or not, so where a content control's lock refuses
  Backspace, Enter is refused too and the line stays as it is
  (`a_border_line_the_content_control_locks_refuse_to_delete_stays_as_backspace_leaves_it`).
- Enter after `---` `===` `***` `___` `~~~` `###` → a bottom border on the paragraph above
  (single, double, dotted, thick, wave, triple) (`border_line_autoformat`). ⌘Z right after brings the
  characters back and removes the border; the Enter stays (one undo step) ¹
  (`undo_right_after_a_border_line_brings_the_characters_back`).
- Built-in Heading styles (`tools.autocorrect {"headingStyles": true}`, off by default,
  `built_in_heading_styles_are_off_by_default`): Enter
  twice after a line of five or fewer words that does not end with punctuation makes the line
  Heading 1; one or two tabs before it make it Heading 2 or 3, and the tabs are removed ¹
  (`two_enters_after_a_short_line_make_it_a_heading`). The rest is WordCraft's own rule: the
  line is a Normal paragraph of the main text (not in a list, a table, a header or a text box)
  with no outline level, and ends in a letter or digit
  (`a_line_that_is_not_a_short_line_of_body_text_stays_as_it_is`); the caret stays in the
  empty paragraph after the heading; ⌘Z
  right after brings back the tabs and the Normal style, and the second Enter stays
  (`undo_right_after_a_heading_autoformat_keeps_the_enter`); with Track Changes on, the tabs are
  marked deleted (or removed, when the same author inserted them) and the style change is a
  tracked formatting change, and a line holding a tracked deletion stays as it is
  (`a_tracked_heading_autoformat_can_be_rejected`); the formatting change is this author's and
  replaces another author's earlier formatting change on the line, so rejecting it brings back
  the line as that author left it
  (`a_tracked_heading_autoformat_supersedes_another_authors_formatting`); a heading style
  locked by formatting restrictions is not applied
  (`a_locked_heading_style_is_not_applied_as_you_type`); in a read-only document, Enter in an
  editable region right after a protected short line breaks the paragraph and leaves that line
  as it is (`enter_in_an_editable_region_after_a_protected_short_line_breaks_the_paragraph`).
- `+---+------+` Enter (plus signs around runs of hyphens, the whole paragraph) → a one-row
  table across the text width, each column as wide as its share of the hyphens; the caret goes
  into the first cell. ⌘Z right after brings the characters back. More than 63 columns stay
  text ¹ (`plus_and_hyphen_line_becomes_a_table`).
- Set left- and first-indent with tabs and backspaces (`tools.autocorrect {"tabIndent": true}`,
  off by default): Tab before the first line of a paragraph with text indents its first line by
  one default tab stop, and Tab before any other line, after a line break or where the text
  wraps, indents the whole paragraph. A second Tab before an indented or hanging first line
  indents the whole paragraph. Backspace at the start takes the first-line indent back, then the
  paragraph's own left indent one tab stop at a time. An empty paragraph and Tab inside a line
  still take a tab character. While formatting is limited to the document's styles, Tab and
  Backspace work as with the option off ¹ (`tab_and_backspace_at_a_paragraph_start_set_its_indents`,
  `tab_before_a_later_line_of_a_paragraph_indents_the_whole_paragraph`). In a table cell Tab
  still moves to the next cell (`with_tab_indents_on_tab_in_a_table_cell_moves_to_the_next_cell`).
  With the option off, Backspace at the start of a paragraph with its own left indent joins it to
  the paragraph before (`with_tab_indents_off_backspace_before_an_indented_paragraph_joins_it`).
- Smileys as Microsoft 365 Word's built-in entries: `:)` `:-)` → 😊, `;)` `;-)` → 😉, `:(` `:-(` → ☹,
  `:|` `:-|` → 😐, plain characters with no font set; also straight after a word (`ok:)` → `ok😊`)
  (`smileys_are_replaced_inside_words_too`, `smileys_match_word`). `(e)` → €.
- Arrows as Word's entries: `-->` `<--` `==>` `<==` `<=>` become Wingdings arrows (U+F0E0, U+F0DF,
  U+F0E8, U+F0E7, U+F0F3 in a Wingdings run, as Insert › Symbol stores them; saved as `w:sym`); the
  text typed after keeps its font. `->`, `<-` and `=>` stay as typed: Word has no such entries
  (`arrows_are_word_wingdings_symbols`, `arrows_word_has_no_entry_for_stay_as_typed`).

- Turkish, Azerbaijani and Crimean Tatar text (the word's language, else the editing language)
  maps `i` → `İ` and `ı` → `I` when a sentence or day is capitalised, and `I` → `ı` when
  TWo INitial CApitals / cAPS LOCK lowercase a letter (`istanbul` → `İstanbul`, `İNgilizce` →
  `İngilizce`, `ılık` → `Ilık`; observed in Word for Mac with Turkish proofing). Lowercasing `İ`
  gives the single letter `i` in every language, never `i` + combining dot. Other languages keep
  the Unicode default (`istanbul` → `Istanbul` in English)
  (`autocorrect_capitalisation_follows_turkic_case_mapping`); Format > Change Case follows the
  same Turkic mapping from each run's language, while other languages keep the Unicode default
  (`change_case_follows_turkic_case_mapping`, #3479).
- Names of days are capitalised (`monday` → `Monday`). AutoCorrect Options (#412,
  `tools.autocorrect`, saved per user) switch each of these off: replacements, sentence and
  table-cell capitals, days, smart quotes, fractions, ordinals, dashes, links, bulleted and
  numbered lists, border lines; user entries are added, replaced or deleted (built-in ones too),
  and "don't capitalize after" exceptions extend the abbreviation list. A replacement of several
  words takes a sentence capital on its first (`autocorrect_options_change_what_typing_does`).
- The built-in replacement list is English: its words (`teh`, `i`, `dont`…) are replaced only
  in English text (the run's `w:lang`, then its style, then the document default; text with no
  language at all is in the editing language, so with a Polish interface a `.docx` without
  `w:lang` is Polish). English is decided as proofing decides it (`ProofLang`: `en`, `eng`).
  Polish `Ala i kot` keeps its `i` ("and"); symbols (`(c)`, `-->`, `1/2`) and the user's own
  entries apply in every language (#835; `autocorrect_replacement_list_follows_the_texts_language`).
  Croatian, Bosnian and Serbian `i` is kept only when the text is tagged with that language: those
  interfaces don't set an editing language yet. Per-language lists for other languages aren't
  there yet (#735).
- In an equation, `\int` + Space (or `\sum`, `\prod`… + Space) gives the operator and waits for
  its limits: `_x^y` then Space builds it with them, Space alone builds it without, and what is
  typed next goes into its operand. `\name` is also corrected by any character that can't
  continue it (`\int_0^1`, `\alpha+` gives `α+`), which keeps that character and builds nothing
  up yet; a letter or digit leaves it as typed (`\alpha1`). Observed in Word for Windows
  (Microsoft 365, build 16.0.20326, default Math AutoCorrect) on PR #4938. Not observed in Word
  yet, so WordCraft's own choices: Enter or an arrow key builds the operator without going into
  its operand, and an operator ending another one's operand (`∫∫`) takes what is typed next
  (#4917; `equation::tests::an_autocorrected_operator_waits_for_its_limits`,
  `a_math_name_is_corrected_by_any_character_that_cannot_continue_it`).

- **AutoFormat Now** (`format.autoFormatNow`, Ctrl+Alt+K on Windows and Linux; Word's Format ›
  AutoFormat › AutoFormat now) applies the as-you-type replacements to text already there: the
  paragraphs the selection touches, or every body paragraph (table cells included) when it is
  collapsed; headers, footers and notes are left alone. Straight quotes become curly by the same
  opening rule as typing, `word--word` an em dash, `word -- word` and `word - word` an en dash
  with the spaces kept, and a paragraph starting `* `, `- `, `> `, `1. ` or `1) ` a list item
  without its label. Each change follows its AutoCorrect switch; objects, field results (a
  paragraph inside a multi-paragraph result keeps its `1. ` label), tracked deletions and the
  content of controls locked against editing stay as they are. With Track Changes on (or under
  Tracked changes protection) the old characters stay as a tracked deletion before the new ones,
  and a list label's removal and numbering are tracked, so Reject All gives back the original;
  text that is wholly this author's own tracked insertion is rewritten in place, and a dash or
  label only partly typed by them is tracked like any other. One undo step
  (`tests::autoformat_now`). Under Read only or Comments protection with an editable exception,
  a collapsed caret still means the whole body, so the command is refused when it would change
  text outside the exception: select the exception's text first. Formatting restrictions refuse
  it outright, as it applies numbering. Not yet compared with Word.

¹ From Word's documented AutoFormat and AutoCorrect options; not yet keystroke-compared with
Word.
## English spelling by dialect (SCOWL, CP2)

Typed text is checked against the SCOWL 2026 dictionary of the document's English, with our
American/British policy on top (see `docs/localization-parity.md`, Languages).

| Typed (document language) | Result | Test |
|---|---|---|
| `The judgement on the defence licence put the programme in the catalogue.` (en-GB) | nothing marked (#40) | `issue_40_british_spellings_are_right_in_en_gb` |
| `organised and organized` (en-GB); `The color of the center.` (en-GB) | both right; `color` → `colour`, `center` → `centre` | same |
| `My desktop email has downloads, a smartphone and a website.` (en-US) | nothing marked (#520); `desktpo`, `recieved` marked | `issue_520_common_words_are_right` |
| `We organize the colour in the centre.` (en-CA); `analyse`, `theatre` (en-AU, en-NZ, en-IN) | nothing marked; `organise` → `organize` in en-CA, `analyze` → `analyse` in en-AU (#1281, #1045) | `issues_1281_1045_english_dialects_proof_typed_text` |
| `The 21st and 112th times, not the 21th.` with Ignore words that contain numbers off | only `21th` marked | same |

## Spelling as you type (#1552)

Word draws no red squiggle under the word being typed. The squiggle comes when the word ends
(space, punctuation, Enter, Tab) or when the caret leaves it any other way (arrow keys, Home,
End, a click, a selection). Only the word being typed is exempt: clicking into a misspelled word
that is already there does not hide its squiggle, and typing into it makes it the word being
typed again. F7 and the Spelling pane report the word all the while. Grammar marks are not held
back.

| Keys | Result | Test |
|---|---|---|
| `The helo` | no squiggle under `helo`; `review.issues` and F7 (`review.spelling`) still list it | `the_word_being_typed_is_not_marked_until_it_ends` |
| `The helo` then space, `.`, Enter or Tab | `helo` underlined | same |
| `The helo` then Left, Home, Ctrl+Left, Ctrl+Home or Select All; End after that | `helo` underlined, and still underlined when the caret comes back | `moving_the_caret_out_of_the_typed_word_marks_it` |
| `The helo` in one paragraph, a click into another, a click back, `o` typed into it | underlined on leaving; still underlined on return ¹; typing into it hides the mark again until the next space ¹ | `a_click_elsewhere_marks_the_typed_word_and_a_click_back_keeps_the_mark` |
| `The helo ` then Backspace | the mark goes while the word is edited again ¹ | `backspace_into_a_finished_word_edits_it_again` |
| `I typed teh ` (AutoCorrect); a phrase by one `text.insert`; Undo | AutoCorrect's result is checked as usual; of inserted text only the word the caret ends in is exempt; Undo moves the caret, so what is left is marked | `autocorrect_and_inserted_text_are_marked_as_usual` |
| `It doesn'` (smart quotes make it `doesn’`); `The nonn-` then `exist` | no squiggle until the word ends: the apostrophe and the hyphen stay part of the word, as in the spelling check ¹ | `apostrophes_and_hyphens_stay_part_of_the_word_being_typed` |
| A click at the end of `helo`, then Insert, Delete with nothing after the caret, or Shift+Tab | `helo` stays underlined: only an edit to the text makes it the word being typed ¹ | `text_commands_that_edit_nothing_leave_an_existing_word_marked` |

¹ Follows the rule above; not yet keystroke-compared with Word.

The exemption is a layout input (`LayoutOptions::typing_word`, filtered in
`crates/layout/src/para.rs`). The Session records the word after a `text.*` command that changes
the caret's paragraph, and drops it once the caret is anywhere else or the word changed under it
(`crates/engine/src/session.rs`), so a caret move without an edit lays only that paragraph out
again.

With File › Options › Proofing › Ignore web and file addresses on (the default), a web or e-mail
address is not marked, also when the space before it is a no-break space, a narrow no-break space
(U+202F), a figure space (U+2007) or an ideographic space. With the option off, the words in the
address are checked (`address_after_a_wide_space_is_an_internet_token`, in craft-libs'
`crates/proof/src/lib.rs`).

File › Options › Proofing › Space between sentences (`file.options` `spacesBetweenSentences`, saved
with the settings, #5648) says how many spaces may follow a sentence's end (`.`, `!`, `?` or `…`,
then any closing quotes or brackets): **One space** (the default) marks two or more there as an
extra space, as before; **Two spaces** leaves two alone and still marks three; **Don't check**
leaves any number alone. Doubled spaces inside a sentence are marked whatever the choice, in every
proofing language. Word's Two spaces also marks a single space after a sentence; WordCraft
doesn't, since telling a sentence's end from an abbreviation (`Mr. Smith`) would mark correct text
(`sentence_spacing_choice_decides_which_runs_of_spaces_are_squiggled`,
`file_options_sets_the_space_between_sentences_the_grammar_check_expects`).

## Editing options (File › Options › Advanced)

| Keys / setting | Result | Test |
|---|---|---|
| Typing over a selection | replaces it (Word's default); with "Typing replaces selected text" off, the text goes in front of the selection, which stays | `typing_over_a_selection_follows_the_replace_selection_option` |
| Overtype on, typing | each character replaces the one after the caret, never the paragraph mark or an object; Insert switches overtype only with the Insert-key option on (off by default, as in Word) | `overtype_replaces_the_characters_after_the_caret` |
| Arrow key after scrolling the caret out of view | with "Use smart cursoring" on (Word's default), a plain Left/Right/Up/Down puts the caret on the first line at the top of the window and the view stays; off, it moves from the old caret and scrolls back. Shift/Ctrl arrows, Home/End and Page Up/Down are unchanged | `down_arrow_after_scrolling_lands_on_the_page_in_view` (ui-egui) |
| Delete, Backspace or Cut of whole words; Paste | with "Use smart cut and paste" and its "Adjust sentence and word spacing automatically" on (both default on), removing whole words leaves one space (none before `.` `,` `;` `:` `!` `?` `)` after a word, none at the paragraph start), and pasted text gets a space against a word on either side (none before closing punctuation); a pasted leading or trailing space next to a space goes. Part of a word, or the word deletes (Ctrl+Backspace/Delete), change nothing; skipped while tracking changes | `crates/engine/src/tests/smart_cut_paste.rs` |

## Text direction

- Typing Arabic, Hebrew or another right-to-left script as the first letters of a paragraph
  whose direction nothing sets (not the paragraph, its style or the document defaults) makes it
  a right-to-left paragraph, so the caret starts at the right margin. A paragraph that already
  has letters keeps its direction, and so do opened documents: a paragraph without `w:bidi` stays
  left-to-right whatever its text (`typing_rtl_letters_into_an_empty_paragraph_makes_it_rtl`).
  Word takes the direction from the keyboard language instead; not yet compared side by side.
- A table inserted in a right-to-left paragraph is a right-to-left table (its first cell at the
  right), as in Word, so Tab moves to the cell on the left (the next one in reading order) and
  Shift+Tab back; in a left-to-right table Tab still moves right (#2634,
  `tab_in_a_table_inserted_in_right_to_left_text_moves_left`).
- Ctrl+Tab (⌥Tab on macOS) types a tab character in a table cell instead of moving to the next
  cell (#3137, `ctrl_tab_inserts_a_tab_inside_a_table_cell`).
- Text typed or inserted (links, fields, symbols, pasted text with merged formatting) takes its
  direction from its own letters, not from the run around the caret, keeping only that run's
  bidi language: Latin typed into Hebrew from a reopened file is saved as left-to-right text, and
  the saved file marks the right-to-left pieces `w:rtl` itself (#1543,
  `latin_typed_into_reopened_hebrew_is_saved_left_to_right`). Known display difference: spaces,
  digits and punctuation typed into reopened Hebrew text draw in the Latin font, not the
  complex-script font, until the file is saved and reopened.
- A combining mark typed alone (an Arabic haraka, a Hebrew point, an accent) has no direction of
  its own: it takes the direction of the character before it, so in reopened right-to-left text
  it stays in its letter's run and the font places it on the letter, as in Word (#6766,
  `a_typed_haraka_joins_the_run_of_its_letter`).

## Layout

- No line break right after a slash (`and/or`, URLs) unless the word can't fit a line
  (`layout::tests::no_line_break_right_after_a_slash`). A slash that opens a word after a
  space (`Kazakh /Russian` captions) travels with it: the break is before the slash, so
  `/заполняется` moves to the next line whole and is never split between its letters (#2963,
  `layout::tests::a_word_after_a_slash_wraps_whole`, also in a fixed table cell and not after a no-break space).

## Complex scripts

- Arabic Backspace removes the last stored nonspacing mark, including harakat and Quranic marks,
  without deleting its base letter (#4757). Multiple marks are removed in stored order, with no
  normalization or decomposition. Left/Right and forward Delete keep whole-cluster behavior;
  Latin accents, emoji and the existing Brahmic policy retain their behavior. Original synthetic
  command regressions cover deletion, replacement, Undo/Redo and controls
  (`arabic_backspace_removes_one_mark_and_keeps_the_base`,
  `arabic_backspace_uses_stored_mark_order_but_delete_keeps_the_cluster`). Native keyboard and
  Microsoft Word behavior have not been observed for this change.

- Myanmar, Khmer and the Indic scripts are typed in memory order (consonant, medials, then
  vowel signs such as ေ, which is drawn before its consonant); the caret steps over whole
  syllables (Myanmar vowel signs and stacked consonants never split off), Backspace removes one
  character (vowel sign, medial, stacked consonant), Delete the whole syllable — the platforms'
  standard behaviour, not yet compared against Word (#604,
  `myanmar_typing_steps_by_syllable_and_backspaces_by_sign`,
  `indic_and_khmer_backspace_removes_one_character`).

## Input methods

- An input method can ask to erase characters before and after the caret (`DeleteSurrounding`)
  and send replacement text. The web build's hidden text field does this whenever its contents
  change other than by adding to the end: Backspace and corrections from phone keyboards, and
  the Chrome caret jump below. The 0.37 desktop bridge can also deliver character- or
  byte-counted surrounding deletions from the input method. WordCraft erases those characters as Backspace erases a selection, stopping at the
  paragraph's ends, then types the new text. The new text keeps the erased text's formatting
  and never overtypes what follows. Erasing and retyping stay in the open typing undo step, and
  typing after them joins it too (#1480,
  `keys::tests::delete_surrounding_from_the_web_text_agent_does_not_repeat_text`,
  `delete_surrounding_erases_characters_on_both_sides_of_the_caret`,
  `delete_surrounding_stays_inside_the_paragraph`, `delete_surrounding_joins_the_typing_undo_step`,
  `delete_surrounding_keeps_the_replaced_texts_formatting`,
  `delete_surrounding_text_does_not_overtype`, `delete_surrounding_rewrite_ends_at_a_key_press`).
- After AutoCorrect or AutoFormat changes the text as you type, the web build tells its hidden
  text field to start afresh. Its later counts then can't reach past the change
  (`automatic_change_asks_the_input_method_to_start_afresh`). The reset itself happens in eframe
  and hasn't been checked in a browser.

- On the desktop, a text box that keeps the keyboard while its dialog is open (Search, Go To's
  page box, the Icons search, a new caption label) asks for focus only while it lacks it. egui
  resets the input method on every focus request, and on X11 a reset recreates the XIM input
  context, so asking every frame reset it every frame and could leave typing dead until a
  restart (#2986, `dialogs::tests::boxes_that_keep_focus_do_not_interrupt_ime_every_frame`).
- While an input method composes (Japanese, Chinese…), its marked text is drawn from the caret,
  and the caret and the candidate window sit at the input method's cursor inside it: the end of
  the range it reports, or the end of the marked text when it reports none. The range is clamped
  to the text (`canvas::tests::the_caret_follows_the_input_method_cursor_in_the_composition`).
  When the composition is committed the caret is at once after the committed text: it doesn't
  glide there from its place in the marked text, which is drawn over the page and is often much
  wider than what it turns into (`zhongguo` for 中国), so the glide went back over the new text
  (`caret_glide::tests::an_input_method_commit_does_not_glide_from_the_composition`).
- A composition belongs to the text it was started on. When a command replaces the body under
  the same document id — Replace Document Text, a version restore, Compare, Undo/Redo — or opens
  a new document, the body's replacement epoch advances, the platform clears the composition, and
  any marked text is dropped. Replacing the text with an identical one still starts a new
  context (`canvas::tests::ime_generation_changes_on_body_replacement_with_the_same_text`,
  `ime_generation_changes_on_undo_and_version_restore`,
  `keys::tests::observe_ime_drops_a_preedit_without_focus`). Undo/Redo also gives the equation
  being edited a fresh session token, so its context follows the restored tree. The marked text
  is never painted without focus.
- If replacing the body or changing the edited equation invalidates nonempty marked text,
  the next canvas input batch rejects that composition's queued surrounding deletions and one
  replacement commit before any engine mutation. An associated `Text` fallback is rejected too.
  A fresh nonempty preedit or ordinary typing ends that batch's suppression; without an old
  marked composition, direct commits remain eligible. A later commit after the rejected one,
  or in a later canvas batch, is also fresh input. New regression checks cover identical-body
  replacement, both deletion units, equation exit before or within the batch, unchanged text
  and Undo history, and fresh input (`keys::tests::ime_interrupted_body_preedit_drops_queued_replacement_before_mutation`,
  `ime_interrupted_equation_preedit_drops_queued_body_replacement`,
  `ime_interrupted_preedit_does_not_suppress_fresh_input`). Their managed synthetic validation has passed; native input-method traces remain pending.
  Synthetic results do not establish native acceptance or identify untagged events across frames.
- An accepted IME commit earns an `InputMethod` receipt only when the engine inserted exactly the
  committed text. A single quote the engine leaves as typed (smart quotes off) is the input
  method's own change; a smart quote or AutoCorrect replacement is `Other`
  (`ime_apostrophe_with_smart_quotes_off_is_an_input_method_change`,
  `ime_apostrophe_with_smart_quotes_on_stays_other`,
  `ime_literal_commit_after_autoformat_is_input_method`). A `DeleteSurrounding` whose two sides
  cannot both be applied is rolled back whole and publishes no receipt
  (`a_refused_second_delete_surrounding_rolls_the_request_back`); every such refusal also
  interrupts the composition and clears the painted pre-edit and both replacement joins because
  the platform's hidden text already changed
  (`a_refused_body_delete_clears_preedit_and_joins`). Under Track Changes, deleting text this
  author inserted shortens the stored paragraph, so the following range and caret are shifted by
  the bytes actually removed (`tracked_delete_surrounding_shifts_past_its_own_insertion`,
  `tracked_own_insertion_then_a_refused_side_rolls_the_whole_request_back`). Emptying a content
  control restores its placeholder, which may make the paragraph longer; a body deletion maps the
  following range and caret by the signed stored-length change, and refuses the whole transaction
  when growth cannot be proven to come from a placeholder restored at or before the erased range
  (`delete_surrounding_maps_after_text_and_caret_past_a_growing_placeholder`,
  `delete_surrounding_maps_a_shrinking_placeholder_and_after_text`,
  `delete_surrounding_maps_a_placeholder_restored_by_the_after_side`). Control markers are
  zero-length visible objects, so a range start maps after the start marker and after the end
  marker: an ordinary IME deletion never breaks a control
  (`ime_text::tests::control_markers_are_not_included_in_delete_ranges`). The replacement's undo
  join is scoped to the next `text.insert` at the selection the deletion left; an intervening
  command owns its own step (`body_delete_join_does_not_leak_to_an_intervening_command`).
- Inside an equation, `DeleteSurrounding` erases the counted characters with the equation's own
  transactional command (at most 64 units a side), refusing the whole request if any step cannot
  delete — including a step that would only move the caret into another argument
  (`equation_delete_surrounding_refuses_a_mixed_caret_only_step`); the delete and the following
  commit are one undo group. Byte counts have no reversible mapping into the
  structured tree, so the whole request is refused, the composition is interrupted and the
  replacement the platform sends for that rejected deletion — the immediately adjacent `Commit`,
  or an adjacent `Text` + `Commit` pair — is dropped instead of being inserted beside the
  untouched equation (the pre-edit never lives in the model). Any later `Text`/`Commit` in the
  same raw-input batch is fresh input and applies, as is a later direct commit without a pre-edit;
  no persistent tombstone can swallow it. An over-cap request clears the painted pre-edit and any
  earlier deletion's replacement join before refusing. The equation's surroundings stay explicitly
  unavailable (`ime_equation_delete_is_one_input_method_change`,
  `ime_equation_delete_and_commit_are_one_undo_step`,
  `ime_equation_byte_delete_drops_only_its_immediate_replacement`,
  `over_cap_equation_delete_clears_the_painted_preedit`,
  `over_cap_equation_delete_clears_the_previous_replacement_join`). The engine's checked revision
  on the unavailable stamp proves a successful content change; a refusal, an automatic rewrite or
  an exhausted revision publishes no receipt (`ime_transformed_equation_commits_are_other`,
  `exhausted_ime_revisions_never_certify_equation_or_wide_body_edits`).
- Pre-edit and commit sizes are bounded (the visible window at 4000 bytes, a pre-edit at the same
  cap, a commit at 64 KiB): larger hostile events are ignored rather than painted or inserted
  (`oversized_ime_events_are_ignored`).
- Canonical NFC/NFD Hangul equivalence (#5239): `edit.find`, `edit.replace`, `edit.replaceAll`
  (plain, special codes `^$`/`^?`, wildcards `?`/`*` and regular expressions) and `select.text`
  match precomposed Hangul syllables (`U+AC00..=U+D7A3`, NFC) and conjoining Jamo sequences
  (`L+V+T?`, macOS APFS filenames, Finder or PDF paste, and mixed NFC+NFD runs) canonically and
  return exact UTF-8 byte spans in the paragraph without letting an `LV` query (`하` / `하`) match
  the prefix of an `LVT` syllable (`한` / `한`) (`hangul_canonical_nfc_nfd_find_replace_and_select_text`,
  `hangul_mixed_nfc_nfd_replace_all_preserves_offsets_and_runs`,
  `hangul_lv_query_never_matches_lvt_syllable_prefix`,
  `hangul_wildcard_search_respects_decomposed_syllables`,
  `hangul_nfd_wildcards_quantifiers_classes_specials_and_replace_tokens`).

## Equations

| Keys | Word's result | Test |
|---|---|---|
| in an equation, `1/2` Space `x^2` Space | ½x²: what follows a built fraction, root, script or bar is its own item, not part of the denominator ⁴ | `text_after_a_built_fraction_stays_outside_it`, `a_trailing_operand_keeps_the_item_after_it` |
| in an equation, `y`, then a stacked fraction 1 over 2, then `+3` Space | y·½+3: text before an inserted fraction or pre-script stays outside it, not part of the numerator or base. The linear form writes a space in front (`y 1/2+3`) | `text_before_an_inserted_fraction_stays_outside_it`, `any_two_items_read_back_as_written` |
| in an equation, type, ← (or any arrow), type, ⌘Z | Undo takes back only the typing after the arrow, as a caret move or selection does in body text (#419); not re-observed in Word inside an equation | `moving_the_equation_caret_ends_the_typing_step` |
| in an equation, type until it builds up, ⌘Z | Undo takes back only the build-up: the text comes back as typed with the caret after it, and the next ⌘Z removes the typing before it. After leaving the equation, one ⌘Z takes back its whole edit | `undo_takes_back_one_build_up_at_a_time`, `text_typed_after_a_build_up_in_one_command_joins_its_undo_step`, `one_command_with_several_build_ups_undoes_them_one_at_a_time`, `autocorrect_and_build_up_on_one_space_undo_separately` |

⁴ Reported by a user comparing with Word for Windows side by side; not re-observed on the
Mac reference here. The linear form writes such a structure with a space after it
(`1/2 x^2`) so it reads back the same.

## Known gaps

- Web (#1480): Chrome has been seen moving the caret of eframe's hidden text field to its
  start after the first non-Latin character. Later letters then go in before what was typed
  since the field was last cleared, so `hello` then `мир` gives `риhelloм`. The text is no
  longer repeated, but the cause of the caret jump hasn't been found and isn't worked around.
- Word's body font Aptos isn't installed outside Office; our substitute (Carlito, else Helvetica
  Neue) is wider, so lines wrap earlier than in Word. Needs a metric-matched open substitute.
- Moving paragraphs with Track Changes on isn't recorded as a tracked move; whole table rows
  don't move yet (a selection across cells is refused). Go Back's places aren't mapped through
  later edits (they are clamped to the document).
- Delete or Backspace on a selection from the middle of one paragraph to the middle of the next
  joins them. Word for Windows (2026-10-31) keeps them apart: `Uno| corto.` / `Due| corto.`
  selected between the bars leaves `Uno` and ` corto.`. Typing over the same selection joins
  them in both.
- A no-break space typed after a word (`text.nbsp`, Mod+Shift+Space) does not finish the word for
  AutoCorrect: only a space, punctuation or Enter does, so `teh` stays `teh`. What Word does here
  has not been compared.
- Left / Right next to an equation in a right-to-left or mixed-direction paragraph still step over
  it as one character: those paragraphs take the visual caret path, which doesn't open equations
  (#4138).
- Not yet compared: keystroke-by-keystroke comparison of Correct TWo INitial CApitals, cAPS LOCK
  and table-cell capitals (implemented from Word's AutoCorrect options; Word's exception list
  not compared); the rows marked ¹ above.

## How to compare

- WordCraft: the headless `ui_shot` example (no window, no focus) with `UI_SHOT_FULL=1` prints
  the whole `document.inspect`; drive it with `ui.text` / `ui.key` lines so keys take the real
  input path.
- Word: the machine is shared. Prefer AppleScript that doesn't take focus (open, read
  paragraphs, export PDF). Keystroke runs steal focus and race the person at the keyboard: keep
  them short, read the document back to verify, and ask first. Screenshots of Word's window only,
  under `plan/word/screenshots/`.

## Relative font-size changes

Increase/Decrease Font Size and the one-point shortcuts transform each selected
run from its own resolved size, including paragraph and character style inheritance
(#4903). The existing button steps are unchanged: 20 pt and 10 pt become 22 pt and
10.5 pt with Increase Font Size; Grow Font 1 Point makes them 21 pt and 11 pt.
Decrease Font Size steps one point at a time below 8 pt (8, 7 … 1) and, mirroring
Increase Font Size, by 10 pt above 72 pt (100, 90, 80, 72), as in Word.
A fractional size below 8 pt steps to the whole point below it (7.5 to 7), mirroring
Increase Font Size (7.5 to 8), so both directions land on whole points.
Both commands continue to set normal and complex-script sizes explicitly. Whole-body
selections visit the selected paragraph paths once, without repeated prefix scans.

Partial selections leave surrounding text and paragraph marks alone; fully selected
paragraphs include their marks. Column pieces, selected cells, text-box frames and
the existing word-at-caret/pending-typing targets retain their behavior. Each
command is one Undo step and still obeys editing protection and the 1–1638 pt
limits. Original-fixture engine and Linux CLI/headless UI save/reopen checks cover
this correction; native Windows interaction and Microsoft Word remain untested.

## Formatting at the caret

Tests are in `crates/engine/src/tests.rs`.

| Keys | Word's result | Test |
|---|---|---|
| ⌘B / Font / Size with the caret inside a word | the whole word takes it (Word's default "Select entire word"); at a word start, just after a word or between spaces only typed text does. The Font, Size and Bold… controls show the character before the caret, not blank when the word is mixed | `tests::collapsed_caret_inside_a_word_still_formats_the_whole_word`, `tests::collapsed_caret_state_is_the_run_at_the_caret_not_the_whole_word` |

## Empty paragraph removal

Deleting a paragraph mark whose preceding paragraph was already empty preserves the
following paragraph's paragraph properties and mark formatting. Existing inline runs
remain intact. Delete, Backspace and selected marks share the model operation; joining
two originally non-empty paragraphs retains the first paragraph's properties. Synthetic
regressions cover body, header and cell containers, sections, outline/TOC membership,
DOCX and Undo/Redo (Leaf #152). No new Word or native UI comparison was run.
With an F2 / Shift+F2 source pending, Enter places that rich text at the caret instead of splitting the paragraph (Windows/Linux shortcuts). Without a source, Enter keeps its ordinary behavior.

Change Case: title and sentence case keep words in capitals when the selection contains lowercase letters and follow Word’s word and sentence boundaries.

Underline shortcuts and font effects follow Word: Ctrl+U makes any other underline style single, Ctrl+Shift+D and Ctrl+Shift+W toggle their own style off again, and turning on All Caps/Small Caps, Strikethrough/Double strikethrough or Emboss/Engrave/Outline/Shadow turns its exclusive partners off (Outline and Shadow can both be on) (`tests::char_toggles_word`).

## Enter in a drop cap paragraph

| Keys | Word's result | Test |
|---|---|---|
| Enter after the first letters of a paragraph with a drop cap | the new paragraph is a normal paragraph without a drop cap; the cap stays on the first paragraph (#6788). Enter at offset 0 is left unchanged (not compared with Word). A drop cap that comes from a paragraph style is not cleared. | `enter_in_a_drop_cap_paragraph_makes_a_normal_paragraph`, `split_paragraph_keeps_the_drop_cap_on_the_first_paragraph_only` |

## Revision history

> 2026-12-01 · trivial · P1409: Numbering over paragraphs that already start with a typed label (`1.`, `1)`, `a.`, `i.`) removes the label the list repeats, as a tracked deletion under Track Changes and in one undo step; a label the list does not give, `1.2.3.`, a lone `1.`, `1.Foo` and Bullets keep their text (#6017, from storytold/wordcraft#6023). Readiness estimates unchanged.
> 2026-11-20 · trivial · P0788: deleting a selection that holds the start of a comment or bookmark but not its end keeps it on the text left, and a comment end with no start is not shaded (#3504, from storytold/wordcraft#3529). Readiness estimates unchanged.
> 2026-11-20 · trivial · P0767: whole paragraphs pasted in front of a bookmarked paragraph (a heading's hidden _Toc/_Ref bookmark) go in front of its bookmarks, so the paragraph keeps them, as in Word (from storytold/wordcraft#5435). Readiness estimates unchanged.
> 2026-11-20 · trivial · P0773: in an equation, text after a built fraction, root, script or bar and text before an inserted fraction or pre-script stay outside it (`1/2` Space `x^2` Space gives ½x², #4733); Undo takes back one build-up at a time and an arrow key ends the typing undo step, as in Word; leaving the equation folds its steps into one (from storytold/wordcraft#4747). Readiness estimates unchanged.
> 2026-11-20 · trivial · P0753: Left/Right, Shift+Left/Right and Ctrl+Left/Right step over bookmark, comment-range and permission markers in one keypress, as in Word; Backspace, Delete, Ctrl+Backspace and Ctrl+Delete remove the visible text and keep every marker (from storytold/wordcraft#6220). Readiness estimates unchanged.
> 2026-11-16 · trivial · Track Changes: a paragraph break pasted over tracked text gets its own insertion and not the deletion of the mark it split, so Accept All keeps the pasted paragraphs and Reject All restores the originals (#4530).
> 2026-11-16 · trivial · P0650: Enter keeps a selected picture or shape; line, page and column breaks go before it and keep it selected (#4126, from storytold/wordcraft#4188). Readiness estimates unchanged.
> 2026-11-16 · trivial · A list item that changes level (Change List Level, Tab, Shift+Tab) drops its direct indent and takes the new level's indents, as in Word (#4287).
> 2026-11-16 · trivial · P0638: Ctrl+Enter (Cmd+Enter on macOS) at paragraph end adds an empty paragraph after the page break and moves the caret there; ribbon Page Break uses the same command behavior. Mid-paragraph and table-cell insertion stay unchanged. Readiness estimates unchanged.

> 2026-11-15 · trivial · P0610: Advanced options adds Use the Insert key for paste (off by default); plain Insert uses `edit.paste` and takes priority over the overtype switch. Shift+Insert and Ctrl+Insert are unchanged. Readiness estimates unchanged.

> 2026-11-14 · trivial · P0514: Ctrl+Space and Clear All Formatting keep highlighting; Ctrl+Space also removes the character style and Ctrl+Q a directly applied bullet or number, as measured in Word. Readiness estimates unchanged.

> 2026-11-14 · trivial · P0511: Select Sentence, F8 and Delete Previous Sentence recognize closing quotes/brackets, tabs, line breaks and terminator runs. Readiness estimates unchanged.

> 2026-11-21 · trivial · P0843: an input method's delete-around-the-caret request (bytes or characters, before or after the caret) is refused when it would remove text hidden by a tracked deletion or one end of a content control without the other; a macro run through the input method keeps its steps' content, state and AutoCorrect effects without counting as one direct IME edit (from storytold/wordcraft#4342). Readiness estimates unchanged.

| Date | Change | Summary |
|---|---|---|
| 2026-12-01 | trivial | A combining mark typed alone (an Arabic haraka, a Hebrew point, an accent) takes the direction of the character before it, so in reopened right-to-left text it stays in its letter's run and the font places it on the letter; typed letters still take their direction from themselves (#1543). It landed in a run of its own and was drawn beside the letter (#6766, from storytold/wordcraft#6923) |
| 2026-12-01 | trivial | Ctrl+Left / Right and Ctrl+Backspace / Delete move over a typographic apostrophe inside a word, as over `'`: `dell’Italia` and `l’anno` no longer stop at the `’` (#6588, from storytold/wordcraft#6897); not yet keystroke-compared with Word |
| 2026-11-30 | trivial | Bold and other character formats at a caret, and double-click, take a word with a typographic apostrophe whole (`don’t`, `dogs’`), as Word for Windows does; the thesaurus looks up a quoted word without its quotes and a synonym keeps them (#6517, from storytold/wordcraft#6520) |
| 2026-11-29 | trivial | Page break: Ctrl+Enter, Insert › Page Break and Layout › Breaks › Page put the break in a paragraph of its own and the caret on the next page, also in the middle of a paragraph, so one Enter after it starts a line on the new page, as in Word; Backspace and Delete by it join paragraphs as usual (from storytold/wordcraft#3404) |
| 2026-11-29 | trivial | Replace with: a typed `"` or `'` goes in curly by the typing rule when smart quotes are on; coded quotes stay straight; a match already curled the same kind is left and not counted (#7307, from storytold/wordcraft#7949) |
| 2026-11-21 | trivial | Paste of several formatted paragraphs: the first keeps its source paragraph formatting instead of the destination's style, as in Word (#3303, from storytold/wordcraft#3319) |
| 2026-11-20 | trivial | Decrease Font Size steps one point below 8 pt and 10 pt above 72 pt, as in Word; a fractional size below 8 pt steps to the whole point below it (7.5 to 7), mirroring Increase Font Size (7.5 to 8), so both directions land on whole points. |
| 2026-11-16 | trivial | Input methods: committing a composition puts the caret after the committed text at once; before, it glided from its place in the wider marked text, back over the new text. |
| 2026-11-16 | trivial | P0666: with Track Changes on, Delete Rows and Delete Table mark each row a tracked deletion (`w:trPr/w:del`) under the text's revision; Accept removes the rows (and a table left without rows), Reject keeps them, and Accept on a selection takes a row's deletion only when the selection covers the row or the caret is in it, as in Word (#4647). Readiness estimates unchanged. |
| 2026-11-16 | trivial | P0689: Track Changes: Replace Document Text (`document.setText`) records the old text as deleted and the new as inserted when tracking is on; before, it replaced the text with no revisions, so Reject All couldn't restore it. With tracking on, a body with a table is refused (#4531, from storytold/wordcraft#4532). |
| 2026-11-16 | trivial | P0661: Up/Down leave a selection from its start or end, and Tab / Shift+Tab select the content of the cell they move to, as in Word (#1771). |
| 2026-11-16 | trivial | P0656: Correct TWo INitial CApitals keeps unknown corrected words such as DMs as typed; spelling-language and active replacement lookups allow THe, TWo and replacement typos (#4248, #4829). |
| 2026-11-15 | trivial | P0631: Shift+End selects an interior paragraph mark; typing and partial-paragraph deletion preserve it. Home/End collapse selections by line. Existing smart spacing and IME effects retained; readiness estimates unchanged. |
| 2026-11-14 | trivial | P0516: Ctrl+U, Ctrl+Shift+D and Ctrl+Shift+W toggle underline styles as in Word; All Caps/Small Caps, Strikethrough/Double strikethrough and Emboss/Engrave/Outline/Shadow switch each other off. |
| 2026-11-14 | trivial | P0513: title and sentence case preserve words in capitals in selections containing lowercase letters and follow Word’s word and sentence boundaries. |
| 2026-11-15 | trivial | Enter in a paragraph with a drop cap: the new paragraph gets no drop cap (#6788); synthetic coverage, offset 0 unchanged and not compared with Word |
| 2026-11-15 | trivial | Paste Formatting row: Ctrl/Cmd+Shift+V pastes the picked-up formatting, else text only; Ctrl/Cmd+Shift+C no longer arms the Format Painter (#1537, #4943); the chord's V release never pastes again (Shift up first); web text paste relies on the browser sending its paired Paste event, and the formatting paste drops that event only within about a second |
| 2026-11-20 | minor | German text from storytold/wordcraft#2664: German quotes, apostrophe, abbreviations and ordinals; AutoFormat Now also uses the text's language for quotes (#735) |
| 2026-11-08 | trivial | German text (#735 review): with Track Changes on, a provisional ‘ becomes the apostrophe only inside the author's own tracked insertion; the input method is told the text changed (from storytold/wordcraft#2664) |
| 2026-10-31 | trivial | German text (#735 review): a sentence ends inside “ ‘ » ›; a language set at the caret picks the next quote; deleted German exceptions are honoured; `de-Latn-CH` is Swiss; a German sentence starting with a quote is capitalised inside it; TWo INitial CApitals works inside „…“ and «…»; empty quotes close („“, «»); an earlier English ‘…’ doesn't close a German ‚; an apostrophe inside ‚…‘ (‚Wie geht’s?‘) (from storytold/wordcraft#2664) |
| 2026-10-31 | minor | German text: smart quotes „…“ and ‚…‘ (Swiss «…» and ‹…›), apostrophe ’ after a letter; German abbreviations and ordinal numbers don't end a sentence (#735) (from storytold/wordcraft#2664) |
| 2026-11-21 | minor | Numbering, Bullets and Multilevel List continue the matching list above past plain paragraphs; Restart at 1 and the new Set Numbering Value… carry the rest of the list with them (#5245; WordCraft's rule, not yet compared with Word) |
| 2026-11-04 | trivial | Ctrl+K on a selection: a changed Text to display replaces the selected text before it is linked |
| 2026-11-07 | trivial | Removing an already-empty paragraph preserves the following paragraph properties, mark and inline formatting. Delete, Backspace, selected marks, outline/TOC, DOCX and Undo/Redo have synthetic coverage (Leaf #152); no new Word or native acceptance run. |
| 2026-11-06 | trivial | AutoFormat Now (Ctrl+Alt+K): quotes, dashes and typed list labels in existing text, one undo step |
| 2026-11-08 | trivial | AutoFormat Now: tracked under Track Changes and Tracked changes protection (Reject All restores, own insertions rewritten in place), skips locked content controls, keeps labels inside field results and labels with a deleted character, linear in the body size |
| 2026-11-16 | trivial | AutoFormat Now: a dash or list label only partly typed by the author under Track Changes is tracked, not rewritten in place, so Reject All restores the original; the doc says how protection exceptions and formatting restrictions treat the command |
| 2026-11-07 | trivial | P0087: Word's accent-composition shortcuts and direct inverted question/exclamation marks on Windows/Linux; composed characters use ordinary typing, formatting and undo, and AutoCorrect leaves the first letter of a word containing one as typed |
| 2026-10-30 | trivial | Equations: `\int` + Space waits for its limits; `_x^y` then Space builds them, Space alone builds the operator without, typing goes into its operand, and Enter or an arrow key builds it without going into the operand (#4917). Review: any character that can't continue `\name` corrects it (`\int_0^1`, `\alpha+`), and `∫∫` takes the operand into the inner operator; the Word rows are now observed in Word for Windows on #4938, Enter, arrows and `∫∫` are not |
| 2026-11-06 | trivial | Track Changes: resolving away an empty paragraph with a section break removes it whole; the next paragraph keeps its style (#5667) |
| 2026-11-20 | trivial | File › Options › Proofing › Space between sentences: two spaces after a sentence can be right, or not checked (#5648) |
| 2026-11-03 | trivial | Alt+numpad codes type their character in text boxes too (Find what, dialog fields), not the digits or nothing (#4403) |
| 2026-11-03 | trivial | Find smart-quoted text with a keyboard apostrophe (#5388); exact search modes and replacement spelling preserved. |
| 2026-11-14 | trivial | P0476: Ctrl+Shift+Enter in a table splits it; Alt+Shift+Up/Down in a table move whole rows, as measured in Word |
| 2026-11-06 | trivial | P0079: F2 / Shift+F2 relocate or copy selected rich text on Enter; Esc and edits cancel. |
| 2026-11-01 | minor | English spelling by dialect from SCOWL 2026: typed British, Canadian and Australian text, modern words and ordinals pinned (#40, #520, #1281, #1045; CP2) |
| 2026-10-31 | minor | #3693: Delete Previous Sentence command and keyboard dispatch, with sentence/paragraph/cell, selection, undo and tracking regressions. Additional WordCraft behavior; Word-parity estimates unchanged. |
| 2026-10-31 | trivial | Shift+End on a paragraph's last line selects its mark, and Shift+Home after a selection that ends past a mark goes to that line's start. Home and End collapse a selection to the start of the line where it starts and the end of the line where it ends. Typing over a selection that ends with a mark keeps it, and so do Delete and Backspace when the selection starts inside a paragraph. Checked in Word for Windows. Known gap: Delete from mid-paragraph to mid-paragraph |
| 2026-11-02 | trivial | Canonical NFC/NFD Hangul matching in `edit.find`, `edit.replace`, `edit.replaceAll` (including wildcards, quantifiers, character classes and capture tokens) and `select.text` without splitting `LVT` syllables (#5239). |
| 2026-10-29 | trivial | Relative font-size commands preserve mixed sizes in the selection (#4903); existing button steps and one-point shortcuts are unchanged; readiness estimates unchanged |
| 2026-10-28 | trivial | Highlighting at a caret leaves the word alone and sets the colour for what is typed next (#4086). |
| 2026-10-28 | trivial | Arabic Backspace removes one combining mark and keeps its base letter (#4757); stored mark order, caret/forward-Delete and other-script behavior retained; original synthetic command/history/protection/save-reopen checks, no native Word comparison; readiness estimates unchanged |
| 2026-10-27 | trivial | Backspace after a floating shape's anchor at a paragraph start joins paragraphs and keeps the shape (#4592) |
| 2026-10-25 | trivial | AutoFormat: a tracked heading, and a tracked border line at the top of a story, replace another author's formatting change on the paragraph instead of keeping it |
| 2026-10-25 | trivial | Tests and notes: border lines with formatting markup off, after the author's own formatting change and in a locked content control; Reject All keeps a `+---+` table; Tab in a table cell with tab indents on; Backspace before an indented paragraph with them off; narrow no-break and figure spaces before an AutoCorrect word; a no-break space typed after a word listed as a known gap |
| 2026-10-30 | trivial | Editing keys: Left and Right step into an equation next to the caret, at its start or end, and leave it on the far side; not yet in right-to-left paragraphs (#4138) |
| 2026-11-20 | trivial | Equation editing refuses excessive nesting with atomic command failure; empty slots, native matrix/list arrays and table context count (#3618). |
| 2026-10-25 | trivial | Highlight decisions include fully selected paragraph marks in whole cells and ordinary ranges, including empty paragraphs; partial text columns exclude unselected marks (#4085). |
| 2026-10-25 | trivial | Highlight toggle checks the full target beyond 10,000 runs without collecting resolved formatting; mixed and inherited tails and Undo/Redo covered (#4085). |
| 2026-10-24 | trivial | Input methods: reject queued old-composition replacements before mutation after body/equation target replacement (new regression validation pending); equation `DeleteSurrounding` is one transactional command whose checked revision proves a receipt; a caret-only step in a mixed request refuses the whole deletion, and an over-cap request clears the painted pre-edit and the previous replacement join; a refused byte-counted equation deletion drops only the immediately adjacent stale replacement, never a later direct commit; a tracked own-insertion shifts the following range; a body deletion maps signed placeholder growth/shrink, keeps control markers outside the range and scopes its replacement undo join to the matching `text.insert`; refusals clear the painted pre-edit and joins; AutoCorrect/AutoFormat classification compares the paragraph as typed; equation replacement interrupts the composition |
| 2026-10-24 | trivial | AutoCorrect: a word typed after a no-break space or an ideographic space is corrected as after a plain space |
| 2026-10-24 | trivial | Highlight shortcut toggles the last chosen colour off when the whole selection has it; explicit colour commands remain setters (#4085). |
| 2026-10-24 | trivial | AutoFormat As You Type: `*Bold* and _italic_ as real formatting` turns `*word*` bold and `_word_` italic without the marks; off by default |
| 2026-10-23 | trivial | Input methods: a replaced body (Replace Document Text, version restore, Compare, Undo/Redo) starts a new context and interrupts the composition; smart quotes off keeps an IME quote an `InputMethod` change; equation `DeleteSurrounding` erases counted characters; bounded pre-edit/commit sizes; a partly refused two-sided deletion is rolled back |
| 2026-10-22 | trivial | Input methods: while composing, the caret and the candidate window follow the input method's cursor inside the marked text |
| 2026-10-21 | trivial | Bullets and Numbering toggle off style-inherited lists at their effective level, including basedOn chains and numbered ListParagraph styles; other paragraphs and list definitions stay unchanged (related to #3459) |
| 2026-10-21 | trivial | List AutoFormat (`- `, `1. `, …) triggers at the start of an already-written paragraph, not only a fresh empty one; checked in Word for Windows (#3352) |
| 2026-10-19 | trivial | Input methods: boxes that keep the keyboard ask for focus only while they lack it, so the input method isn't reset every frame (#2986) |
| 2026-10-19 | trivial | Delete on whole selected cells (rows, columns, the table, a cell) leaves one empty paragraph in each, with the cell's last paragraph's formatting; nested tables go too (#2802) |
| 2026-10-19 | trivial | Ctrl+Tab (⌥Tab on macOS) types a tab character in a table cell (#3137) |
| 2026-10-16 | trivial | AltGr on Linux (Wayland) types ś, ł, ż… instead of opening KeyTips: the modifiers event without Alt that follows the Right Alt key no longer reads as Alt let go, and a bare AltGr tap doesn't open KeyTips (#2388) |
| 2026-10-20 | trivial | AutoFormat As You Type: optional "Add a period with double-space" (off by default), undoable (#2848) |
| 2026-10-15 | trivial | Three-column header/footer preset: first-cell caret, Tab navigation, independent formatting and undo/redo regression coverage (#2197) |
| 2026-10-18 | trivial | Typing over a selection takes the first selected character's formatting, also when the selection was made right to left (#2879) |
| 2026-10-17 | trivial | A table inserted in a right-to-left paragraph is a right-to-left table, so Tab moves to the cell on the left (#2634) |
| 2026-10-15 | trivial | Backspace after a section break and Delete before it remove the break, also one on the last paragraph's mark; the text takes the following section's setup and keeps the headers it showed (#2127) |
| 2026-10-15 | trivial | Enter on an empty nested list item whose numbering comes from its paragraph style (List Number 2) moves it up a level instead of adding another item (#2143) |
| 2026-10-18 | trivial | Smart quotes open after `«` `‹` `„` `‚` and after the other kind of opening quote, so nested quotes curl correctly |
| 2026-10-15 | minor | AutoCorrect: undoing the capital's own step (or backspacing it and retyping) adds an exception; "Automatically add words to list" switches (#1857) |
| 2026-10-16 | trivial | #1793: a heading-list preset keeps paragraphs already in a Heading style at their level and makes other paragraphs Heading 1 (rechecked in Word for Mac); undo test |
| 2026-10-16 | trivial | #1793: a heading-linked Multilevel List preset makes every selected paragraph its first level (Heading 1), checked in Word for Mac; `1. ` in a heading checked in Word; a single Heading 2 becoming Heading 1 is unchecked |
| 2026-10-15 | trivial | Numbered headings (#1793): a heading-linked Multilevel List numbers headings through their styles, so a new Heading 2 after the list is numbered by itself; Numbering and `1. ` keep a heading a heading; applying a numbered heading style numbers the paragraph |
| 2026-10-15 | trivial | Add the missing `-->` → `→` AutoCorrect entry (#2223), with typing, undo and preference regression coverage; existing arrow bullets unchanged |
| 2026-10-15 | trivial | Input methods (#1480 review): the rewritten text keeps its formatting, doesn't overtype, keeps the typing undo group; AutoCorrect/AutoFormat reset the web text field; desktop doesn't receive `DeleteSurrounding` |
| 2026-10-15 | trivial | Input methods: `DeleteSurrounding` erases around the caret, so web typing in non-Latin text no longer repeats; Chrome's caret jump in the hidden field is listed as a known gap (#1480) |
| 2026-10-15 | minor | Backspace with a whole table, whole rows or whole columns selected deletes them; Delete clears them; a selection covering a table and the text beside it removes the table (#1844) |
| 2026-10-16 | trivial | Smart quotes in Hebrew follow logical order; ” (not gershayim) in acronyms, as Word does (#1670) |
| 2026-10-15 | trivial | Paste: plain text from another program pastes as Keep Text Only does. Every line takes the formatting of the paragraph it lands in (a right-to-left paragraph stays right-to-left), and empty lines stay empty paragraphs |
| 2026-10-15 | trivial | Spelling as you type: the word being typed, apostrophes and hyphens included, is not marked until the caret leaves it; F7 and the Spelling pane still report it (#1552) |
| 2026-11-19 | minor | Collapsed headings Word-checked (#1745 fix round 1): Enter, Delete and Backspace next to a fold only expand it first; Find (and Go To, `select.text`, `caret.set`, paste) opens the fold |
| 2026-11-19 | minor | Collapsed headings (#1745): Right from the end of a collapsed heading goes to the next heading shown (Word for Mac); the arrows skip the hidden text both ways; typing at the heading's end doesn't expand it; Enter in it expands it (WordCraft's choice) |
| 2026-11-21 | trivial | Ribbon Font/Size/Bold show the character before a collapsed caret, and a toggle there follows it; the Font box shows the East Asian font in CJK text (#1418) |
| 2026-10-14 | trivial | Shift+Delete cuts the selection, and does nothing without one, on macOS and Linux too, as in Word for Windows (#1669); Shift+Backspace already erased (#707) |
| 2026-10-13 | trivial | Select All then Delete or Backspace removes a table the document starts with (#1198) |
| 2026-10-12 | trivial | Editing keys: Down and Up from the start of a line beside a table go into it instead of skipping it (#1007) |
| 2026-10-12 | trivial | Sample-text formulas on Enter (#1067), exact matching, bounded parameters, original English and one-step undo |
| 2026-10-13 | minor | Alt+numpad decimal character codes: the ANSI code page with a leading 0, the OEM page without (the system locale's on Windows: 1250–1254, 437/737/850/852/857/866), Unicode above 255 (#961) |
| 2026-10-13 | trivial | Fields: text typed or pasted just after a field (a Zotero citation) goes outside it (#898) |
| 2026-10-15 | trivial | AutoCorrect: Turkish/Azerbaijani case mapping (i↔İ, ı↔I), no combining dot from İ (#1923) |
| 2026-10-14 | trivial | Track Changes: a table delete over text already marked deleted changes nothing, so Reject All still restores it (#1329 review 2) |
| 2026-10-14 | trivial | Track Changes: empty tables are removed under tracking; Delete Columns leaves merged cells that keep a column; repeated Change Case reads only live text (#1329 review) |
| 2026-10-14 | trivial | Track Changes: table deletes mark the cells' text deleted and keep the table; Change Case is a tracked delete+insert (differs from Word's hidden formatting revision); Unlink Fields stays untracked; all three refuse locked content controls (#1329) |
| 2026-10-12 | trivial | Track Changes: Accept All after a tracked delete from a paragraph end keeps the next paragraph; Reject All after typing into an empty paragraph keeps it (#864) |
| 2026-10-12 | trivial | macOS: ⌘← / ⌘→ go to the line's start and end instead of moving by word (#954) |
| 2026-10-12 | minor | AutoCorrect: Correct TWo INitial CApitals, accidental cAPS LOCK, capitalize first letter of table cells (#544) |
| 2026-10-12 | trivial | Editing keys: Shift+Right at the end of a cell's text selects the cell first, then the next cell with it (#971) |
| 2026-10-11 | minor | Text direction: right-to-left letters typed into an empty paragraph make it right-to-left; existing paragraphs keep theirs (#713) |
| 2026-10-12 | trivial | AutoCorrect: untagged text follows the editing language; English decided as proofing does (#835 review) |
| 2026-10-11 | trivial | Grammar proofing (not AutoCorrect) no longer suggests capitalising a sentence after `...` or `…` (`proof::tests::ellipses_do_not_start_sentences`) |
| 2026-10-12 | minor | AutoCorrect: the English replacement list applies only to English (or untagged) text; Polish `i` stays (#835) |
| 2026-10-11 | minor | AutoFormat tables from `+---+`, arrow bullets, smileys inside words, undo after a border line (#546) |
| 2026-10-11 | trivial | Outline view keys: expand/collapse, Show Level, moving and promoting with collapsed content (#493) |
| 2026-10-11 | minor | Editing options: typing replaces selection, overtype and the Insert key (#485) |
| 2026-10-11 | minor | Pasted paragraph breaks: tracked under Track Changes (#417), kept in a list by Keep Text Only (#422) |
| 2026-10-11 | minor | Complex scripts: caret by syllable, Backspace by character (#604) |
| 2026-10-11 | minor | Undo rows: a selection ends the typing group (#419); Undo of Bold at the caret restores unbolded typing (#424) |
| 2026-10-11 | minor | Names of days capitalised; AutoCorrect Options (user entries, deleted built-ins, exceptions, every AutoCorrect/AutoFormat switch) change typing (#412) |
| 2026-10-11 | minor | Editing keys: Move Paragraph Up/Down, Promote/Demote, Go Back (Shift+F5), Alt+X (#343) |
| 2026-10-11 | minor | Hyperlinks: text typed at either end of a link or after Enter stays outside it (#413) |
| 2026-10-10 | trivial | Status line, revision history and cross-links added |
| 2026-10-10 | minor | Track Changes rows: tracked Enter, Backspace and Delete on paragraph marks (#244) |
| 2026-10-10 | major | First version: lists, AutoCorrect and AutoFormat as you type, observed against Word (#204) |
| 2026-10-15 | trivial | Text direction: typed and inserted text takes its direction from its own letters, not the caret's run; spaces typed into reopened Hebrew draw in the Latin font until reopened (#1543) |

| 2026-10-27 | trivial | Backspace after a floating shape's anchor at a paragraph start joins paragraphs and keeps the shape (#4592) |
| 2026-10-31 | trivial | `*bold*` and `_italic_` also convert when a closing bracket or quote follows the closing mark: `(*see note*)` (#4098) |
| 2026-11-14 | trivial | AutoCorrect's symbol entries as Microsoft 365 Word's: `(e)` → €, `:)` → 😊, `;)` `;-)` → 😉, `:-|` → 😐, `-->` `<--` `==>` `<==` `<=>` → Wingdings arrows; `->` `<-` `=>` stay as typed |
| 2026-11-14 | trivial | Applying a paragraph style clears direct paragraph formatting (indents, alignment, spacing, keeps, tabs, borders, shading, outline level) and a direct bullet or number, for every paragraph style |
| 2026-11-15 | trivial | Use smart cursoring (on by default): after scrolling the caret out of view, a plain arrow key puts it at the top of the window instead of scrolling back |
| 2026-11-15 | trivial | Smart cut and paste: deleting, cutting or pasting a word fixes the spaces around it, as measured in Word (`smartCutPaste`, `pasteAdjustWordSpacing`) |
| 2026-11-16 | trivial | Equations: a named function keeps its argument's visible parentheses through build-up, conversion and save; compound arguments are grouped invisibly (#4674) |
| 2026-11-16 | trivial | Up and Down in a table broken across pages keep the caret in its column, skip a repeated header row and follow a split cell's continuation lines (#3591, from #3996) |
| 2026-11-20 | trivial | Paste: a table pasted over selected table cells overwrites them from the top-left cell, adding rows below as needed (Word's Overwrite Cells); a caret in one cell still nests the table (from #5738) |
| 2026-11-29 | trivial | Enter at the start of a table that opens the document puts an empty paragraph above it, as in Word (from #8143) |
| 2026-11-30 | trivial | Ctrl+Right and Ctrl+Left stop at a punctuation run as one stop with its spaces, treat `_` as punctuation and keep apostrophes in words, as Word measured (`word_stops_word`) |
| 2026-12-01 | trivial | Insert › Link: a selection of more than one line, or holding a picture or field, shows `<<Selection in Document>>` read-only in Text to display (#8286) |
| 2026-12-01 | trivial | Left/Right and Ctrl+Left/Right step over tracked text that No Markup, Simple Markup or Original hides, as in Word (#8268) |
| 2026-12-04 | trivial | Page Up on the first page goes to the story's start and Page Down on the last page to its end (#8200); Left/Right in bidirectional text skip hidden tracked deletions, and enter a shown equation across one; Bold, Italic, Underline and the other toggles on a partly formatted selection follow its first character (#6516); a column selection is not one line of text for Insert › Link (#8581), as in Word (from storytold/wordcraft e874c67147, b6488c5773, a937df1bb7, 04cd0ca6fd, 7612fe17db, 824a5e2c1d, da072c3e74) |
| 2026-12-04 | trivial | Left/Right follow what the editor shows of tracked deletions, also with deletions in balloons and the Hidden deletion or moved-from mark (#8746, already so here; tests ported); in No Markup they skip a wholly deleted paragraph (#8743), as in Word (from storytold/wordcraft 5ca9917471, 37c8061088) |
| 2026-12-04 | trivial | Ctrl+Left/Right take the word stops of the text shown, so text the view leaves out (No Markup, balloons, the Hidden deletion mark) joins the shown text around it, and they pass over a wholly deleted paragraph the view leaves out, as in Word (#8772, #9030, #9031; from storytold/wordcraft 7888d77bbd) |
| 2026-12-04 | trivial | Ctrl+K: a changed Text to display that a selection can't take is reported on the status line and as a `warning` in the `insert.link` result (#8541) |
| 2026-12-05 | trivial | Left/Right in vertical text go on to the next / previous page's column at a page break instead of stepping along the text, as in Word (#9151) |
