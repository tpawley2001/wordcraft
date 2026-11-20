//! Review tab: comments, track changes, word count, spelling (via the proofing hook).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::{Comment, Paragraph, PartKind, Pos, StoryRef, para_block};

use super::{fmt_revisions, now_iso, pos_json, sel_result};
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

mod changes;
mod comments;
mod passive;
mod proofing;
mod readability;

pub(crate) use changes::StyleTarget;
pub use changes::{
    DELETION_TEXT_CHARS, DeletionBalloon, deletion_balloons, format_changes, has_deletions, has_format_changes, move_changes, tracked_changes,
    tracking_json,
};
use changes::{list_changes, nav_change, resolve_all_then, resolve_sel_then, tracking_options};
use comments::{
    comment_at_caret, comments_change, delete_comment, edit_comment, list_comments, nav_comment, new_comment, reply, validate_comment_id,
};
pub use comments::{comment_list, comment_range_at_caret};
use proofing::{all_issues, issue_at, next_issue, suggestions, thesaurus, word_count};
use readability::readability;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("review.newComment", "New Comment", "Review › Comments", new_comment).key(super::mac_or("Mod+Alt+A / Mod+Alt+M", "Mod+Alt+M")).params(r#"{"text": string}"#),
        CommandSpec::new("review.reply", "Reply", "Review › Comments", reply)
            .params(r#"{"id": non-negative 32-bit JSON integer, "text": string}"#)
            .when(comments_change),
        CommandSpec::new("review.editComment", "Edit Comment", "Review › Comments", edit_comment)
            .params(r#"{"id": non-negative 32-bit JSON integer, "text": string}"#)
            .when(comments_change),
        CommandSpec::new("review.deleteComment", "Delete", "Review › Comments", delete_comment).params(r#"{"id"?: non-negative 32-bit JSON integer (omit to use the caret), "all"?: bool}"#),
        CommandSpec::new("review.resolveComment", "Resolve", "Review › Comments", |s, v| {
            validate_comment_id(v)?;
            let id = p::u64(v, "id").map(|x| x as u32).or_else(|| comment_at_caret(s)).ok_or_else(|| CmdError::Params("`id` required".into()))?;
            let c = s.doc.comments.get_mut(&id).ok_or_else(|| CmdError::Params("no such comment".into()))?;
            c.resolved = p::bool(v, "value").unwrap_or(!c.resolved);
            sel_result(s)
        })
        .params(r#"{"id"?: non-negative 32-bit JSON integer (omit to use the caret), "value"?: bool (omit to toggle)}"#),
        CommandSpec::new("review.nextComment", "Next", "Review › Comments", |s, _| nav_comment(s, 1)).pure(),
        CommandSpec::new("review.previousComment", "Previous", "Review › Comments", |s, _| nav_comment(s, -1)).pure(),
        CommandSpec::new("review.comments", "Show Comments", "Review › Comments", list_comments).pure(),
        CommandSpec::new("review.trackChanges", "Track Changes", "Review › Tracking", |s, v| {
            s.doc.settings.track_changes = p::bool(v, "value").unwrap_or(!s.doc.settings.track_changes);
            Ok(json!({"value": s.doc.settings.track_changes}))
        })
        .params(r#"{"value"?: bool (omit to toggle)}"#)
        .key("Mod+Shift+E"),
        // Review › Track Changes › Lock Tracking: keeps Track Changes on under a password (which
        // may be empty), as Restrict Editing's "Tracked changes" mode does.
        CommandSpec::new("review.lockTracking", "Lock Tracking", "Review › Tracking", lock_tracking)
            .params(r#"{"password"?: string (may be empty), "unlock"?: bool (stop it; the password is required when one was set)} → {"locked": bool}"#),
        CommandSpec::new("review.acceptAll", "Accept All Changes", "Review › Changes", |s, v| resolve_all_then(s, v, true))
            .params(r#"{"stopTracking"?: bool (also turn Track Changes off)}"#),
        CommandSpec::new("review.rejectAll", "Reject All Changes", "Review › Changes", |s, v| resolve_all_then(s, v, false))
            .params(r#"{"stopTracking"?: bool (also turn Track Changes off)}"#),
        CommandSpec::new("review.accept", "Accept", "Review › Changes", |s, v| resolve_sel_then(s, v, true))
            .params(r#"{"next"?: bool (then select the next change)}"#),
        CommandSpec::new("review.reject", "Reject", "Review › Changes", |s, v| resolve_sel_then(s, v, false))
            .params(r#"{"next"?: bool (then select the next change)}"#),
        CommandSpec::new("review.nextChange", "Next Change", "Review › Changes", |s, _| nav_change(s, 1)).pure(),
        CommandSpec::new("review.previousChange", "Previous Change", "Review › Changes", |s, _| nav_change(s, -1)).pure(),
        CommandSpec::new("review.markup", "Display for Review", "Review › Tracking", |s, v| {
            s.view.show_markup = p::str(v, "value").map(|m| m != "noMarkup" && m != "original").unwrap_or(!s.view.show_markup);
            // Without markup, deletions leave the layout.
            s.relayout();
            Ok(json!({"showMarkup": s.view.show_markup}))
        })
        .pure(),
        CommandSpec::new("review.trackingOptions", "Track Changes Options", "Review › Tracking", tracking_options)
            .params(
                r#"{"comments"?: bool, "ink"?: bool, "insertionsDeletions"?: bool, "formatting"?: bool, "balloons"?: "revisions|inline|commentsAndFormatting", "commentDisplay"?: "margin|selected", "insertMark"?: "underline|doubleUnderline|bold|italic|strikethrough|colorOnly|none", "insertColor"?: "byAuthor" | "RRGGBB", "deleteMark"?: "strikethrough|doubleStrikethrough|hidden|caret|hash|underline|doubleUnderline|bold|italic|colorOnly|none", "deleteColor"?: "byAuthor" | "RRGGBB", "changedLines"?: "outside|left|right|none", "changedLinesColor"?: "auto" | "RRGGBB", "trackFormatting"?: bool, "moveFromMark"?: (as deleteMark; none = plain text, no colour), "moveFromColor"?: "byAuthor" | "RRGGBB", "moveToMark"?: (as insertMark; none = plain text, no colour), "moveToColor"?: "byAuthor" | "RRGGBB", "trackMoves"?: bool (the document's setting; off = a cut and paste is a deletion and an insertion, not a move)} → the options (omit all to read them)"#,
            )
            .pure(),
        CommandSpec::new("review.wordCount", "Word Count", "Review › Proofing", word_count)
            .params(r#"{"includeTextBoxes"?: bool}"#)
            // ⌘⇧G is Find Previous on macOS.
            .key(super::non_mac("Mod+Shift+G"))
            .pure(),
        CommandSpec::new("review.readability", "Readability Statistics", "Review › Proofing", readability)
            .params(r#"{} → {"words", "characters", "paragraphs", "sentences", "syllables", "passiveCount", "passiveSentences" (whole percent, integers), "sentencesPerParagraph", "wordsPerSentence", "charactersPerWord", "fleschReadingEase", "fleschKincaidGrade" (unrounded): the selection, else the main text}"#)
            .pure(),
        CommandSpec::new("review.showReadability", "Show readability statistics", "File › Options › Proofing", |s, v| {
            s.prefs.show_readability = p::bool(v, "value").unwrap_or(!s.prefs.show_readability);
            Ok(json!({"value": s.prefs.show_readability}))
        })
        .params(r#"{"value"?: bool (omit to toggle)}"#)
        .pure(),
        CommandSpec::new("review.changes", "Reviewing Pane", "Review › Tracking", list_changes).pure(),
        CommandSpec::new("review.spelling", "Spelling & Grammar", "Review › Proofing", next_issue)
            .key(super::mac_or("F7 / Alt+F7 / Mod+Alt+L", "F7 / Alt+F7"))
            .params(r#"{"wrap"?: bool (default true; false stops at the end of the current story)}"#)
            .pure(),
        CommandSpec::new("review.issues", "Proofing Issues", "Review › Proofing", all_issues).pure(),
        CommandSpec::new("review.suggestions", "Spelling Suggestions", "Review › Proofing", suggestions).params(r#"{"pos"?: Pos}"#).pure(),
        CommandSpec::new("review.addToDictionary", "Add to Dictionary", "Review › Proofing", |s, v| {
            let w = match p::str(v, "word") {
                Some(w) => w.to_string(),
                None => issue_at(s, &s.sel.focus.clone())
                    .map(|(a, b, _)| s.doc.para_at(&a).and_then(|p| p.text.get(a.off..b.off).map(str::to_string)).unwrap_or_default())
                    .unwrap_or_default(),
            };
            if w.is_empty() {
                return Err(CmdError::Params("no word".into()));
            }
            // The same rule as loading the dictionary file, so a word added is never dropped later.
            if wordcraft_proof::custom_word(&w).is_none() {
                let max = wordcraft_proof::MAX_CUSTOM_WORD_CHARS;
                return Err(CmdError::Params(format!("{w:?} isn't a single word of at most {max} characters")));
            }
            wordcraft_proof::add_word(w.trim());
            s.persist_user_dictionary(&[]);
            s.relayout();
            Ok(json!({"added": w}))
        })
        .params(r#"{"word"?: string}"#)
        .pure(),
        CommandSpec::new("review.ignoreAll", "Ignore All", "Review › Proofing", |s, v| {
            let w = match p::str(v, "word") {
                Some(w) => w.to_string(),
                None => issue_at(s, &s.sel.focus.clone())
                    .map(|(a, b, _)| s.doc.para_at(&a).and_then(|p| p.text.get(a.off..b.off).map(str::to_string)).unwrap_or_default())
                    .unwrap_or_default(),
            };
            // For this session only, as in Word: not added to (or saved with) the dictionary.
            if !w.trim().is_empty() {
                wordcraft_proof::ignore_word(w.trim());
            }
            s.relayout();
            Ok(json!({"ignored": w}))
        })
        .pure(),
        CommandSpec::new("review.applySuggestion", "Change", "Review › Proofing", |s, v| {
            let text = p::req_str(v, "text")?.to_string();
            let at = s.sel.focus.clone();
            if let Some((a, b, _)) = issue_at(s, &at) {
                s.sel = Selection { anchor: a, focus: b };
            }
            super::type_text(s, &text)?;
            sel_result(s)
        })
        .params(r#"{"text": string}"#),
        CommandSpec::new("review.proofing", "Check Spelling as You Type", "File › Options › Proofing", |s, v| {
            s.view.proofing = p::bool(v, "value").unwrap_or(!s.view.proofing);
            s.prefs.check_spelling = s.view.proofing;
            Ok(json!({"value": s.view.proofing}))
        })
        .pure(),
        CommandSpec::new("review.thesaurus", "Thesaurus", "Review › Proofing", thesaurus).key("Shift+F7").pure(),
    ]
}

/// Review › Track Changes › Lock Tracking: turns Track Changes on and enforces `trackedChanges`
/// protection under `password` (which may be empty); `{"unlock": true}` stops it, with the
/// password when one was set. Restrict Editing's own code paths do the work.
fn lock_tracking(s: &mut Session, v: &Value) -> CmdResult {
    let password = p::str(v, "password").unwrap_or("");
    if p::bool(v, "unlock") == Some(true) {
        if s.doc.settings.protection.as_deref() != Some("trackedChanges") {
            return Ok(json!({"locked": false}));
        }
        super::protect::stop_protection(s, password)?;
        return Ok(json!({"locked": false}));
    }
    if s.doc.settings.protection.is_some() {
        return Err(CmdError::Disabled("the document is protected: stop protection first".into()));
    }
    super::protect::start(s, "trackedChanges", false, password)?;
    Ok(json!({"locked": true}))
}

#[cfg(test)]
<<<<<<< ours
mod tests;
=======
mod tests {
    use serde_json::json;
    use wordcraft_doc::Document;
    use wordcraft_layout::display::{DisplayOptions, Draw, page_display};

    use crate::Session;

    /// What the first page draws with the session's Track Changes Options.
    fn draws(s: &mut Session) -> (Vec<Draw>, f32) {
        let l = s.layout();
        let page = &l.pages[0];
        let opts = DisplayOptions { revisions: s.prefs.markup.clone(), ..Default::default() };
        (page_display(&s.doc, page, &opts), page.body.x)
    }

    fn glyph_colors(d: &[Draw]) -> Vec<(wordcraft_doc::Rgb, bool)> {
        d.iter().filter_map(|x| if let Draw::Glyphs { color, synth_bold, .. } = x { Some((*color, *synth_bold)) } else { None }).collect()
    }

    fn lines(d: &[Draw]) -> Vec<(f32, f32, f32, f32)> {
        d.iter().filter_map(|x| if let Draw::Line { x0, y0, x1, y1, .. } = x { Some((*x0, *y0, *x1, *y1)) } else { None }).collect()
    }

    /// #328: Track Changes Options change how an insertion and a deletion are drawn, the bar
    /// beside changed lines, and whether deletions take room.
    #[test]
    fn tracking_options_change_how_revisions_are_drawn() {
        let mut s = Session::new(Document::new());
        // No proofing squiggles among the lines.
        s.view.proofing = false;
        s.run("document.setText", &json!({"text": "keep gone"})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("caret.docStart", &json!({})).unwrap();
        s.run("text.insert", &json!({"text": "new "})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 9}, "focus": {"block": 0, "off": 13}})).unwrap();
        s.run("text.delete", &json!({})).unwrap();

        // Defaults: underlined insertion and struck deletion in the author's colour, a bar left of
        // the text.
        let (d, body_x) = draws(&mut s);
        let bars: Vec<_> = lines(&d).into_iter().filter(|(x0, _, x1, _)| x0 == x1 && *x0 < body_x).collect();
        assert_eq!(bars.len(), 1, "one changed line, one bar in the left margin");
        let horizontal = lines(&d).into_iter().filter(|(_, y0, _, y1)| y0 == y1).count();
        assert_eq!(horizontal, 2, "an underline and a strikethrough: {:?}", lines(&d));
        let author = glyph_colors(&d).iter().filter(|(c, _)| *c != wordcraft_doc::Rgb::BLACK).count();
        assert!(author >= 2, "insertion and deletion in the author's colour");

        // Bold, fixed-colour insertions; hidden deletions; no bars.
        let r = s
            .run(
                "review.trackingOptions",
                &json!({"insertMark": "bold", "insertColor": "00AA00", "deleteMark": "hidden", "changedLines": "none", "balloons": "inline"}),
            )
            .unwrap();
        assert_eq!((r["insertMark"].as_str(), r["deleteColor"].as_str(), r["balloons"].as_str()), (Some("bold"), Some("byAuthor"), Some("inline")));
        let (d, _) = draws(&mut s);
        assert!(lines(&d).is_empty(), "no underline, no strikethrough, no bar: {:?}", lines(&d));
        assert!(glyph_colors(&d).contains(&(wordcraft_doc::Rgb(0, 0xAA, 0), true)), "a bold green insertion");
        let text: String = d.iter().filter_map(|x| if let Draw::Glyphs { text, .. } = x { Some(text.as_str()) } else { None }).collect();
        assert!(!text.contains("gone"), "the deletion takes no room: {text:?}");

        // Unknown choices are refused; reading changes nothing.
        assert!(s.run("review.trackingOptions", &json!({"deleteMark": "sparkles"})).is_err());
        assert_eq!(s.run("review.trackingOptions", &json!({})).unwrap()["insertColor"], "00AA00");
    }

    /// #1055: comments show in the margin as in Word unless the option says otherwise.
    #[test]
    fn comment_display_defaults_to_margin_and_is_validated() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        assert_eq!(s.run("review.trackingOptions", &json!({})).unwrap()["commentDisplay"], "margin");
        assert_eq!(s.run("review.trackingOptions", &json!({"commentDisplay": "selected"})).unwrap()["commentDisplay"], "selected");
        assert_eq!(s.run("review.trackingOptions", &json!({})).unwrap()["commentDisplay"], "selected");
        assert!(s.run("review.trackingOptions", &json!({"commentDisplay": "never"})).is_err());
        assert_eq!(s.run("review.trackingOptions", &json!({"commentDisplay": "margin"})).unwrap()["commentDisplay"], "margin");
    }

    /// Gap #5 (Track Changes Options › Moves): moved text is drawn with the Moved from / Moved
    /// to marks and colours, by default green with a double strikethrough where it was and a
    /// double underline where it went.
    #[test]
    fn move_marks_and_colours_change_how_moved_text_is_drawn() {
        use wordcraft_doc::Rgb;
        use wordcraft_layout::display::{MOVE_COLOR, Stroke};
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.run("document.setText", &json!({"text": "First one.\nSecond one.\nThird one."})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 1, "off": 0}, "focus": {"block": 2, "off": 0}})).unwrap();
        s.run("edit.cut", &json!({})).unwrap();
        s.run("caret.set", &json!({"pos": {"block": 0, "off": 0}})).unwrap();
        s.run("edit.paste", &json!({})).unwrap();
        // Horizontal lines (underlines, strikethroughs) with their colour and stroke.
        let strokes = |d: &[Draw]| -> Vec<(Rgb, Stroke)> {
            d.iter()
                .filter_map(|x| if let Draw::Line { y0, y1, color, stroke, .. } = x { (y0 == y1).then_some((*color, *stroke)) } else { None })
                .collect()
        };

        let r = s.run("review.trackingOptions", &json!({})).unwrap();
        assert_eq!(
            (r["moveFromMark"].as_str(), r["moveFromColor"].as_str(), r["moveToMark"].as_str(), r["moveToColor"].as_str()),
            (Some("doubleStrikethrough"), Some(MOVE_COLOR.hex().as_str()), Some("doubleUnderline"), Some(MOVE_COLOR.hex().as_str())),
        );
        let (d, _) = draws(&mut s);
        let st = strokes(&d);
        assert_eq!(
            st.iter().filter(|(c, k)| *c == MOVE_COLOR && *k == Stroke::Double).count(),
            2,
            "green double underline and strikethrough: {st:?}"
        );
        assert!(glyph_colors(&d).contains(&(MOVE_COLOR, false)));

        // Red single strikethrough where it was; bold blue where it went.
        let r = s
            .run(
                "review.trackingOptions",
                &json!({"moveFromMark": "strikethrough", "moveFromColor": "FF0000", "moveToMark": "bold", "moveToColor": "0000FF"}),
            )
            .unwrap();
        assert_eq!((r["moveFromMark"].as_str(), r["moveToColor"].as_str()), (Some("strikethrough"), Some("0000FF")));
        let (d, _) = draws(&mut s);
        let st = strokes(&d);
        assert_eq!(st, vec![(Rgb(0xFF, 0, 0), Stroke::Solid)], "only a red strikethrough is left");
        let g = glyph_colors(&d);
        assert!(g.contains(&(Rgb(0, 0, 0xFF), true)) && g.contains(&(Rgb(0xFF, 0, 0), false)), "{g:?}");
        assert!(!g.iter().any(|(c, _)| *c == MOVE_COLOR), "{g:?}");

        // By author: the insertion and deletion colour of the author.
        s.run("review.trackingOptions", &json!({"moveToColor": "byAuthor"})).unwrap();
        let (d, _) = draws(&mut s);
        let author = wordcraft_layout::display::revision_color(0);
        assert!(glyph_colors(&d).contains(&(author, true)), "{:?}", glyph_colors(&d));

        // Unknown choices are refused.
        assert!(s.run("review.trackingOptions", &json!({"moveToMark": "sparkles"})).is_err());
        assert!(s.run("review.trackingOptions", &json!({"moveFromColor": "green"})).is_err());
    }

    /// Three paragraphs; with Track Changes on, the second cut and pasted before the first, then
    /// the Track Changes Options `opts` applied.
    fn moved_with(opts: serde_json::Value) -> Session {
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.run("document.setText", &json!({"text": "First one.\nSecond one.\nThird one."})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 1, "off": 0}, "focus": {"block": 2, "off": 0}})).unwrap();
        s.run("edit.cut", &json!({})).unwrap();
        s.run("caret.set", &json!({"pos": {"block": 0, "off": 0}})).unwrap();
        s.run("edit.paste", &json!({})).unwrap();
        s.run("review.trackingOptions", &opts).unwrap();
        s
    }

    /// The caret at body paragraph `block`, offset `off`: (x, top).
    fn caret_at(s: &mut Session, block: usize, off: usize) -> (f32, f32) {
        let c = s.layout().caret(&wordcraft_doc::Pos::body(block, off)).unwrap();
        (c.x, c.top)
    }

    /// Review of gap #5: Moved from = Hidden takes the moved-away paragraph out of the layout,
    /// as Hidden does for deletions: the text below closes up as if the move were accepted, the
    /// caret can't land inside it, and nothing of it is drawn, not even its ¶.
    #[test]
    fn hidden_moved_from_text_takes_no_room() {
        let mut accepted = moved_with(json!({}));
        accepted.run("review.acceptAll", &json!({})).unwrap();
        let third_accepted = caret_at(&mut accepted, 2, 0).1;

        let mut s = moved_with(json!({"moveFromMark": "hidden"}));
        assert_eq!(s.doc.body.len(), 4, "the moved-away paragraph is still in the document");
        assert!((caret_at(&mut s, 3, 0).1 - third_accepted).abs() < 0.01, "no blank line where it was");
        // Inside it is the same place as its start and as the paragraph after it.
        assert_eq!(caret_at(&mut s, 2, 5), caret_at(&mut s, 2, 0));
        assert_eq!(caret_at(&mut s, 2, 0), caret_at(&mut s, 3, 0));
        let (d, _) = draws(&mut s);
        assert_eq!(glyph_text(&d).matches("Second").count(), 1, "{:?}", glyph_text(&d));
        // Formatting marks shown: one ¶ per visible paragraph.
        let l = s.layout();
        let opts = DisplayOptions { marks: true, revisions: s.prefs.markup.clone(), ..Default::default() };
        let d = page_display(&s.doc, &l.pages[0], &opts);
        assert_eq!(d.iter().filter(|x| matches!(x, Draw::Mark { ch: '¶', .. })).count(), 3);
    }

    /// Each "Second" run drawn, in page order (the moved-to paragraph first, then the moved-from
    /// one): (colour, bold, italic).
    fn seconds(d: &[Draw]) -> Vec<(wordcraft_doc::Rgb, bool, bool)> {
        d.iter()
            .filter_map(|x| match x {
                Draw::Glyphs { text, color, synth_bold, synth_italic, .. } if text.starts_with("Second") => {
                    Some((*color, *synth_bold, *synth_italic))
                }
                _ => None,
            })
            .collect()
    }

    /// Horizontal lines (underlines and strikethroughs): their strokes.
    fn h_strokes(d: &[Draw]) -> Vec<wordcraft_layout::display::Stroke> {
        d.iter().filter_map(|x| if let Draw::Line { y0, y1, stroke, .. } = x { (y0 == y1).then_some(*stroke) } else { None }).collect()
    }

    /// Change bars: vertical lines left of the body.
    fn bars(d: &[Draw], body_x: f32) -> usize {
        lines(d).into_iter().filter(|(x0, _, x1, _)| x0 == x1 && *x0 < body_x).count()
    }

    /// Gap #5, Word for Mac 16.113.4 (2026-10-15): Moved to = (none) draws the moved text as
    /// plain text, no mark and no colour, although the colour stays set; the change bar stays.
    #[test]
    fn moved_to_none_is_plain_text_with_its_change_bar() {
        use wordcraft_layout::display::{MOVE_COLOR, Stroke};
        let mut s = moved_with(json!({}));
        let (d, body_x) = draws(&mut s);
        let default_bars = bars(&d, body_x);
        assert!(default_bars > 0);
        let mut s = moved_with(json!({"moveToMark": "none"}));
        assert_eq!(s.run("review.trackingOptions", &json!({})).unwrap()["moveToColor"], MOVE_COLOR.hex());
        let (d, body_x) = draws(&mut s);
        let sec = seconds(&d);
        assert_eq!(sec.first().map(|c| c.0), Some(wordcraft_doc::Rgb::BLACK), "{sec:?}");
        assert_eq!(sec.get(1).map(|c| c.0), Some(MOVE_COLOR), "the moved-from end keeps its colour");
        assert_eq!(h_strokes(&d), vec![Stroke::Double], "only the moved-from strikethrough");
        assert_eq!(bars(&d, body_x), default_bars, "the change bars stay");
    }

    /// Gap #5, Word for Mac 16.113.4: Deletions and Moved from offer (none), Bold, Italic and
    /// Double underline too. Moved from (none) is plain text, as Moved to (none); an ordinary
    /// deletion marked (none) keeps its colour.
    #[test]
    fn deletion_marks_none_bold_italic_and_double_underline() {
        use wordcraft_layout::display::{MOVE_COLOR, Stroke};
        let plain = json!({"moveToMark": "none", "moveToColor": "byAuthor"});
        let with = |extra: serde_json::Value| {
            let mut o = plain.clone();
            o.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            moved_with(o)
        };
        let mut s = with(json!({"moveFromMark": "none"}));
        let (d, _) = draws(&mut s);
        assert_eq!(seconds(&d).get(1).map(|c| c.0), Some(wordcraft_doc::Rgb::BLACK), "{:?}", seconds(&d));
        assert!(h_strokes(&d).is_empty(), "{:?}", h_strokes(&d));
        let mut s = with(json!({"moveFromMark": "bold"}));
        let (d, _) = draws(&mut s);
        assert_eq!(seconds(&d).get(1), Some(&(MOVE_COLOR, true, false)));
        assert!(h_strokes(&d).is_empty());
        let mut s = with(json!({"moveFromMark": "italic"}));
        let (d, _) = draws(&mut s);
        assert_eq!(seconds(&d).get(1), Some(&(MOVE_COLOR, false, true)));
        let mut s = with(json!({"moveFromMark": "doubleUnderline"}));
        let (d, _) = draws(&mut s);
        assert_eq!(h_strokes(&d), vec![Stroke::Double]);
        let r = s.run("review.trackingOptions", &json!({"deleteMark": "none"})).unwrap();
        assert_eq!((r["deleteMark"].as_str(), r["moveFromMark"].as_str()), (Some("none"), Some("doubleUnderline")));

        // An ordinary deletion marked (none): no line, the author's colour.
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.run("document.setText", &json!({"text": "keep gone"})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 9}})).unwrap();
        s.run("text.delete", &json!({})).unwrap();
        s.run("review.trackingOptions", &json!({"deleteMark": "none"})).unwrap();
        let (d, _) = draws(&mut s);
        assert!(h_strokes(&d).is_empty());
        let gone = d.iter().find_map(|x| if let Draw::Glyphs { text, color, .. } = x { text.contains("gone").then_some(*color) } else { None });
        assert_eq!(gone, Some(wordcraft_layout::display::revision_color(0)));
    }

    /// Review of gap #5: Deletions = Hidden hides deletions, not moved-away text, which follows
    /// Moved from (left at its default: shown, green, double strikethrough) and keeps its room,
    /// as in Word for Mac 16.113.4 (user-checked 2026-10-15).
    #[test]
    fn hidden_deletions_leave_moved_from_text_shown() {
        use wordcraft_layout::display::{MOVE_COLOR, Stroke};
        let mut accepted = moved_with(json!({}));
        accepted.run("review.acceptAll", &json!({})).unwrap();
        let third_accepted = caret_at(&mut accepted, 2, 0).1;
        let mut s = moved_with(json!({"deleteMark": "hidden"}));
        assert!(caret_at(&mut s, 3, 0).1 > third_accepted + 1.0, "the moved-away paragraph keeps its line");
        let (d, _) = draws(&mut s);
        assert_eq!(glyph_text(&d).matches("Second").count(), 2, "{:?}", glyph_text(&d));
        let struck = d.iter().any(|x| matches!(x, Draw::Line { color, stroke: Stroke::Double, y0, y1, .. } if *color == MOVE_COLOR && y0 == y1));
        assert!(struck, "green double lines");
    }

    /// Gap #5: Track moves is a document setting (`w:doNotTrackMoves`): turning it off is one
    /// undo step, and setting it to what it is adds none.
    #[test]
    fn track_moves_is_a_document_setting_with_one_undo_step() {
        let mut s = Session::new(Document::new());
        assert_eq!(s.run("review.trackingOptions", &json!({})).unwrap()["trackMoves"], true);
        assert!(s.doc.settings.track_moves);
        assert!(!s.can_undo());
        assert_eq!(s.run("review.trackingOptions", &json!({"trackMoves": true})).unwrap()["trackMoves"], true);
        assert!(!s.can_undo(), "no change, no undo step");
        assert_eq!(s.run("review.trackingOptions", &json!({"trackMoves": false})).unwrap()["trackMoves"], false);
        assert!(!s.doc.settings.track_moves && s.dirty);
        s.run("edit.undo", &json!({})).unwrap();
        assert!(s.doc.settings.track_moves);
        assert!(!s.can_undo());
        // A refused parameter changes nothing.
        assert!(s.run("review.trackingOptions", &json!({"trackMoves": false, "moveToMark": "sparkles"})).is_err());
        assert!(s.doc.settings.track_moves);
        // Documents saved before the setting existed keep tracking moves.
        let old: wordcraft_doc::Settings = serde_json::from_value(json!({"trackChanges": true})).unwrap();
        assert!(old.track_moves);
    }

    /// #1055: the caret's own comment is the one whose range holds it, not any in its paragraph.
    #[test]
    fn comment_range_at_caret_needs_the_caret_inside_the_range() {
        let mut s = Session::new(wordcraft_doc::Document::from_text("one two three"));
        s.run("select.text", &json!({"text": "two"})).unwrap();
        let id = s.run("review.newComment", &json!({"text": "note"})).unwrap()["id"].as_u64().unwrap() as u32;
        s.run("select.text", &json!({"text": "two"})).unwrap();
        s.run("caret.left", &json!({})).unwrap();
        assert_eq!(super::comment_range_at_caret(&s), Some(id), "inside the commented text");
        s.run("select.text", &json!({"text": "three"})).unwrap();
        assert_eq!(super::comment_range_at_caret(&s), None, "elsewhere in the paragraph");
        assert_eq!(super::comment_at_caret(&s), Some(id), "the older lookup still falls back to the paragraph's comment");
    }

    fn glyph_text(d: &[Draw]) -> String {
        d.iter().filter_map(|x| if let Draw::Glyphs { text, .. } = x { Some(text.as_str()) } else { None }).collect()
    }

    /// Show revisions in balloons: a tracked deletion leaves the text for a balloon at its place
    /// and keeps its change bar; it comes back inline in the other modes and wherever no balloons
    /// are shown (here the Comments pane, which changes the view without a relayout call).
    #[test]
    fn revisions_in_balloons_take_deletions_out_of_the_text() {
        use super::{DeletionBalloon, deletion_balloons};
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.author = "Ana".into();
        s.run("document.setText", &json!({"text": "keep gone stay"})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 10}})).unwrap();
        s.run("text.delete", &json!({})).unwrap();

        // The default (only comments and formatting in balloons): struck through inline.
        assert!(!s.revisions_in_balloons());
        let (d, _) = draws(&mut s);
        assert!(glyph_text(&d).contains("gone"), "{:?}", glyph_text(&d));

        s.run("review.trackingOptions", &json!({"balloons": "revisions"})).unwrap();
        assert!(s.revisions_in_balloons());
        let (d, body_x) = draws(&mut s);
        assert!(!glyph_text(&d).contains("gone"), "the deletion left the text: {:?}", glyph_text(&d));
        let horizontal = lines(&d).into_iter().filter(|(_, y0, _, y1)| y0 == y1).count();
        assert_eq!(horizontal, 0, "no strikethrough left behind: {:?}", lines(&d));
        assert_eq!(lines(&d).into_iter().filter(|(x0, _, x1, _)| x0 == x1 && *x0 < body_x).count(), 1, "the changed line keeps its bar");
        let at = wordcraft_doc::Pos::body(0, 5);
        assert_eq!(deletion_balloons(&s), vec![DeletionBalloon { at: at.clone(), author: "Ana".into(), text: "gone ".into() }]);
        // The balloon's anchor is where the deletion was: between "keep " and "stay".
        let l = s.layout();
        let (anchor, stay) = (l.caret(&at).unwrap().x, l.caret(&wordcraft_doc::Pos::body(0, 10)).unwrap().x);
        assert!((anchor - stay).abs() < 0.01, "the deletion takes no room: {anchor} vs {stay}");

        // No balloons beside the page while the Comments pane lists comments: inline again.
        s.run("view.commentsPane", &json!({"value": true})).unwrap();
        assert!(!s.revisions_in_balloons());
        assert!(glyph_text(&draws(&mut s).0).contains("gone"));
        s.run("view.commentsPane", &json!({"value": false})).unwrap();
        assert!(!glyph_text(&draws(&mut s).0).contains("gone"));
        s.run("review.trackingOptions", &json!({"balloons": "inline"})).unwrap();
        assert!(!s.revisions_in_balloons());
        assert!(glyph_text(&draws(&mut s).0).contains("gone"));
    }

    /// Deleted text running on across runs, separate deletions and a paragraph mark is one balloon
    /// per author; a long deletion shows its start.
    #[test]
    fn deletion_balloons_join_runs_and_paragraph_marks_and_stay_short() {
        use super::{DELETION_TEXT_CHARS, deletion_balloons};
        let mut s = Session::new(Document::new());
        s.author = "Ana".into();
        s.run("document.setText", &json!({"text": "one two\nthree four"})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        // "two", then the paragraph mark and "three" in a second deletion: one balloon.
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 4}, "focus": {"block": 0, "off": 7}})).unwrap();
        s.run("text.delete", &json!({})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 7}, "focus": {"block": 1, "off": 5}})).unwrap();
        s.run("text.delete", &json!({})).unwrap();
        // Bo's deletion right after Ana's is a balloon of its own.
        s.author = "Bo".into();
        s.run("select.range", &json!({"anchor": {"block": 1, "off": 5}, "focus": {"block": 1, "off": 10}})).unwrap();
        s.run("text.delete", &json!({})).unwrap();
        let b = deletion_balloons(&s);
        let got: Vec<(&str, &str)> = b.iter().map(|d| (d.author.as_str(), d.text.as_str())).collect();
        assert_eq!(got, vec![("Ana", "two¶three"), ("Bo", " four")]);
        assert_eq!(b[0].at, wordcraft_doc::Pos::body(0, 4));

        // A deletion far longer than a balloon shows: its first characters and an ellipsis.
        let mut s = Session::new(Document::new());
        let long = "word ".repeat(400);
        s.run("document.setText", &json!({"text": long})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("select.all", &json!({})).unwrap();
        s.run("text.delete", &json!({})).unwrap();
        let b = deletion_balloons(&s);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].text.chars().count(), DELETION_TEXT_CHARS + 1);
        assert!(b[0].text.starts_with("word word") && b[0].text.ends_with('…'));
    }

    /// #404: the source of a move is a deletion revision with a move name. With revisions in
    /// balloons it leaves the text like a deletion but has only its "Moved from" balloon, not a
    /// "Deleted: …" one as well; a plain deletion right after it is a balloon of its own.
    #[test]
    fn a_moves_source_gets_no_deletion_balloon() {
        use super::{DeletionBalloon, deletion_balloons, has_deletions, move_changes};
        use wordcraft_doc::Pos;
        let mut s = Session::new(Document::new());
        s.run("document.setText", &json!({"text": "First one.\nSecond one.\nThird one."})).unwrap();
        s.run("file.setAuthor", &json!({"name": "Ana"})).unwrap();
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        // The second paragraph, with its mark, cut and pasted before the first: a move.
        s.run("select.range", &json!({"anchor": {"block": 1, "off": 0}, "focus": {"block": 2, "off": 0}})).unwrap();
        s.run("edit.cut", &json!({})).unwrap();
        s.run("caret.set", &json!({"pos": {"block": 0, "off": 0}})).unwrap();
        s.run("edit.paste", &json!({})).unwrap();
        s.run("review.trackingOptions", &json!({"balloons": "revisions"})).unwrap();
        assert!(s.revisions_in_balloons());

        let ends: Vec<(Pos, bool)> = move_changes(&s).into_iter().map(|(at, _, from)| (at, from)).collect();
        assert_eq!(ends, vec![(Pos::body(0, 0), false), (Pos::body(2, 0), true)]);
        assert!(deletion_balloons(&s).is_empty(), "the move's source has its \"Moved from\" balloon only: {:?}", deletion_balloons(&s));
        assert!(!has_deletions(&s.doc), "a move alone needs no deletion balloons");
        assert_eq!(glyph_text(&draws(&mut s).0), "Second one.First one.Third one.", "the moved-away text left the text");

        // "Third " deleted right where the moved-away paragraph ends: not joined to it.
        s.run("select.range", &json!({"anchor": {"block": 3, "off": 0}, "focus": {"block": 3, "off": 6}})).unwrap();
        s.run("text.delete", &json!({})).unwrap();
        assert!(has_deletions(&s.doc));
        assert_eq!(deletion_balloons(&s), vec![DeletionBalloon { at: Pos::body(3, 0), author: "Ana".into(), text: "Third ".into() }]);
        assert_eq!(move_changes(&s).len(), 2, "the move keeps both its balloons");
    }

    /// Revisions in balloons take deletions out of the body only, where their balloons are:
    /// headers, footers, footnotes, endnotes and text boxes get no balloons, so their deletions
    /// stay in the text, struck through, as in the other modes.
    #[test]
    fn deletions_outside_the_body_stay_inline_when_revisions_go_in_balloons() {
        use super::{DeletionBalloon, deletion_balloons};
        use wordcraft_doc::{Path, Pos, StoryRef};
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.author = "Ana".into();
        s.run("document.setText", &json!({"text": "Body zeta keep"})).unwrap();
        let part = |v: serde_json::Value, key: &str| StoryRef::Part(v[key].as_u64().unwrap() as u32);
        let header = part(s.run("insert.header", &json!({"text": "Head alpha"})).unwrap(), "story");
        s.run("insert.closeHeader", &json!({})).unwrap();
        let footer = part(s.run("insert.footer", &json!({"text": "Foot beta"})).unwrap(), "story");
        s.run("insert.closeHeader", &json!({})).unwrap();
        let in_body = json!({"pos": {"block": 0, "off": 4}});
        s.run("caret.set", &in_body).unwrap();
        let footnote = part(s.run("references.footnote", &json!({"text": "Note gamma"})).unwrap(), "id");
        s.run("caret.set", &in_body).unwrap();
        let endnote = part(s.run("references.endnote", &json!({"text": "End delta"})).unwrap(), "id");
        s.run("caret.set", &in_body).unwrap();
        let text_box = part(s.run("insert.textBox", &json!({"text": "Box epsilon"})).unwrap(), "story");

        // With Track Changes on, a word deleted in each story.
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        let words = [(StoryRef::Body, "zeta"), (header, "alpha"), (footer, "beta"), (footnote, "gamma"), (endnote, "delta"), (text_box, "epsilon")];
        for (story, word) in words {
            let at = s.doc.para(story, &Path::top(0)).and_then(|p| p.text.find(word)).unwrap();
            let pos = |off: usize| json!({"story": story, "path": [0], "off": off});
            s.run("select.range", &json!({"anchor": pos(at), "focus": pos(at + word.len())})).unwrap();
            s.run("text.delete", &json!({})).unwrap();
            let p = s.doc.para(story, &Path::top(0)).unwrap();
            assert!(p.run_ranges().any(|(r, c)| c.del.is_some() && p.text.get(r) == Some(word)), "{word} is a tracked deletion");
        }
        let struck = |d: &[Draw]| lines(d).into_iter().filter(|(_, y0, _, y1)| y0 == y1).count();

        // Comments and formatting in balloons: every deletion struck through where it was.
        let (d, _) = draws(&mut s);
        let text = glyph_text(&d);
        for (_, word) in words {
            assert!(text.contains(word), "{word} in {text:?}");
        }
        let all_struck = struck(&d);

        // Revisions in balloons: only the body's deletion leaves the text, for its balloon.
        s.run("review.trackingOptions", &json!({"balloons": "revisions"})).unwrap();
        assert!(s.revisions_in_balloons());
        let (d, _) = draws(&mut s);
        let text = glyph_text(&d);
        assert!(!text.contains("zeta"), "the body's deletion left the text: {text:?}");
        for (_, word) in &words[1..] {
            assert!(text.contains(word), "{word} stays inline: {text:?}");
        }
        assert_eq!(struck(&d), all_struck - 1, "the other deletions stay struck through");
        // Its balloon is the only one: the notes' and text box's objects sit before "zeta".
        let at = s.doc.para(StoryRef::Body, &Path::top(0)).and_then(|p| p.text.find("zeta")).unwrap();
        assert_eq!(deletion_balloons(&s), vec![DeletionBalloon { at: Pos::body(0, at), author: "Ana".into(), text: "zeta".into() }]);
    }

    fn body_para(s: &Session) -> &wordcraft_doc::Paragraph {
        s.doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap()
    }

    /// A comment inside a tracked insertion splits it into several runs; Accept and Reject at the
    /// caret resolve the whole insertion, not just the run around the caret.
    #[test]
    fn accept_and_reject_cover_a_change_split_by_a_comment() {
        for accept in [true, false] {
            let mut s = Session::new(Document::new());
            s.view.proofing = false;
            s.author = "Ana".into();
            s.run("review.trackChanges", &json!({"value": true})).unwrap();
            s.run("text.insert", &json!({"text": "hello world"})).unwrap();
            s.run("select.range", &json!({"anchor": {"block": 0, "off": 3}, "focus": {"block": 0, "off": 8}})).unwrap();
            s.run("review.newComment", &json!({"text": "note"})).unwrap();
            assert!(body_para(&s).runs.len() > 3, "the comment anchors split the insertion");
            s.run("select.range", &json!({"anchor": {"block": 0, "off": 1}, "focus": {"block": 0, "off": 1}})).unwrap();
            s.run(if accept { "review.accept" } else { "review.reject" }, &json!({})).unwrap();
            let p = body_para(&s);
            assert!(p.runs.iter().all(|r| r.props.ins.is_none()), "no tracked insertion is left");
            // The comment's anchors are objects in the text; read past them.
            let shown: String = p.text.chars().filter(|c| *c != wordcraft_doc::para::OBJ).collect();
            assert_eq!(shown.contains("hello"), accept, "{:?}", p.text);
        }
    }

    /// "plain words here" with "words" made bold, then 14 pt, and the paragraph centred, under
    /// Track Changes by Ana.
    fn formatted_while_tracking() -> Session {
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.author = "Ana".into();
        s.run("document.setText", &json!({"text": "plain words here"})).unwrap();
        // Untracked formatting is no revision.
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 12}, "focus": {"block": 0, "off": 16}})).unwrap();
        s.run("format.italic", &json!({})).unwrap();
        assert!(body_para(&s).runs.iter().all(|r| r.props.fmt_change.is_none()));
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 6}, "focus": {"block": 0, "off": 11}})).unwrap();
        s.run("format.bold", &json!({})).unwrap();
        s.run("format.size", &json!({"size": 14})).unwrap();
        s.run("para.alignCenter", &json!({})).unwrap();
        s
    }

    /// #41: formatting with Track Changes on records the formatting before the author's first
    /// change; it's listed in the Reviewing Pane and marked by a bar beside the line.
    #[test]
    fn formatting_is_tracked_while_tracking_changes() {
        let mut s = formatted_while_tracking();
        let p = body_para(&s);
        let ch = p.props_of_char(6).fmt_change.as_deref().expect("a formatting change on \"words\"");
        assert_eq!((ch.old.bold, ch.old.size), (None, None), "the formatting before the first change is kept");
        let rev = &s.doc.revisions[ch.rev as usize];
        assert_eq!((rev.kind, rev.author.as_str()), (wordcraft_doc::RevisionKind::Format, "Ana"));
        assert!(p.props_of_char(0).fmt_change.is_none() && p.props_of_char(13).fmt_change.is_none());
        assert_eq!(p.props.fmt_change.as_deref().map(|c| c.old.align), Some(None));

        let list = s.run("review.changes", &json!({})).unwrap();
        let desc: Vec<&str> = list.as_array().unwrap().iter().filter(|c| c["kind"] == "format").filter_map(|c| c["description"].as_str()).collect();
        assert_eq!(desc, ["Formatted: Align: center", "Formatted: Bold, Bold cs, Size: 14, Size cs: 14"], "{list:#}");

        let (d, body_x) = draws(&mut s);
        let bars = lines(&d).into_iter().filter(|(x0, _, x1, _)| x0 == x1 && *x0 < body_x).count();
        assert_eq!(bars, 1, "one changed line, one bar");

        // Formatting changed back is no change any more.
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 6}, "focus": {"block": 0, "off": 11}})).unwrap();
        s.run("format.set", &json!({"props": {"bold": false}})).unwrap();
        s.run("format.size", &json!({"size": 11})).unwrap();
        assert!(body_para(&s).props_of_char(6).fmt_change.is_some(), "explicit Not Bold and 11 pt differ from inherited");
    }

    /// #41: rejecting restores the formatting before the change; accepting keeps the new
    /// formatting and drops the record. Both find formatting changes at the caret too.
    #[test]
    fn formatting_changes_are_accepted_and_rejected() {
        let mut s = formatted_while_tracking();
        s.run("review.rejectAll", &json!({})).unwrap();
        let p = body_para(&s);
        let c = p.props_of_char(6);
        assert_eq!((c.bold, c.size, c.fmt_change.is_none()), (None, None, true));
        assert_eq!((p.props.align, p.props.fmt_change.is_none()), (None, true));
        assert_eq!(p.props_of_char(13).italic, Some(true), "untracked formatting stays");

        s.run("edit.undo", &json!({})).unwrap();
        // Accept at the caret: just the run's change.
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 8}, "focus": {"block": 0, "off": 8}})).unwrap();
        s.run("review.accept", &json!({})).unwrap();
        let p = body_para(&s);
        assert_eq!((p.props_of_char(6).bold, p.props_of_char(6).fmt_change.is_none()), (Some(true), true));
        assert!(p.props.fmt_change.is_some(), "the paragraph's change is still there");
        s.run("review.acceptAll", &json!({})).unwrap();
        let p = body_para(&s);
        assert_eq!((p.props.align, p.props.fmt_change.is_none()), (Some(wordcraft_doc::props::Align::Center), true));
        assert!(s.run("review.changes", &json!({})).unwrap().as_array().unwrap().is_empty());
    }

    /// Comment anchors left in any story (the body, headers, footers, notes and text boxes), with
    /// the story each sits in.
    fn anchors(s: &Session) -> Vec<(wordcraft_doc::StoryRef, u32)> {
        use wordcraft_doc::StoryRef;
        use wordcraft_doc::para::InlineObject;
        let stories = std::iter::once(StoryRef::Body).chain(s.doc.parts.keys().map(|k| StoryRef::Part(*k)));
        let mut ids = Vec::new();
        for story in stories {
            for path in s.doc.para_paths(story) {
                let p = s.doc.para(story, &path).unwrap();
                for o in p.object_offsets() {
                    if let Some(InlineObject::CommentStart { id } | InlineObject::CommentEnd { id }) = p.object_at(o) {
                        ids.push((story, *id));
                    }
                }
            }
        }
        ids
    }

    /// #1345: deleting a comment anchored in a header removes its anchors there, not just in the
    /// body; Undo brings the comment and its anchors back.
    #[test]
    fn deleting_a_header_comment_removes_its_anchors() {
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.run("document.setText", &json!({"text": "Body text"})).unwrap();
        let hdr = s.run("insert.header", &json!({"text": "Header text"})).unwrap()["story"].as_u64().unwrap() as u32;
        s.run("select.all", &json!({})).unwrap();
        let id = s.run("review.newComment", &json!({"text": "in the header"})).unwrap()["id"].as_u64().unwrap() as u32;
        let in_header = vec![(wordcraft_doc::StoryRef::Part(hdr), id); 2];
        assert_eq!(anchors(&s), in_header, "both anchors sit in the header");
        s.run("review.deleteComment", &json!({"id": id})).unwrap();
        assert!(anchors(&s).is_empty(), "no anchor points at the deleted comment");
        assert!(s.doc.comments.is_empty());
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(anchors(&s), in_header);
        assert!(s.doc.comments.contains_key(&id));
    }

    /// #1345: deleting a comment deletes the whole thread below it, replies to replies included,
    /// with their text parts; Undo restores all of them.
    #[test]
    fn deleting_a_comment_deletes_replies_to_replies() {
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.run("document.setText", &json!({"text": "hello world"})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 5}})).unwrap();
        let root = s.run("review.newComment", &json!({"text": "root"})).unwrap()["id"].as_u64().unwrap();
        let reply = s.run("review.reply", &json!({"id": root, "text": "reply"})).unwrap()["id"].as_u64().unwrap();
        let nested = s.run("review.reply", &json!({"id": reply, "text": "reply to reply"})).unwrap()["id"].as_u64().unwrap();
        let parts = |s: &Session| s.doc.comments.values().map(|c| c.part).collect::<Vec<_>>();
        let before = parts(&s);
        let deleted = s.run("review.deleteComment", &json!({"id": root})).unwrap();
        assert_eq!(deleted["deleted"], json!([root, reply, nested]));
        assert!(s.doc.comments.is_empty(), "no reply is left without its parent: {:?}", s.doc.comments);
        assert!(before.iter().all(|p| !s.doc.parts.contains_key(p)), "the comments' text parts are gone");
        assert!(anchors(&s).is_empty());
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc.comments.keys().map(|k| u64::from(*k)).collect::<Vec<_>>(), vec![root, reply, nested]);
        assert_eq!(parts(&s), before);
        assert_eq!(anchors(&s).len(), 2);
    }

    /// A parent cycle (possible in a hostile file) doesn't hang Delete; both comments go.
    #[test]
    fn deleting_a_comment_in_a_parent_cycle_ends() {
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.run("document.setText", &json!({"text": "hello"})).unwrap();
        s.run("select.all", &json!({})).unwrap();
        let a = s.run("review.newComment", &json!({"text": "a"})).unwrap()["id"].as_u64().unwrap() as u32;
        let b = s.run("review.reply", &json!({"id": a, "text": "b"})).unwrap()["id"].as_u64().unwrap() as u32;
        s.doc.comments.get_mut(&a).unwrap().parent = Some(b);
        s.run("review.deleteComment", &json!({"id": a})).unwrap();
        assert!(s.doc.comments.is_empty());
    }

    /// A very long reply chain (as a hostile file could hold) is deleted in one pass over the
    /// comments, not one pass per reply: 50,000 replies would otherwise freeze the app.
    #[test]
    fn deleting_a_long_reply_chain_stays_fast() {
        let mut s = Session::new(Document::new());
        s.view.proofing = false;
        s.run("document.setText", &json!({"text": "hello"})).unwrap();
        s.run("select.all", &json!({})).unwrap();
        let root = s.run("review.newComment", &json!({"text": "root"})).unwrap()["id"].as_u64().unwrap() as u32;
        let template = s.doc.comments.get(&root).unwrap().clone();
        for k in 1..=50_000u32 {
            s.doc.comments.insert(root + k, wordcraft_doc::Comment { parent: Some(root + k - 1), ..template.clone() });
        }
        let started = std::time::Instant::now();
        s.run("review.deleteComment", &json!({"id": root})).unwrap();
        assert!(s.doc.comments.is_empty());
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "took {:?}", started.elapsed());
    }

    #[test]
    fn rtf_tracked_changes_accept_and_reject_after_opening_and_round_trip() {
        // Gap 19: an RTF file's tracked insertions and deletions open as tracked changes, also
        // after a WordCraft → RTF → WordCraft round trip.
        let rtf: &[u8] = br"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}{\*\revtbl {Unknown;}{Alice;}{Bob;}}
\pard Keep {\revised\revauth1\revdttm-1480361314 added }text{\deleted\revauthdel2\revdttmdel-2016341499  gone} end{\revised\revauth1\revdttm-1480361314\deleted\revauthdel2\revdttmdel-2016341499  both}.\par}";
        let opened = wordcraft_formats::rtf::import(rtf).unwrap();
        let again = wordcraft_formats::rtf::import(wordcraft_formats::rtf::export(&opened).as_bytes()).unwrap();
        for doc in [opened, again] {
            for (cmd, want) in [("review.acceptAll", "Keep added text end."), ("review.rejectAll", "Keep text gone end.")] {
                let mut s = Session::new(doc.clone());
                assert!(!s.run("review.changes", &json!({})).unwrap().as_array().unwrap().is_empty(), "{cmd}");
                s.run(cmd, &json!({})).unwrap();
                assert_eq!(s.doc.plain_text(wordcraft_doc::StoryRef::Body).trim_end(), want, "{cmd}");
                assert!(s.run("review.changes", &json!({})).unwrap().as_array().unwrap().is_empty(), "{cmd}");
            }
        }
    }

    #[test]
    fn deleting_first_line_of_commented_paragraph_keeps_comment_on_remainder() {
        // #3504: Deleting the first line of a commented paragraph should keep the comment on the remaining text.
        let mut s = Session::new(Document::new());
        s.run("document.setText", &json!({"text": "First line of text. Second line of text."})).unwrap();
        s.run("select.all", &json!({})).unwrap();
        let id = s.run("review.newComment", &json!({"text": "A comment on paragraph"})).unwrap()["id"].as_u64().unwrap() as u32;

        // Select the first sentence/line (which covers CommentStart) and delete it.
        s.run("select.text", &json!({"text": "First line of text. "})).unwrap();
        s.run("text.delete", &json!({})).unwrap();

        // The comment is not orphaned or deleted; it remains anchored on the remaining text.
        assert_eq!(s.doc.comments.len(), 1);
        let list = super::comment_list(&s);
        assert_eq!(list.len(), 1);
        assert!(list[0].1.is_some(), "comment is still anchored to the remaining text");
        assert_eq!(list[0].1.as_ref().unwrap().off, 0);
        let in_body = anchors(&s);
        assert_eq!(in_body, vec![(wordcraft_doc::StoryRef::Body, id), (wordcraft_doc::StoryRef::Body, id)]);
    }
}
>>>>>>> theirs
