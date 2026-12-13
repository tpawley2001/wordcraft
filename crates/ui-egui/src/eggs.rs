//! Hidden extras for the suite's home port (Jolly Roger Office): John R. Rogers High School, the
//! Rogers Pirates, and the Hillyard neighbourhood of Spokane around it. They only add chrome: the
//! document, commands, shortcuts and file formats are untouched.
//!
//! - With pirate speak on, typing "Go Pirates" or "Hillyard" in a document shows a line in the
//!   status bar. The typed text stays exactly as typed.
//! - Clicking the app's name in Help › About three times opens the Hillyard log.
//!
//! The history was checked against the school's National Register listing, HistoryLink and the
//! Spokesman-Review's "Then and Now" columns (2026-12).

/// A word the status bar answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Egg {
    GoPirates,
    Hillyard,
}

/// Each egg's word, in lower case with no spaces.
const WORDS: [(Egg, &str); 2] = [(Egg::GoPirates, "gopirates"), (Egg::Hillyard, "hillyard")];

/// How many typed letters are remembered: enough for the longest word.
const TYPED_MAX: usize = 16;

impl Egg {
    /// The status bar's line for the egg.
    pub fn message(self) -> &'static str {
        match self {
            Egg::GoPirates => "Purple and gold! Go Pirates! (John R. Rogers High School, Hillyard, since 1932)",
            Egg::Hillyard => "Hillyard: platted in 1892 around Jim Hill's Great Northern rail yards, its own town until Spokane annexed it in 1924.",
        }
    }
}

/// Take in typed `text` with `buf` holding the letters before it; returns the egg whose word it
/// just finished. Letters match without case and spaces are skipped, so "Go Pirates" counts;
/// anything else breaks the word.
pub fn push(buf: &mut String, text: &str) -> Option<Egg> {
    let mut hatched = None;
    for c in text.chars() {
        if c == ' ' {
            continue;
        }
        if !c.is_ascii_alphabetic() {
            buf.clear();
            continue;
        }
        buf.push(c.to_ascii_lowercase());
        if buf.len() > TYPED_MAX {
            let cut = buf.len() - TYPED_MAX;
            buf.drain(..cut);
        }
        if let Some((egg, _)) = WORDS.iter().find(|(_, w)| buf.ends_with(w)) {
            hatched = Some(*egg);
            buf.clear();
        }
    }
    hatched
}

/// Feed text typed into the document; returns the status line to show, if it finished a word.
/// The letters are kept in egui's memory, so no app state changes shape.
pub fn typed(ctx: &egui::Context, text: &str) -> Option<&'static str> {
    let id = egui::Id::unique("jolly-roger.eggs.typed");
    ctx.data_mut(|d| push(d.get_temp_mut_or_default::<String>(id), text)).map(Egg::message)
}

/// How many clicks on the About box's app name open the Hillyard log.
pub const LOG_CLICKS: u32 = 3;
/// The Hillyard log's heading.
pub const LOG_HEADING: &str = "The Hillyard log";
/// The Hillyard log, one entry a line.
pub const LOG: [&str; 5] = [
    "1892: Hillyard is platted beside Jim Hill's Great Northern rail yards, northeast of Spokane.",
    "1924: Hillyard joins Spokane, and its schools join the Spokane district.",
    "1932: John R. Rogers High School opens on Wellesley Avenue. Hillyard High's blue-and-white Panthers become the purple-and-gold Pirates.",
    "2011: Rogers High is listed on the National Register of Historic Places.",
    "Today: this log, kept in Hillyard by Hillyard Tech. Go Pirates!",
];

/// Count a click on the About box's app name; true once the log is open. Kept in egui's memory
/// for the session.
pub fn about_click(ctx: &egui::Context, clicked: bool) -> bool {
    let id = egui::Id::unique("jolly-roger.eggs.about");
    ctx.data_mut(|d| {
        let n = d.get_temp_mut_or_default::<u32>(id);
        if clicked {
            *n = n.saturating_add(1);
        }
        *n >= LOG_CLICKS
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_hatch_with_or_without_spaces_and_case() {
        let mut b = String::new();
        assert_eq!(push(&mut b, "Go Pirates"), Some(Egg::GoPirates));
        assert_eq!(push(&mut b, "gopirates"), Some(Egg::GoPirates));
        assert_eq!(push(&mut b, "HILLYARD"), Some(Egg::Hillyard));
    }

    #[test]
    fn letters_one_at_a_time_hatch_on_the_last() {
        let mut b = String::new();
        let got: Vec<Option<Egg>> = "We love Hillyard".chars().map(|c| push(&mut b, &c.to_string())).collect();
        assert_eq!(got.last(), Some(&Some(Egg::Hillyard)));
        assert_eq!(got.iter().filter(|g| g.is_some()).count(), 1);
    }

    #[test]
    fn punctuation_breaks_a_word_and_memory_stays_small() {
        let mut b = String::new();
        assert_eq!(push(&mut b, "Go-Pirates"), None);
        assert_eq!(push(&mut b, &"x".repeat(5_000)), None);
        assert!(b.len() <= TYPED_MAX);
    }

    #[test]
    fn about_log_opens_on_the_third_click() {
        let ctx = egui::Context::default();
        assert!(!about_click(&ctx, true));
        assert!(!about_click(&ctx, false));
        assert!(!about_click(&ctx, true));
        assert!(about_click(&ctx, true));
        assert!(about_click(&ctx, false), "stays open");
    }
}
