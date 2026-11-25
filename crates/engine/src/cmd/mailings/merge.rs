use super::super::references::FieldCode;
use super::{
    Block, Blocks, CmdError, CmdResult, Document, InlineObject, Paragraph, Part, PartKind, SectionProps, SectionStart, Session, StoryRef, Value,
    field_words, json, p, para_block,
};

pub(super) fn step(s: &mut Session, d: i64) -> CmdResult {
    go_to(s, (s.merge.record as i64).saturating_add(d))
}

/// Preview record `idx` (0-based), clamped to the list.
pub(super) fn go_to(s: &mut Session, idx: i64) -> CmdResult {
    let n = s.merge.rows.len().max(1) as i64;
    s.merge.record = idx.clamp(0, n - 1) as usize;
    s.merge.preview = true;
    refresh(s);
    Ok(json!({"record": s.merge.record + 1, "of": n}))
}

/// Field names used by MERGEFIELD fields in the document (body, headers and footers).
pub(super) fn merge_fields(doc: &Document) -> Vec<String> {
    let mut v = Vec::new();
    for (story, path) in merge_stories(doc).into_iter().flat_map(|st| doc.para_paths(st).into_iter().map(move |p| (st, p))) {
        if let Some(p) = doc.para(story, &path) {
            for o in &p.objects {
                if let InlineObject::Field { instr, .. } = o
                    && let Some(name) = mergefield_name(instr)
                    && !v.contains(&name)
                {
                    v.push(name);
                }
            }
        }
    }
    v
}

pub(super) fn mergefield_name(instr: &str) -> Option<String> {
    // The field type ignores case and ends at a space or a quote, so `MERGEFIELDX` is another field.
    let t = instr.trim();
    let (kind, rest) = t.split_at_checked(t.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(t.len()))?;
    if !kind.eq_ignore_ascii_case("MERGEFIELD") {
        return None;
    }
    Some(field_words(rest).into_iter().next().map(|(name, _)| name).unwrap_or_default())
}

/// Which columns hold address parts.
pub(super) fn address_map(headers: &[String]) -> Value {
    let find = |names: &[&str]| headers.iter().find(|h| names.iter().any(|n| h.replace([' ', '_'], "").eq_ignore_ascii_case(n))).cloned();
    json!({
        "firstName": find(&["FirstName", "First", "GivenName"]),
        "lastName": find(&["LastName", "Last", "Surname", "FamilyName"]),
        "company": find(&["Company", "Organization", "CompanyName"]),
        "address": find(&["Address", "AddressLine1", "Address1", "Street"]),
        "city": find(&["City", "Town"]),
        "state": find(&["State", "Province", "Region"]),
        "postal": find(&["PostalCode", "ZIP", "ZipCode", "Postcode"]),
        "country": find(&["Country", "CountryorRegion"]),
        "address2": find(&["Address2", "AddressLine2", "Street2"]),
        "nickname": find(&["Nickname"]),
        "middleName": find(&["MiddleName"]),
        "suffix": find(&["Suffix"]),
        "spouseTitle": find(&["Spouse/PartnerCourtesyTitle"]),
        "spouseFirst": find(&["Spouse/PartnerFirstName"]),
        "spouseMiddle": find(&["Spouse/PartnerMiddleName"]),
        "spouseLast": find(&["Spouse/PartnerLastName"]),
        "spouseNickname": find(&["Spouse/PartnerNickname"]),
        "title": find(&["Title", "CourtesyTitle"]),
    })
}

fn value(s: &Session, row: usize, field: &str) -> String {
    let Some(i) = s.merge.headers.iter().position(|h| h.eq_ignore_ascii_case(field)) else { return String::new() };
    s.merge.rows.get(row).and_then(|r| r.get(i)).cloned().unwrap_or_default()
}

pub(super) fn address_block(s: &Session, row: usize) -> String {
    let m = address_map(&s.merge.headers);
    let g = |k: &str| m.get(k).and_then(Value::as_str).map(|f| value(s, row, f)).unwrap_or_default();
    let name = [g("title"), g("firstName"), g("lastName")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    let city_line = [g("city"), [g("state"), g("postal")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    [name, g("company"), g("address"), city_line, g("country")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n")
}

// Long and short field-format tokens share the address-column mapping. Word maps
// the partner suffix to the partner nickname, and has no partner nickname token.
const FORMAT_TOKENS: &[(&str, &str, &str)] = &[
    ("_TITLE0_", "/t0", "title"),
    ("_NICK0_", "/n0", "nickname"),
    ("_FIRST0_", "/f0", "firstName"),
    ("_MIDDLE0_", "/m0", "middleName"),
    ("_LAST0_", "/l0", "lastName"),
    ("_SUFFIX0_", "/s0", "suffix"),
    ("_TITLE1_", "/t1", "spouseTitle"),
    ("_NICK1_", "/n1", ""),
    ("_FIRST1_", "/f1", "spouseFirst"),
    ("_MIDDLE1_", "/m1", "spouseMiddle"),
    ("_LAST1_", "/l1", "spouseLast"),
    ("_SUFFIX1_", "/s1", "spouseNickname"),
    ("_COMPANY_", "/c", "company"),
    ("_STREET1_", "/r", "address"),
    ("_STREET2_", "/e", "address2"),
    ("_CITY_", "/i", "city"),
    ("_STATE_", "/a", "state"),
    ("_POSTAL_", "/z", "postal"),
    ("_COUNTRY_", "/d", "country"),
    ("_BEFORE_", "/g", "before"),
    ("_AFTER_", "/x", "after"),
];

struct FormatPart<'a> {
    before: &'a str,
    key: Option<&'static str>,
    after: &'a str,
}

/// Scan only complete groups; malformed trailing text remains literal. Offsets
/// come from string searches so even hostile Unicode formats stay on boundaries.
fn format_parts(mut text: &str) -> Vec<FormatPart<'_>> {
    let mut parts = Vec::new();
    while let Some((literal, rest)) = text.split_once("<<") {
        let Some((group, tail)) = rest.split_once(">>") else { break };
        parts.push(FormatPart { before: literal, key: None, after: "" });
        let token = group.char_indices().find_map(|(i, _)| {
            let suffix = group.get(i..)?;
            FORMAT_TOKENS.iter().find_map(|(long, short, key)| {
                let matched = if suffix.starts_with(long) {
                    *long
                } else if suffix.starts_with(short) {
                    *short
                } else {
                    return None;
                };
                Some((i, matched.len(), *key))
            })
        });
        if let Some((start, len, key)) = token {
            let before = group.get(..start).unwrap_or_default();
            let after = group.get(start.saturating_add(len)..).unwrap_or_default();
            let after = if matches!(key, "before" | "after") { after.strip_prefix(' ').unwrap_or(after) } else { after };
            parts.push(FormatPart { before, key: Some(key), after });
        }
        text = tail;
    }
    parts.push(FormatPart { before: text, key: None, after: "" });
    parts
}

fn render_format(parts: &[FormatPart<'_>], get: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    for part in parts {
        match part.key {
            None | Some("before" | "after") => {
                out.push_str(part.before);
                out.push_str(part.after);
            }
            Some(key) => {
                let value = get(key);
                if !value.is_empty() {
                    out.push_str(part.before);
                    out.push_str(&value);
                    out.push_str(part.after);
                }
            }
        }
    }
    out.replace("\r\n", "\n").replace(['\r', '\u{b}'], "\n")
}

pub(super) fn formatted_address(s: &Session, row: usize, code: &FieldCode) -> String {
    let Some(format) = code.arg('f') else { return address_block(s, row) };
    let map = address_map(&s.merge.headers);
    let exclude = code.switches.iter().rev().find(|(c, _)| *c == 'e').and_then(|(_, v)| v.as_deref());
    render_format(&format_parts(format), |key| {
        let v = map.get(key).and_then(Value::as_str).map(|f| value(s, row, f)).unwrap_or_default();
        if key == "country" && code.arg('c') == Some("2") && exclude.is_some_and(|e| e.trim().to_lowercase() == v.trim().to_lowercase()) {
            String::new()
        } else {
            v
        }
    })
}

pub(super) fn greeting(s: &Session, row: usize, code: &FieldCode) -> String {
    let Some(format) = code.arg('f') else { return String::new() };
    let alt = code.arg('e').unwrap_or_default();
    let parts = format_parts(format);
    let keys: Vec<&str> = parts.iter().filter_map(|p| p.key).filter(|k| !matches!(*k, "before" | "after")).collect();
    // Reject unsupported name orders before inspecting the record, as Word does.
    if !matches!(
        keys.as_slice(),
        ["title", "lastName"]
            | ["title", "spouseTitle", "lastName"]
            | ["title", "firstName", "lastName", "suffix"]
            | ["title", "nickname", "lastName", "suffix"]
            | ["firstName", "lastName", "suffix"]
            | ["nickname", "lastName", "suffix"]
            | ["firstName", "spouseFirst", "lastName"]
            | ["nickname", "spouseFirst", "lastName"]
            | ["firstName"]
            | ["nickname"]
            | ["firstName", "spouseFirst"]
            | ["nickname", "spouseFirst"]
            | ["lastName"]
    ) {
        return alt.to_string();
    }
    let map = address_map(&s.merge.headers);
    let get = |key: &str| map.get(key).and_then(Value::as_str).map(|f| value(s, row, f)).unwrap_or_default();
    if keys.first() == Some(&"title") && get("title").is_empty() {
        let name = [get("firstName"), get("lastName")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return alt.to_string();
        }
        // Replace the entire name, including its group punctuation, at the first
        // name token. Prefix/suffix groups and text outside groups remain intact.
        let mut used = false;
        let fallback: Vec<_> = parts
            .iter()
            .map(|p| {
                if p.key.is_some_and(|k| !matches!(k, "before" | "after")) {
                    let before = if used { "" } else { name.as_str() };
                    used = true;
                    FormatPart { before, key: None, after: "" }
                } else {
                    FormatPart { before: p.before, key: p.key, after: p.after }
                }
            })
            .collect();
        return render_format(&fallback, |_| String::new());
    }
    if keys.iter().all(|k| get(k).is_empty()) {
        return alt.to_string();
    }
    render_format(&parts, get)
}

/// The text an ADDRESSBLOCK or GREETINGLINE field `code` shows for recipient `record` (1 = the
/// first; `None`: the previewed one), as a merge evaluates it. Without a recipient list it is
/// empty; any other field is refused.
pub(super) fn preview_field(s: &Session, code: &str, record: Option<u64>) -> Result<String, CmdError> {
    let t = code.trim();
    let kind = keyword(t);
    if !matches!(kind.as_str(), "ADDRESSBLOCK" | "GREETINGLINE") {
        return Err(CmdError::Params("`code` must be an ADDRESSBLOCK or GREETINGLINE field".into()));
    }
    if s.merge.rows.is_empty() {
        return Ok(String::new());
    }
    let row = match record {
        Some(n) => usize::try_from(n.saturating_sub(1)).unwrap_or(usize::MAX),
        None => s.merge.record,
    };
    if row >= s.merge.rows.len() {
        return Err(CmdError::Params(format!("no record {} in the merge", row.saturating_add(1))));
    }
    let code = FieldCode::parse(t);
    Ok(if kind == "ADDRESSBLOCK" { formatted_address(s, row, &code) } else { greeting(s, row, &code) })
}

/// What a merge-related field does for the current record.
enum Act {
    /// Show this text.
    Text(String),
    /// NEXT / a true NEXTIF: later fields in this merged document use the next record.
    Next,
    /// A true SKIPIF: drop this merged document and go on with the next record.
    Skip,
    /// MERGEBARCODE: the field becomes this DISPLAYBARCODE field, with the record's data.
    Barcode(String),
}

/// The DISPLAYBARCODE field a `MERGEBARCODE FieldName TYPE switches` field becomes for `row`:
/// the field's value, quoted, in place of its name.
fn merge_barcode(s: &Session, t: &str, row: usize) -> Option<String> {
    let rest = t.get(keyword(t).len()..)?;
    let words = super::super::references::spanned_words(rest);
    let (name, _, span) = words.first()?;
    let data = value(s, row, name).replace('\\', "\\\\").replace('"', "\\\"");
    Some(format!("DISPLAYBARCODE \"{data}\"{}", rest.get(span.end..).unwrap_or("")))
}

/// The merge field a rule tests: the name in its first nested field, if that is a MERGEFIELD.
fn rule_field(t: &str) -> Option<String> {
    mergefield_name(t.split_once('{').and_then(|(_, r)| r.split('}').next())?)
}

/// Comparison of a rule condition `{ MERGEFIELD X } op "value" …` (IF, SKIPIF, NEXTIF) for
/// `row`: whether it holds, and the quoted texts after the value (IF's true / false text).
fn condition(s: &Session, t: &str, row: usize) -> (bool, Vec<String>) {
    let field = rule_field(t).unwrap_or_default();
    let rest = t.split_once('}').map(|(_, r)| r).unwrap_or("");
    let op: String = rest.trim_start().chars().take_while(|c| matches!(c, '<'..='>')).collect();
    let mut texts = field_words(rest).into_iter().filter(|(_, q)| *q).map(|(w, _)| w);
    let cmp = texts.next().unwrap_or_default();
    let tested = t.split_once('{').and_then(|(_, r)| r.split('}').next()).unwrap_or("");
    let v = field_value(s, tested, row, &field);
    // Numbers compare as numbers (Word: "7" = "7.0"), everything else as text.
    let ord = match (v.trim().parse::<f64>(), cmp.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) => a.partial_cmp(&b),
        _ => Some(v.as_str().cmp(cmp.as_str())),
    };
    use std::cmp::Ordering::{Equal, Greater, Less};
    let holds = match op.as_str() {
        "<>" => ord != Some(Equal),
        "<" => ord == Some(Less),
        ">" => ord == Some(Greater),
        "<=" => matches!(ord, Some(Less | Equal)),
        ">=" => matches!(ord, Some(Greater | Equal)),
        _ => ord == Some(Equal),
    };
    (holds, texts.collect())
}

/// What MERGEFIELD `instr` shows for field `name` of `row`: the record's value under the field's
/// `\@` date picture (when the value reads as a date) or `\#` numeric picture (when it reads as a
/// number), then its `\*` capitalization switches. A value that doesn't read stays as it is
/// (unverified, most likely Word's behaviour: a picture can't apply to text).
fn field_value(s: &Session, instr: &str, row: usize, name: &str) -> String {
    let mut v = value(s, row, name);
    let lang = super::super::default_lang(s);
    if let Some(pic) = super::super::references::date_picture(instr)
        && let Some((y, m, d, hms)) = date_text(&v)
    {
        let days = super::super::controls::days_from_civil(y, m, d);
        v = super::super::insert::format_date_parts_in(&pic, lang.as_deref(), y, m as usize, d, hms, days);
    } else if let Some(pic) = super::super::table_formula::picture_of(instr)
        && let Some(x) = super::super::table_formula::parse_number(&v, lang.as_deref())
    {
        v = super::super::table_formula::format_picture(x, &pic);
    }
    wordcraft_layout::fields::apply_case_switch_in(instr, v, lang.as_deref())
}

/// A record value as a merge field's date picture reads it: ISO `YYYY-MM-DD`, optionally followed
/// by a time after a space or `T`, or US `M/D/YYYY` (one- or two-digit month and day), optionally
/// followed by a space and a time. Times are `h:mm[:ss]` with an optional ` AM` / ` PM`.
/// Impossible dates and anything else are not dates.
fn date_text(t: &str) -> Option<(i64, u32, u32, (u32, u32, u32))> {
    let t = t.trim();
    if t.get(4..5) == Some("-") {
        let (y, m, d) = super::super::controls::parse_date(t.get(..10)?)?;
        let rest = t.get(10..)?;
        let time = match rest.chars().next() {
            None => (0, 0, 0),
            Some(' ' | 'T') => clock_text(rest.get(1..)?)?,
            Some(_) => return None,
        };
        return Some((y, m, d, time));
    }
    let (date, rest) = t.split_once(' ').unwrap_or((t, ""));
    let mut parts = date.split('/');
    let (m, d, y) = (parts.next()?, parts.next()?, parts.next()?);
    let digits = |x: &str, n: std::ops::RangeInclusive<usize>| n.contains(&x.len()) && x.bytes().all(|b| b.is_ascii_digit());
    if parts.next().is_some() || !digits(m, 1..=2) || !digits(d, 1..=2) || !digits(y, 4..=4) {
        return None;
    }
    let (y, m, d) = (y.parse::<i64>().ok()?, m.parse::<u32>().ok()?, d.parse::<u32>().ok()?);
    if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 || d > super::super::controls::days_in_month(y, m) {
        return None;
    }
    let time = if rest.is_empty() { (0, 0, 0) } else { clock_text(rest)? };
    Some((y, m, d, time))
}

/// A time of day `h:mm[:ss]`, optionally followed by ` AM` or ` PM` (any case).
fn clock_text(t: &str) -> Option<(u32, u32, u32)> {
    let (clock, half) = match t.split_once(' ') {
        Some((c, h)) if h.eq_ignore_ascii_case("AM") => (c, Some(0)),
        Some((c, h)) if h.eq_ignore_ascii_case("PM") => (c, Some(12)),
        Some(_) => return None,
        None => (t, None),
    };
    let mut parts = clock.split(':');
    let (h, m, sec) = (parts.next()?, parts.next()?, parts.next().unwrap_or("00"));
    let num = |x: &str, max_len: usize| (1..=max_len).contains(&x.len()) && x.bytes().all(|b| b.is_ascii_digit());
    if parts.next().is_some() || !num(h, 2) || m.len() != 2 || sec.len() != 2 || !num(m, 2) || !num(sec, 2) {
        return None;
    }
    let (h, m, sec) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?, sec.parse::<u32>().ok()?);
    let h = match half {
        Some(add) if (1..=12).contains(&h) => h % 12 + add,
        Some(_) => return None,
        None if h < 24 => h,
        None => return None,
    };
    (m < 60 && sec < 60).then_some((h, m, sec))
}

/// The first word of a field instruction, upper-cased.
fn keyword(instr: &str) -> String {
    instr.split_whitespace().next().unwrap_or("").to_ascii_uppercase()
}

/// Evaluate a merge-related field for a record (None = not a merge field). `seq` is the number
/// MERGESEQ shows: how many records this merge has merged so far, counting this one.
fn act(s: &Session, instr: &str, row: usize, seq: usize) -> Option<Act> {
    let t = instr.trim();
    if let Some(n) = mergefield_name(t) {
        return Some(Act::Text(field_value(s, t, row, &n)));
    }
    Some(match keyword(t).as_str() {
        "ADDRESSBLOCK" => Act::Text(formatted_address(s, row, &FieldCode::parse(t))),
        "GREETINGLINE" => Act::Text(greeting(s, row, &FieldCode::parse(t))),
        "MERGEREC" => Act::Text(row.saturating_add(1).to_string()),
        "MERGESEQ" => Act::Text(seq.to_string()),
        "MERGEBARCODE" => merge_barcode(s, t, row).map_or(Act::Text(String::new()), Act::Barcode),
        "NEXT" => Act::Next,
        "NEXTIF" if condition(s, t, row).0 => Act::Next,
        "SKIPIF" if condition(s, t, row).0 => Act::Skip,
        "NEXTIF" | "SKIPIF" => Act::Text(String::new()),
        // IF { MERGEFIELD X } = "v" "then" "else" (an IF on other fields isn't ours to touch).
        "IF" if rule_field(t).is_some() => {
            let (holds, texts) = condition(s, t, row);
            Act::Text(texts.get(if holds { 0 } else { 1 }).cloned().unwrap_or_default())
        }
        _ => return None,
    })
}

/// What a merge field shows outside Preview Results (None = not a merge field).
pub(super) fn placeholder(instr: &str) -> Option<String> {
    if let Some(n) = mergefield_name(instr) {
        return Some(format!("«{n}»"));
    }
    match keyword(instr).as_str() {
        "ADDRESSBLOCK" => Some("«AddressBlock»".into()),
        "GREETINGLINE" => Some("«GreetingLine»".into()),
        "NEXT" | "NEXTIF" | "SKIPIF" | "MERGEREC" | "MERGESEQ" => Some(String::new()),
        "MERGEBARCODE" => Some(format!(
            "«{}»",
            field_words(instr.trim().get("MERGEBARCODE".len()..).unwrap_or("")).into_iter().next().map(|(n, _)| n).unwrap_or_default()
        )),
        "IF" if rule_field(instr).is_some() => Some(String::new()),
        _ => None,
    }
}

/// The stories a merge resolves: the body, then every header and footer.
fn merge_stories(doc: &Document) -> Vec<StoryRef> {
    std::iter::once(StoryRef::Body).chain(header_footer_ids(doc).into_iter().map(StoryRef::Part)).collect()
}

fn header_footer_ids(doc: &Document) -> Vec<u32> {
    doc.parts.iter().filter(|(_, p)| matches!(p.kind, PartKind::Header | PartKind::Footer)).map(|(id, _)| *id).collect()
}

/// Update merge field results: record values when previewing, «Field» placeholders otherwise.
/// NEXT moves later fields of the previewed document to the next record, as Finish & Merge does.
pub fn refresh(s: &mut Session) {
    let preview = s.merge.preview && !s.merge.rows.is_empty();
    let last = s.merge.rows.len();
    // MERGESEQ as if the previewed record were merged on its own from the first record.
    let seq = s.merge.record.saturating_add(1);
    for story in merge_stories(&s.doc) {
        let mut cur = s.merge.record;
        for path in s.doc.para_paths(story) {
            let updates: Vec<(usize, String)> = match s.doc.para(story, &path) {
                Some(p) => p
                    .objects
                    .iter()
                    .enumerate()
                    .filter_map(|(k, o)| {
                        let InlineObject::Field { instr, .. } = o else { return None };
                        let shown = placeholder(instr)?;
                        if !preview {
                            return Some((k, shown));
                        }
                        Some((
                            k,
                            match act(s, instr, cur, seq) {
                                Some(Act::Text(t)) => t,
                                Some(Act::Next) => {
                                    cur = cur.saturating_add(1).min(last);
                                    String::new()
                                }
                                // Previewed, the symbol isn't drawn: the field shows its data.
                                Some(Act::Barcode(code)) => wordcraft_layout::barcode_draw::displaybarcode_code(&code)
                                    .and_then(|c| super::super::references::field_words(c).into_iter().next())
                                    .map(|(d, _)| d)
                                    .unwrap_or_default(),
                                Some(Act::Skip) | None => String::new(),
                            },
                        ))
                    })
                    .collect(),
                None => continue,
            };
            if updates.is_empty() {
                continue;
            }
            if let Ok(p) = s.doc.para_mut(story, &path) {
                for (k, r) in updates {
                    if let Some(InlineObject::Field { result, .. }) = p.objects.get_mut(k) {
                        *result = r;
                    }
                }
                p.touch();
            }
        }
    }
    s.touch();
}

/// The records Finish & Merge and Print Documents take (0-based, end exclusive): `records`
/// all or current, or `from` and `to` by record number. A range with none is an error.
pub fn merge_range(s: &Session, v: &Value) -> Result<(usize, usize), CmdError> {
    let n = s.merge.rows.len();
    let (from, to) = match p::str(v, "records").map(str::trim) {
        Some("current") => (s.merge.record.min(n.saturating_sub(1)), s.merge.record.saturating_add(1).min(n)),
        None | Some("all") => {
            ((p::u64(v, "from").unwrap_or(1).max(1) as usize).saturating_sub(1), (p::u64(v, "to").unwrap_or(n as u64).min(n as u64)) as usize)
        }
        Some(_) => return Err(CmdError::Params("`records` must be all or current".into())),
    };
    if from >= to {
        return Err(CmdError::Failed(format!("no records from {} to {to} (the list has {n})", from.saturating_add(1))));
    }
    Ok((from, to))
}

/// Most merged documents' worth of body blocks Finish & Merge builds.
const MAX_MERGED_BLOCKS: usize = 200_000;

/// Build one merged copy per record: fields become plain text; records separated by page breaks
/// (letters) or new paragraphs (directory). A true SKIPIF drops the record's copy; NEXT moves the
/// rest of a copy to the next record, and the following copy starts after it. Headers and footers
/// are merged too: with merge fields in them, each letter becomes its own section with its own
/// header/footer copies.
pub(super) fn finish(s: &mut Session, v: &Value) -> CmdResult {
    let (from, to) = merge_range(s, v)?;
    let directory = s.merge.kind == "directory";
    let hf: Vec<u32> =
        header_footer_ids(&s.doc).into_iter().filter(|id| s.doc.story(StoryRef::Part(*id)).is_some_and(|b| has_merge_fields(b, 0))).collect();
    let per_record = !directory && !hf.is_empty();
    let mut out = s.doc.clone();
    out.body.clear();
    let mut next_id = s.doc.parts.keys().next_back().map_or(1, |k| k.saturating_add(1));
    let mut start = from;
    let mut count = 0usize;
    let mut first_record = None;
    // The section that ends the previous letter (per-record sections only).
    let mut prev_section: Option<SectionProps> = None;
    while start < to {
        let mut body = s.doc.body.clone();
        let record = start;
        let mut cur = start;
        // MERGESEQ: the copies kept so far, counting this one (a skipped record doesn't count).
        let seq = count.saturating_add(1);
        let keep = merge_blocks(s, &mut body, &mut cur, to, seq, 0);
        start = cur.saturating_add(1);
        if !keep {
            continue;
        }
        first_record.get_or_insert(record);
        if per_record {
            // This letter's own header/footer copies, merged with its record.
            let mut map = Vec::new();
            for id in &hf {
                let Some(part) = s.doc.parts.get(id) else { continue };
                if next_id == u32::MAX {
                    return Err(CmdError::Failed("too many headers and footers to merge".into()));
                }
                let mut blocks = part.blocks.clone();
                let mut c = record;
                merge_blocks(s, &mut blocks, &mut c, to, seq, 0);
                out.parts.insert(next_id, Part { kind: part.kind, blocks, body: part.body });
                map.push((*id, next_id));
                next_id += 1;
            }
            let mut first = true;
            for b in &mut body {
                if !matches!(&**b, Block::Para(p) if p.section.is_some()) {
                    continue;
                }
                if let Block::Para(p) = std::sync::Arc::make_mut(b)
                    && let Some(sp) = p.section.as_deref_mut()
                {
                    remap_headers(sp, &map, first);
                    first = false;
                }
            }
            let mut last = s.doc.last_section.clone();
            remap_headers(&mut last, &map, first);
            if let Some(prev) = prev_section.replace(last) {
                if !matches!(out.body.last().map(|b| &**b), Some(Block::Para(_))) {
                    out.body.push(para_block(Paragraph::new()));
                }
                if let Some(Block::Para(p)) = out.body.last_mut().map(std::sync::Arc::make_mut) {
                    p.section = Some(Box::new(prev));
                }
            }
        } else if count > 0
            && !directory
            && let Some(Block::Para(p)) = out.body.last_mut().map(std::sync::Arc::make_mut)
        {
            let end = p.len();
            let props = p.props_at(end).clone();
            let _ = p.insert_text(end, "\u{000C}", &props);
        }
        out.body.extend(body);
        count += 1;
        if out.body.len() > MAX_MERGED_BLOCKS {
            break;
        }
    }
    if let Some(last) = prev_section {
        // The template's own header/footer stories are replaced by the letters' copies.
        for id in &hf {
            out.parts.remove(id);
        }
        out.last_section = last;
    } else {
        // One shared header/footer (directory, or no letters): merged with the first record.
        let row = first_record.unwrap_or(from);
        for id in &hf {
            if let Some(part) = out.parts.get_mut(id) {
                let mut c = row;
                merge_blocks(s, &mut part.blocks, &mut c, to, 1, 0);
            }
        }
    }
    out.ensure_nonempty();
    if let Some(path) = p::str(v, "path") {
        crate::io::save_path(std::path::Path::new(path), &out).map_err(CmdError::Failed)?;
        return Ok(json!({"records": count, "path": path}));
    }
    s.add_document(out);
    s.dirty = true;
    Ok(json!({"records": count}))
}

/// Point a letter's section at its own header/footer copies; the letter's first section starts
/// on a new page.
fn remap_headers(sp: &mut SectionProps, map: &[(u32, u32)], first: bool) {
    for slot in
        [&mut sp.headers.default, &mut sp.headers.first, &mut sp.headers.even, &mut sp.footers.default, &mut sp.footers.first, &mut sp.footers.even]
    {
        if let Some(id) = slot
            && let Some((_, new)) = map.iter().find(|(old, _)| old == id)
        {
            *id = *new;
        }
    }
    if first {
        sp.start = SectionStart::NextPage;
    }
}

/// Nesting depth of tables the merge descends into.
const MAX_DEPTH: usize = 32;

fn has_merge_fields(blocks: &[std::sync::Arc<Block>], depth: usize) -> bool {
    depth <= MAX_DEPTH
        && blocks.iter().any(|b| match &**b {
            Block::SubDocument(_) => false,
            Block::Para(p) => p.objects.iter().any(|o| matches!(o, InlineObject::Field { instr, .. } if placeholder(instr).is_some())),
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).any(|c| has_merge_fields(&c.blocks, depth + 1)),
        })
}

/// Replace the merge fields in `blocks` by their text, in document order, starting with record
/// `*cur`. NEXT moves `*cur` on (records from `end` on are blank); MERGESEQ shows `seq` throughout.
/// Returns false when a SKIPIF drops this merged document.
fn merge_blocks(s: &Session, blocks: &mut Blocks, cur: &mut usize, end: usize, seq: usize, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return true;
    }
    for b in blocks.iter_mut() {
        // Keep immutable subtrees shared between recipients and with the template.
        if !has_merge_fields(std::slice::from_ref(b), depth) {
            continue;
        }
        match std::sync::Arc::make_mut(b) {
            Block::SubDocument(_) => {}
            Block::Para(p) => {
                let mut repl = Vec::new();
                let mut barcodes = Vec::new();
                for (k, (off, object)) in p.objects_with_offsets().enumerate() {
                    let InlineObject::Field { instr, .. } = object else { continue };
                    let row = if *cur < end { *cur } else { s.merge.rows.len() };
                    match act(s, instr, row, seq) {
                        Some(Act::Text(t)) => repl.push((off, t)),
                        Some(Act::Barcode(code)) => barcodes.push((k, code)),
                        Some(Act::Next) => {
                            *cur = cur.saturating_add(1).min(end);
                            repl.push((off, String::new()));
                        }
                        Some(Act::Skip) => return false,
                        None => {}
                    }
                }
                // A merged barcode stays a field, now a DISPLAYBARCODE with the record's data.
                for (k, code) in barcodes {
                    if let Some(InlineObject::Field { instr, result, .. }) = p.objects.get_mut(k) {
                        *instr = code;
                        result.clear();
                    }
                }
                for (off, val) in repl.into_iter().rev() {
                    let props = p.props_of_char(off).clone();
                    let _ = p.delete(off, off + wordcraft_doc::para::OBJ.len_utf8());
                    let _ = p.insert_text(off, &val, &props);
                }
            }
            Block::Table(t) => {
                for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    if !merge_blocks(s, &mut c.blocks, cur, end, seq, depth + 1) {
                        return false;
                    }
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod object_walk_tests;

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn address_tokens_long_and_short_include_partner_columns_and_aliases() {
        let mut s = Session::new(Document::new());
        s.merge.headers = [
            "Courtesy Title",
            "Nickname",
            "GivenName",
            "Middle Name",
            "Surname",
            "Suffix",
            "Spouse/Partner Courtesy Title",
            "Spouse/Partner First Name",
            "Spouse/Partner Middle Name",
            "Spouse/Partner Last Name",
            "Spouse/Partner Nickname",
            "Organization",
            "Street",
            "Address 2",
            "Town",
            "Province",
            "ZipCode",
            "Country or Region",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        s.merge.rows = vec![(1..=18).map(|n| n.to_string()).collect()];
        let mut n = 0;
        for (long, short, key) in FORMAT_TOKENS.iter().filter(|(_, _, key)| !matches!(*key, "before" | "after")) {
            let expected = if key.is_empty() {
                String::new()
            } else {
                n += 1;
                format!("[{n}]")
            };
            for token in [long, short] {
                let code = FieldCode::parse(&format!("ADDRESSBLOCK \\f {}", super::super::quoted(&format!("<<[{token}]>>"))));
                assert_eq!(formatted_address(&s, 0, &code), expected, "{token}");
            }
        }
    }

    #[test]
    fn literal_breaks_and_escaped_command_arguments_round_trip() {
        let mut s = Session::new(Document::new());
        s.run("mailings.recipients", &json!({"rows": [{"First Name": "Ada", "Country": " Australia "}]})).unwrap();
        s.run(
            "mailings.addressBlock",
            &json!({
                "format": "α<<_FIRST0_>>\r\nβ\rγ\u{b}δ<< (_COUNTRY_)>>\\\"",
                "country": 2, "exclude": "australia"
            }),
        )
        .unwrap();
        s.run("mailings.preview", &json!({"value": true})).unwrap();
        assert!(s.doc.plain_text(StoryRef::Body).contains("αAda\nβ\nγ\nδ\\\""));
        s.run("mailings.greetingLine", &json!({"format": "<<_FIRST0_>>", "alt": "\\\"friend\\\""})).unwrap();
        s.merge.rows = vec![vec![String::new(), String::new()]];
        refresh(&mut s);
        assert!(s.doc.plain_text(StoryRef::Body).contains("\\\"friend\\\""));
    }

    #[test]
    fn greeting_allowed_name_orders_and_empty_alternate() {
        let mut s = Session::new(Document::new());
        s.merge.headers = ["Title", "First Name", "Last Name", "Nickname", "Suffix", "Spouse/Partner Courtesy Title", "Spouse/Partner First Name"]
            .into_iter()
            .map(str::to_string)
            .collect();
        s.merge.rows = vec![["Dr", "Ada", "Lee", "Al", "Jr", "Mr", "Pat"].into_iter().map(str::to_string).collect()];
        for (tokens, expected) in [
            ("/t0 /l0", "Dr Lee"),
            ("/t0 /t1 /l0", "Dr Mr Lee"),
            ("/t0 /f0 /l0 /s0", "Dr Ada Lee Jr"),
            ("/t0 /n0 /l0 /s0", "Dr Al Lee Jr"),
            ("/f0 /l0 /s0", "Ada Lee Jr"),
            ("/n0 /l0 /s0", "Al Lee Jr"),
            ("/f0 /f1 /l0", "Ada Pat Lee"),
            ("/n0 /f1 /l0", "Al Pat Lee"),
            ("/f0", "Ada"),
            ("/n0", "Al"),
            ("/f0 /f1", "Ada Pat"),
            ("/n0 /f1", "Al Pat"),
            ("/l0", "Lee"),
        ] {
            let format = tokens.split(' ').map(|t| format!("<<{t} >>")).collect::<String>();
            let code = FieldCode::parse(&format!("GREETINGLINE \\f {}", super::super::quoted(&format)));
            assert_eq!(greeting(&s, 0, &code).trim_end(), expected);
            assert_eq!(greeting(&s, 1, &code), "");
        }
    }
}
