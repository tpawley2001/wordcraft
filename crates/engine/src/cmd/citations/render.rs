use super::Source;
use super::styles::{Cite, Name, Names, style};

/// A source's corporate author, when it has one: written as it is in place of the person names
/// (Word's Corporate Author, #4848).
pub(super) fn corporate(src: &Source) -> Option<&str> {
    Some(src.corporate.trim()).filter(|c| !c.is_empty())
}

pub(super) fn authors(a: &str) -> Vec<(String, String)> {
    a.split(';')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(|x| match x.split_once(',') {
            Some((last, first)) => (last.trim().to_string(), first.trim().to_string()),
            None => match x.rsplit_once(' ') {
                Some((first, last)) => (last.trim().to_string(), first.trim().to_string()),
                None => (x.to_string(), String::new()),
            },
        })
        .collect()
}

/// "Alex Mei" → "A. M." (`dots`), or "A M" without them.
fn initials(first: &str, dots: bool) -> String {
    let sep = if dots { ". " } else { " " };
    let mut out = first.split_whitespace().filter_map(|w| w.chars().next()).map(String::from).collect::<Vec<_>>().join(sep);
    if dots && !out.is_empty() {
        out.push('.');
    }
    out
}

fn name(form: Name, last: &str, first: &str) -> String {
    let join = |a: String, sep: &str, b: String| if a.is_empty() || b.is_empty() { format!("{a}{b}") } else { format!("{a}{sep}{b}") };
    match form {
        Name::LastFirst => join(last.to_string(), ", ", first.to_string()),
        Name::FirstLast => join(first.to_string(), " ", last.to_string()),
        Name::LastInitials => join(last.to_string(), ", ", initials(first, true)),
        Name::InitialsLast => join(initials(first, true), " ", last.to_string()),
        Name::LastSpaceInitials => join(last.to_string(), " ", initials(first, true)),
        Name::UpperLastFirst => join(last.to_uppercase(), ", ", first.to_string()),
        Name::UpperLastBareInitials => join(last.to_uppercase(), " ", initials(first, false)),
    }
}

fn name_list(au: &[(String, String)], form: &Names) -> String {
    let shown = if form.max > 0 { au.get(..form.max).unwrap_or(au) } else { au };
    let parts: Vec<String> = shown.iter().enumerate().map(|(i, (l, f))| name(if i == 0 { form.first } else { form.rest }, l, f)).collect();
    let mut out = match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a}{}{b}", form.two),
        [init @ .., z] => format!("{}{}{z}", init.join(form.sep), form.last),
    };
    if shown.len() < au.len() {
        out.push_str(form.et_al);
    }
    out
}

/// Append `s`, dropping its leading full stop when `out` already ends with one ("M." + ". ").
fn push_text(out: &mut String, s: &str) {
    match s.strip_prefix('.') {
        Some(rest) if out.ends_with('.') => out.push_str(rest),
        _ => out.push_str(s),
    }
}

/// Fill one template segment; `None` when `optional` and a field in it is empty.
fn fill_segment(seg: &str, field: &dyn Fn(&str) -> String, optional: bool) -> Option<String> {
    let mut out = String::new();
    let mut rest = seg;
    while let Some((before, after)) = rest.split_once('{') {
        push_text(&mut out, before);
        let Some((key, after)) = after.split_once('}') else {
            push_text(&mut out, after);
            return Some(out);
        };
        let value = field(key);
        if value.is_empty() && optional {
            return None;
        }
        push_text(&mut out, &value);
        rest = after;
    }
    push_text(&mut out, rest);
    Some(out)
}

/// Fill an entry template (see [`CiteStyle`]).
fn render(template: &str, field: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = template;
    while !rest.is_empty() {
        let (seg, optional, after) = match rest.strip_prefix('⟦') {
            Some(group) => match group.split_once('⟧') {
                Some((g, after)) => (g, true, after),
                None => (group, true, ""),
            },
            None => match rest.split_once('⟦') {
                Some((plain, _)) => (plain, false, rest.get(plain.len()..).unwrap_or("")),
                None => (rest, false, ""),
            },
        };
        if let Some(text) = fill_segment(seg, field, optional) {
            push_text(&mut out, &text);
        }
        rest = after;
    }
    out
}

/// The parts of a citation its field leaves out: the CITATION switches `\n` (author), `\y`
/// (year) and `\t` (title), set in Edit Citation's Suppress group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Suppress {
    pub author: bool,
    pub year: bool,
    pub title: bool,
}

/// In-text citation for a style; `n` is the source's number in numbered styles.
pub fn cite(src: &Source, style_name: &str, n: usize, pages: &str) -> String {
    cite_with(src, style_name, n, pages, Suppress::default())
}

/// [`cite`] with parts left out. The name part is the author; with the author suppressed it is
/// the title (as for a source with no author), and with the title suppressed too there is none.
/// A suppressed year drops the year and its separator. Numbered styles ignore `sup`.
pub fn cite_with(src: &Source, style_name: &str, n: usize, pages: &str, sup: Suppress) -> String {
    let st = style(style_name);
    let au = authors(&src.author);
    let lasts: Vec<&str> = au.iter().map(|a| a.0.as_str()).collect();
    let numbered = matches!(st.cite, Cite::Number { .. });
    let who = match (corporate(src), lasts.as_slice()) {
        // A placeholder (only a tag, Add New Placeholder…) shows its tag in the brackets of an
        // author style; a numbered style keeps its number.
        (None, []) if src.title.trim().is_empty() && !src.tag.is_empty() && !numbered => {
            return placeholder(st.cite, &src.tag, pages);
        }
        _ if sup.author && !numbered => {
            if sup.title {
                String::new()
            } else {
                src.title.clone()
            }
        }
        (Some(c), _) => c.to_string(),
        (None, []) if sup.title && !numbered => String::new(),
        (None, []) => src.title.clone(),
        (None, [one]) => one.to_string(),
        (None, [first, ..]) if lasts.len() >= st.et_al_from.max(2) => format!("{first} et al."),
        (None, [a, b]) => format!("{a} {} {b}", st.and),
        (None, [init @ .., z]) => format!("{} {} {z}", init.join(", "), st.and),
    };
    match st.cite {
        Cite::AuthorPage => {
            let parts: Vec<&str> = [who.as_str(), pages].into_iter().filter(|x| !x.is_empty()).collect();
            format!("({})", parts.join(" "))
        }
        Cite::AuthorDate { year_sep, pages_sep } => {
            let mut out = who;
            if !sup.year {
                if !out.is_empty() {
                    out.push_str(year_sep);
                }
                out.push_str(&src.year);
            }
            if !pages.is_empty() {
                // With nothing before them the pages keep their label but not the separator.
                out.push_str(if out.is_empty() { pages_sep.trim_start_matches([',', ' ']) } else { pages_sep });
                out.push_str(pages);
            }
            format!("({out})")
        }
        Cite::Number { open, close, pages_sep: Some(sep) } if !pages.is_empty() => format!("{open}{n}{sep}{pages}{close}"),
        Cite::Number { open, close, .. } => format!("{open}{n}{close}"),
    }
}

/// The citation of a placeholder source in an author style: its tag in the brackets, with the pages.
fn placeholder(c: Cite, tag: &str, pages: &str) -> String {
    let sep = match c {
        Cite::AuthorDate { pages_sep, .. } => pages_sep,
        Cite::AuthorPage | Cite::Number { .. } => " ",
    };
    if pages.is_empty() { format!("({tag})") } else { format!("({tag}{sep}{pages})") }
}

/// GB/T 7714 document type code: M book, J journal article, R report, EB/OL web page, Z other;
/// "/OL" marks a source read online.
fn gb_type(src: &Source) -> String {
    let code = match src.kind.to_ascii_lowercase().as_str() {
        "website" | "web" => return "EB/OL".into(),
        _ if !src.journal.is_empty() => "J",
        "book" | "" => "M",
        "article" => "J",
        "report" => "R",
        _ => "Z",
    };
    if src.url.is_empty() { code.into() } else { format!("{code}/OL") }
}

/// Bibliography entry for a style; `n` is the source's number in numbered styles.
pub fn entry(src: &Source, style_name: &str, n: usize) -> String {
    let st = style(style_name);
    let au = authors(&src.author);
    let field = |key: &str| -> String {
        match key {
            "n" => n.to_string(),
            "names" => corporate(src).map_or_else(|| name_list(&au, &st.names), str::to_string),
            "year" if src.year.is_empty() => "n.d.".into(),
            "year" => src.year.clone(),
            "title" => src.title.clone(),
            "city" => src.city.clone(),
            "publisher" => src.publisher.clone(),
            "pub" => [src.city.as_str(), src.publisher.as_str()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(": "),
            "journal" => src.journal.clone(),
            "volume" => src.volume.clone(),
            "pages" => src.pages.clone(),
            "url" => src.url.clone(),
            "type" => gb_type(src),
            _ => String::new(),
        }
    };
    render(if src.journal.is_empty() { st.book } else { st.article }, &field)
}
