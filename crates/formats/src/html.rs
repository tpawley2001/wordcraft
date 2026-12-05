//! HTML.
//!
//! Import is a tolerant tag-soup reader (no DOM): a tokenizer plus a stack of open elements with
//! HTML's implicit closes for `p`, `li`, `tr`, `td`/`th` and headings. It understands `p`, `div`,
//! `h1`–`h6`, `b`/`strong`, `i`/`em`, `u`, `s`/`strike`/`del`, `sup`/`sub`, `code`/`kbd`, `a`
//! (links and `id`/`name` anchors), `br`, `hr`, `ul`/`ol`/`li` (nested), `table`/`tr`/`td`/`th`
//! (colspan/rowspan), `img` (`data:` URIs, other sources through a caller's [`ImageLoader`]), `blockquote`, `pre`, `font`, `ruby`
//! (`rb`/`rt`/`rp`: furigana and other phonetic guides, #1681), and the CSS
//! properties `color`, `background-color`, `font-weight`, `font-style`, `font-size`,
//! `font-family`, `text-decoration`, `vertical-align`, `text-align`, `white-space` and page
//! breaks, and on paragraphs `margin`, `text-indent` and `line-height`. CSS comes from `style`
//! attributes and from `style` elements' rules with simple selectors (`p`, `.note`, `p.note`),
//! applied in cascade order (specificity, then source order, then the `style` attribute).
//! Scripts are skipped; nesting is capped.
//!
//! Export writes clean semantic HTML with inline CSS, pictures as `data:` URIs and ruby as
//! `<ruby>`.

use std::sync::Arc;

use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::props::VAlign;
use wordcraft_doc::section::NumFormat;
use wordcraft_doc::{Align, Document};

use crate::model::{
    self, Cell, FBlock, FTable, Flow, Fmt, Inline, Kind, ListInfo, Meta, Para, Spacing, base64_encode, data_uri, make_img, mime_of, parse_color,
};

mod builder;
mod css;
mod css_borders;
mod entity;
mod export;
mod fields;
mod import;
mod lexer;
mod math_ruby;

pub use builder::ImageLoader;
pub use css::css_len_pt;
pub use entity::{decode, decode_as, decode_entity, unescape};
pub use export::{esc, export, export_flow, export_fragment, inlines_html};
#[cfg(test)]
use import::parse_in;
#[cfg(test)]
pub(crate) use import::parse_office_math;
pub use import::{PAGE_FONT, import, import_on, import_page, import_with, parse, parse_with};

#[cfg(test)]
use css::css_unescape;
#[cfg(test)]
mod cell_padding_tests;
#[cfg(test)]
mod css_text_borders_tests;
#[cfg(test)]
mod display_none_tests;
#[cfg(test)]
mod run_lang_tests;
#[cfg(test)]
mod table_size_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_mseq_styles;

/// The attributes of the one picture a piece of markup holds, when it holds nothing else: a
/// browser's Copy Image puts such markup beside the picture's pixels.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LoneImage {
    /// `src`, trimmed.
    pub src: String,
    /// `alt`, trimmed.
    pub alt: String,
    /// `title`, trimmed.
    pub title: String,
    /// `srcset`, trimmed.
    pub srcset: String,
}

/// Longest markup [`lone_image`] looks at.
const MAX_LONE_IMAGE_MARKUP: usize = 64 << 10;

/// The `img` that `html` holds alone: around it only white space, comments, attribute-less
/// `html`, `head`, `body`, `div`, `span` and `p` tags and a `meta` naming the character set.
/// `None` for anything else, a second picture included, and for markup longer than 64 KB.
pub fn lone_image(html: &str) -> Option<LoneImage> {
    if html.len() > MAX_LONE_IMAGE_MARKUP {
        return None;
    }
    let wrapper = |name: &str| matches!(name, "html" | "body" | "head" | "div" | "span" | "p");
    let mut image = None;
    let mut lx = lexer::Lexer::new(html);
    while let Some(tok) = lx.next() {
        match tok {
            lexer::Tok::Start { name, attrs, .. } if name == "img" && image.is_none() => {
                let attr = |key: &str| attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
                image = Some(LoneImage { src: attr("src"), alt: attr("alt"), title: attr("title"), srcset: attr("srcset") });
            }
            lexer::Tok::Start { name, attrs, .. } if wrapper(&name) && attrs.is_empty() => {}
            lexer::Tok::Start { name, attrs, .. } if name == "meta" && is_charset_meta(&attrs) => {}
            lexer::Tok::End(name) if wrapper(&name) => {}
            lexer::Tok::Text(t) if t.trim().is_empty() => {}
            _ => return None,
        }
    }
    image
}

/// `<meta charset=…>` or `<meta http-equiv="content-type" content=…>`.
fn is_charset_meta(attrs: &[(String, String)]) -> bool {
    match attrs {
        [(k, _)] => k == "charset",
        [_, _] => {
            let has = |key: &str| attrs.iter().any(|(k, _)| k == key);
            attrs.iter().any(|(k, v)| k == "http-equiv" && v.eq_ignore_ascii_case("content-type")) && has("content")
        }
        _ => false,
    }
}
