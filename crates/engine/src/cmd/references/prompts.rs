//! FILLIN (ECMA-376 Part 1 §17.16.5.20) and ASK (§17.16.5.4) on Update Field: the fields that ask
//! the user for text. `FILLIN ["Prompt"] [\d "Default"] [\o]` shows the answer as its result;
//! `ASK Bookmark "Prompt" [\d "Default"] [\o]` gives the answer to the bookmark name, as SET does,
//! for later REF fields. `\o` (prompt once per mail merge) changes nothing in an update.
//!
//! The answers come with the update, one per prompt in the order the update reaches the fields:
//! a string is the text typed, `null` is Cancel (the field stays as it was), and a missing answer
//! is OK on the prompt as shown, i.e. the `\d` default (empty without one).

use serde_json::{Value, json};

use std::collections::HashMap;

use super::fields::MAX_SET;
use super::properties::text_result;
use super::{CmdError, FieldCode, InlineObject, Pos, Session, field_words};

/// Most prompts one update answers; the fields past it keep their results.
const MAX_PROMPTS: usize = 10_000;
/// Longest answer kept, in characters (as SET's values).
const MAX_ANSWER: usize = MAX_SET;
/// Longest name an ASK gives a value (as SET's).
const MAX_NAME: usize = 40;

/// What one FILLIN or ASK does in this update.
enum Answer {
    /// FILLIN: its new result (before the `\*` switches).
    Fillin(String),
    /// ASK: the (lower-case) name and the value it gets.
    Ask(String, String),
    /// Cancel, no bookmark name, or past the cap: nothing changes.
    Keep,
}

/// The answers given to an update and the prompts it reached.
#[derive(Default)]
pub(super) struct Prompts {
    answers: Vec<Option<String>>,
    shown: Vec<Value>,
}

impl Prompts {
    /// The `answers` parameter: an array of strings (OK) and nulls (Cancel).
    pub(super) fn from_params(v: &Value) -> Result<Prompts, CmdError> {
        let answers = match v.get("answers") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a
                .iter()
                .map(|x| match x {
                    Value::String(t) => Ok(Some(t.chars().take(MAX_ANSWER).collect())),
                    Value::Null => Ok(None),
                    other => Err(CmdError::Params(format!("each of `answers` must be a string or null, not {other}"))),
                })
                .collect::<Result<_, _>>()?,
            Some(other) => return Err(CmdError::Params(format!("`answers` must be an array, not {other}"))),
        };
        Ok(Prompts { answers, shown: Vec::new() })
    }

    /// The prompts reached, in order: `{"field", "prompt", "default", "bookmark"?}`.
    pub(super) fn into_json(self) -> Value {
        Value::Array(self.shown)
    }

    /// Update Field on FILLIN or ASK `instr`: FILLIN's new result (with its `\*` switches), or
    /// none; ASK gives its name the answer in `set` (the names SET and ASK have given values).
    pub(super) fn answer(&mut self, name: &str, instr: &str, set: &mut HashMap<String, String>) -> Option<String> {
        match self.ask(name, instr) {
            Answer::Fillin(text) => Some(text_result(instr, text)),
            Answer::Ask(n, v) => {
                if set.contains_key(&n) || set.len() < MAX_SET {
                    set.insert(n, v);
                }
                None
            }
            Answer::Keep => None,
        }
    }

    /// Prompt for the FILLIN or ASK field `instr` (field name `name`), and take its answer.
    fn ask(&mut self, name: &str, instr: &str) -> Answer {
        if self.shown.len() >= MAX_PROMPTS {
            return Answer::Keep;
        }
        let Some((shown, bookmark, default)) = shown(name, instr) else { return Answer::Keep };
        let k = self.shown.len();
        self.shown.push(shown);
        let answer = match self.answers.get(k) {
            Some(None) => return Answer::Keep,
            Some(Some(a)) => a.clone(),
            None => default.chars().take(MAX_ANSWER).collect(),
        };
        match bookmark {
            Some(b) => Answer::Ask(b.to_lowercase(), answer),
            None => Answer::Fillin(answer),
        }
    }
}

/// What the prompt box of the FILLIN or ASK field `instr` (field name `name`) shows:
/// `{"field", "prompt", "default", "bookmark"?}`, with ASK's bookmark name and the default.
/// `None` for an ASK with no bookmark name: there is nothing to ask for.
fn shown(name: &str, instr: &str) -> Option<(Value, Option<String>, String)> {
    let f = FieldCode::parse(instr);
    let default = f.arg('d').unwrap_or("").to_string();
    let (bookmark, prompt) = if name == "ASK" {
        // The bookmark name is the first plain word after the field name; a quoted first
        // word is the prompt, and with no name there is nothing to ask for.
        let words = field_words(instr);
        let bookmark = words
            .get(1)
            .filter(|(w, quoted)| !quoted && !w.starts_with('\\') && !w.is_empty() && w.chars().count() <= MAX_NAME)
            .map(|(w, _)| w.clone())?;
        (Some(bookmark), f.args.get(1).cloned().unwrap_or_default())
    } else {
        (None, f.args.first().cloned().unwrap_or_default())
    };
    let mut shown = json!({"field": name, "prompt": prompt, "default": default});
    if let (Some(b), Some(o)) = (&bookmark, shown.as_object_mut()) {
        o.insert("bookmark".into(), Value::String(b.clone()));
    }
    Some((shown, bookmark, default))
}

/// The FILLIN and ASK fields an Update Field with the same `all` would prompt for, in the order
/// it reaches them: where each field is and what its prompt box shows (as `prompts` in the
/// update's result). Nothing changes; the UI asks with these before it updates.
pub fn prompt_fields(s: &Session, all: bool) -> Vec<(Pos, Value)> {
    let mut out = Vec::new();
    for story in super::fields::update_stories(s, all) {
        for path in s.doc.para_paths(story) {
            let Some(p) = s.doc.para(story, &path) else { continue };
            for (off, o) in p.objects_with_offsets() {
                let InlineObject::Field { instr, locked: false, .. } = o else { continue };
                if instr.trim_start().starts_with('=') {
                    continue;
                }
                let name = wordcraft_layout::fields::field_name(instr);
                if !matches!(name.as_str(), "FILLIN" | "ASK") {
                    continue;
                }
                if out.len() >= MAX_PROMPTS {
                    return out;
                }
                if let Some((shown, ..)) = shown(&name, instr) {
                    out.push((Pos::new(story, path.clone(), off), shown));
                }
            }
        }
    }
    out
}
