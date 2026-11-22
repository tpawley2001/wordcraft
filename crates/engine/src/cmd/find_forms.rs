//! Find and Replace's English-only options: Sounds like (a Soundex code per word) and Find all
//! word forms (a word's inflections, and Replace in the matched word's form).

/// The American Soundex code of `word`'s ASCII letters, or `None` when it has none.
// TODO(P0971): implement (see the task spec); remove this allow once search_full uses it.
#[allow(dead_code)]
pub(crate) fn soundex(word: &str) -> Option<[u8; 4]> {
    let _ = word;
    None
}
