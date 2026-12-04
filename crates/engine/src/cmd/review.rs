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
pub use proofing::thesaurus_word;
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
        CommandSpec::new("review.deleteComment", "Delete", "Review › Comments", delete_comment).params(r#"{"id"?: non-negative 32-bit JSON integer (omit to use the caret), "all"?: bool (every comment), "shown"?: bool (with all: only the comments the view shows; none under No Markup), "resolved"?: bool (every resolved comment, with its replies; wins over all)}"#),
        CommandSpec::new("review.resolveComment", "Resolve", "Review › Comments", |s, v| {
            validate_comment_id(v)?;
            let id = p::u64(v, "id").map(|x| x as u32).or_else(|| comment_at_caret(s)).ok_or_else(|| CmdError::Params("`id` required".into()))?;
            let c = s.doc.comments.get_mut(&id).ok_or_else(|| CmdError::Params("no such comment".into()))?;
            c.resolved = p::toggle(v, c.resolved)?;
            sel_result(s)
        })
        .params(r#"{"id"?: non-negative 32-bit JSON integer (omit to use the caret), "value"?: bool (omit to toggle)}"#),
        CommandSpec::new("review.nextComment", "Next", "Review › Comments", |s, _| nav_comment(s, 1)).pure(),
        CommandSpec::new("review.previousComment", "Previous", "Review › Comments", |s, _| nav_comment(s, -1)).pure(),
        CommandSpec::new("review.comments", "Show Comments", "Review › Comments", list_comments).pure(),
        CommandSpec::new("review.trackChanges", "Track Changes", "Review › Tracking", |s, v| {
            s.doc.settings.track_changes = p::toggle(v, s.doc.settings.track_changes)?;
            Ok(json!({"value": s.doc.settings.track_changes}))
        })
        .params(r#"{"value"?: bool (omit to toggle)}"#)
        .key("Mod+Shift+E"),
        // Review › Track Changes › Lock Tracking: keeps Track Changes on under a password (which
        // may be empty), as Restrict Editing's "Tracked changes" mode does.
        CommandSpec::new("review.lockTracking", "Lock Tracking", "Review › Tracking", lock_tracking)
            .params(r#"{"password"?: string (may be empty), "unlock"?: bool (stop it; the password is required when one was set)} → {"locked": bool}"#),
        CommandSpec::new("review.acceptAll", "Accept All Changes", "Review › Changes", |s, v| resolve_all_then(s, v, true))
            .params(r#"{"shown"?: bool (only the kinds Show Markup shows: Accept/Reject All Changes Shown), "stopTracking"?: bool (also turn Track Changes off)}"#),
        CommandSpec::new("review.rejectAll", "Reject All Changes", "Review › Changes", |s, v| resolve_all_then(s, v, false))
            .params(r#"{"shown"?: bool (only the kinds Show Markup shows: Accept/Reject All Changes Shown), "stopTracking"?: bool (also turn Track Changes off)}"#),
        CommandSpec::new("review.accept", "Accept", "Review › Changes", |s, v| resolve_sel_then(s, v, true))
            .params(r#"{"next"?: bool (then select the next change)}"#),
        CommandSpec::new("review.reject", "Reject", "Review › Changes", |s, v| resolve_sel_then(s, v, false))
            .params(r#"{"next"?: bool (then select the next change)}"#),
        CommandSpec::new("review.acceptAndNext", "Accept and Move to Next", "Review › Changes", |s, _| {
            resolve_sel_then(s, &json!({"next": true}), true)
        }),
        CommandSpec::new("review.rejectAndNext", "Reject and Move to Next", "Review › Changes", |s, _| {
            resolve_sel_then(s, &json!({"next": true}), false)
        }),
        CommandSpec::new("review.nextChange", "Next Change", "Review › Changes", |s, _| nav_change(s, 1)).pure(),
        CommandSpec::new("review.previousChange", "Previous Change", "Review › Changes", |s, _| nav_change(s, -1)).pure(),
        CommandSpec::new("review.markup", "Display for Review", "Review › Tracking", |s, v| {
            use crate::view::Markup;
            let m = match p::str(v, "value") {
                Some(id) => Markup::from_id(id).ok_or_else(|| CmdError::Params(format!("unknown markup {id:?}: simple, all, noMarkup or original")))?,
                // Toggle: any markup shown -> No Markup, else All Markup.
                None if s.view.show_markup => Markup::NoMarkup,
                None => Markup::All,
            };
            s.view.set_markup(m);
            // Simple Markup and No Markup leave deletions out of the layout; Original, insertions.
            s.relayout();
            Ok(json!({"markup": m.id(), "showMarkup": s.view.show_markup}))
        })
        .params(r#"{"value"?: "simple|all|noMarkup|original" (omit to toggle All Markup and No Markup)} → {"markup", "showMarkup": bool (marks drawn: All or Simple Markup)}"#)
        .pure(),
        CommandSpec::new("review.trackingOptions", "Track Changes Options", "Review › Tracking", tracking_options)
            .params(
                r#"{"comments"?: bool, "ink"?: bool, "insertionsDeletions"?: bool, "formatting"?: bool, "balloons"?: "revisions|inline|commentsAndFormatting", "commentDisplay"?: "margin|selected", "insertMark"?: "underline|doubleUnderline|bold|italic|strikethrough|colorOnly|none", "insertColor"?: "byAuthor" | "RRGGBB", "deleteMark"?: "strikethrough|doubleStrikethrough|hidden|caret|hash|underline|doubleUnderline|bold|italic|colorOnly|none", "deleteColor"?: "byAuthor" | "RRGGBB", "changedLines"?: "outside|left|right|none", "changedLinesColor"?: "auto" | "RRGGBB", "trackFormatting"?: bool (the document's setting; off = formatting changes are not tracked), "moveFromMark"?: (as deleteMark; none = plain text, no colour), "moveFromColor"?: "byAuthor" | "RRGGBB", "moveToMark"?: (as insertMark; none = plain text, no colour), "moveToColor"?: "byAuthor" | "RRGGBB", "trackMoves"?: bool (the document's setting; off = a cut and paste is a deletion and an insertion, not a move)} → the options (omit all to read them)"#,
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
            s.prefs.show_readability = p::toggle(v, s.prefs.show_readability)?;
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
            s.view.proofing = p::toggle(v, s.view.proofing)?;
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
mod tests;
#[cfg(test)]
mod tests_comment_ranges;
#[cfg(test)]
mod tests_track_formatting;
