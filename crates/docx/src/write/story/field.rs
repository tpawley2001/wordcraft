use super::toc::{is_toa, is_toc};
use super::{CharProps, W, Writer, rpr};
use std::borrow::Cow;

/// Word refuses to open a `.docx` whose drop-down form field (`w:ddList`, ECMA-376 §17.16.9)
/// lists more than 25 `w:listEntry` children ("Word experienced an error trying to open the
/// file"), although it reads more from RTF and .doc (measured in Microsoft 365 Word, 2026-11-29/30).
const MAX_DROPDOWN_ENTRIES: usize = 25;

/// A legacy form field's `w:ffData` as it is saved: a drop-down with more than
/// [`MAX_DROPDOWN_ENTRIES`] entries keeps the first ones, and the entry it shows (`w:result`)
/// stays the shown one, as the last kept entry. Anything else, or markup not in the expected
/// shape, is returned unchanged.
fn word_ff_data(form: &str) -> Cow<'_, str> {
    trim_dropdown(form).map_or(Cow::Borrowed(form), Cow::Owned)
}

fn trim_dropdown(form: &str) -> Option<String> {
    let open = "<w:ddList>";
    let start = form.find(open)? + open.len();
    let end = start + form.get(start..)?.find("</w:ddList>")?;
    let list = form.get(start..end)?;
    // Byte ranges (inside `list`) of the empty `w:listEntry` elements.
    let mut entries: Vec<(usize, usize)> = Vec::new();
    let tag = "<w:listEntry";
    let mut from = 0;
    while let Some(at) = list.get(from..)?.find(tag) {
        let at = from + at;
        let rest = list.get(at + tag.len()..)?;
        if !rest.starts_with([' ', '/']) {
            return None;
        }
        let close = at + tag.len() + rest.find('>')?;
        if list.get(close.checked_sub(1)?..close)? != "/" {
            return None;
        }
        entries.push((at, close + 1));
        from = close + 1;
    }
    if entries.len() <= MAX_DROPDOWN_ENTRIES {
        return None;
    }
    let last = MAX_DROPDOWN_ENTRIES - 1;
    let result = result_value(list);
    let shown = result.as_ref().and_then(|&(_, r)| (r >= MAX_DROPDOWN_ENTRIES && r < entries.len()).then_some(r));
    let shown_slot = last.to_string();
    // Edits inside `list`: dropped entries vanish and a shown entry past the kept ones gets the
    // last kept slot.
    let mut edits: Vec<(usize, usize, &str)> =
        entries.iter().enumerate().filter(|&(i, _)| i >= last && i != shown.unwrap_or(last)).map(|(_, &(a, b))| (a, b, "")).collect();
    if let (Some(_), Some((val, _))) = (shown, &result) {
        edits.push((val.start, val.end, shown_slot.as_str()));
    }
    edits.sort_unstable_by_key(|e| e.0);
    let mut out = String::with_capacity(form.len());
    out.push_str(form.get(..start)?);
    let mut copied = 0;
    for (a, b, with) in edits {
        out.push_str(list.get(copied..a)?);
        out.push_str(with);
        copied = b;
    }
    out.push_str(list.get(copied..)?);
    out.push_str(form.get(end..)?);
    Some(out)
}

/// The byte range (inside a `w:ddList`'s content) of the `w:result` value and the value.
fn result_value(list: &str) -> Option<(std::ops::Range<usize>, usize)> {
    let at = list.find("<w:result ")?;
    let el = list.get(at..at + list.get(at..)?.find('>')?)?;
    let key = "w:val=\"";
    let v = at + el.find(key)? + key.len();
    let len = list.get(v..)?.find('"')?;
    let n = list.get(v..v + len)?.trim().parse().ok()?;
    Some((v..v + len, n))
}

pub(super) struct FieldData<'a> {
    pub instr: &'a str,
    pub result: &'a str,
    pub locked: bool,
    pub dirty: bool,
    pub form: &'a str,
}

impl Writer<'_> {
    pub(super) fn field(&mut self, w: &mut W, field: FieldData<'_>, props: &CharProps) {
        let FieldData { instr, result, locked, dirty, form } = field;
        if self.toc_hold_end && is_toc(instr) {
            // A TOC heading's field opens in the first entry and closes after the last (see `toc_span`).
            self.toc_hold_end = false;
            self.toc_field = Some((instr.to_string(), locked, dirty, props.clone()));
            return;
        }
        if self.toa_open_here && is_toa(instr) {
            // A table of authorities' field spans its heading's text and its entries, as Word
            // writes it (see `toa_spans`): it ends after the last entry.
            self.toa_open_here = false;
            self.rev_open(w, props);
            self.field_start(w, instr, locked, dirty, form, props);
            self.rev_close(w, props);
            return;
        }
        if let Some(e) = wordcraft_doc::eq::Enclosure::parse(instr) {
            self.rev_open(w, props);
            self.enclosure(w, &e, locked, props);
            self.rev_close(w, props);
            return;
        }
        let del = self.is_del(props);
        let run = |w: &mut W, f: &dyn Fn(&mut W)| {
            w.open("w:r", &[]);
            rpr(w, props);
            f(w);
            w.close("w:r");
        };
        let marks = std::mem::take(&mut self.code_marks);
        self.rev_open(w, props);
        self.field_code(w, instr, (locked, dirty, form), &marks, props);
        if !result.is_empty() {
            run(w, &|w| {
                let mut buf = String::new();
                let flush = |w: &mut W, buf: &mut String| {
                    if !buf.is_empty() {
                        w.leaf(if del { "w:delText" } else { "w:t" }, &[("xml:space", "preserve")], buf);
                        buf.clear();
                    }
                };
                for c in result.chars() {
                    match c {
                        '\t' => {
                            flush(w, &mut buf);
                            w.empty("w:tab", &[]);
                        }
                        '\n' | '\r' => {
                            flush(w, &mut buf);
                            w.empty("w:br", &[]);
                        }
                        c if (c as u32) < 0x20 || c == wordcraft_doc::para::OBJ => {}
                        c => buf.push(c),
                    }
                }
                flush(w, &mut buf);
            });
        }
        run(w, &|w| w.empty("w:fldChar", &[("w:fldCharType", "end")]));
        self.rev_close(w, props);
    }

    /// Enclosed characters as Word stores them: an `eq \o\ac(○,字)` field with no result, whose
    /// code is split so the symbol and the text get their own sizes: "shrink text" makes the text
    /// smaller (raised to sit in the middle), "enlarge symbol" makes the symbol bigger (lowered).
    fn enclosure(&self, w: &mut W, e: &wordcraft_doc::eq::Enclosure, locked: bool, props: &CharProps) {
        use wordcraft_doc::eq::EncloseStyle;
        let del = self.is_del(props);
        let tag = if del { "w:delInstrText" } else { "w:instrText" };
        let base = props.size.unwrap_or_else(|| self.doc.styles.resolve_char(None, props).size).clamp(1.0, 1638.0);
        let half = |pt: f32| (pt * 2.0).round() / 2.0;
        let (mut sym, mut txt) = (props.clone(), props.clone());
        match e.style {
            EncloseStyle::Shrink => {
                txt.size = Some(half(base * 0.7).max(1.0));
                txt.position = Some(half(base * 0.1));
            }
            EncloseStyle::Enlarge => {
                sym.size = Some(half(base * 1.5));
                sym.position = Some(-half(base * 0.2));
            }
        }
        let run = |w: &mut W, p: &CharProps, f: &dyn Fn(&mut W)| {
            w.open("w:r", &[]);
            rpr(w, p);
            f(w);
            w.close("w:r");
        };
        run(w, props, &|w| {
            if locked {
                w.empty("w:fldChar", &[("w:fldCharType", "begin"), ("w:fldLock", "1")])
            } else {
                w.empty("w:fldChar", &[("w:fldCharType", "begin")])
            }
        });
        let code = e.word_instr();
        // `eq \o\ac(` + symbol, `,`, the text, `)`.
        let open = code.find('(').map(|i| i + 1).unwrap_or(0);
        let comma = open + e.shape.symbol().len_utf8();
        let (head, rest) = code.split_at(comma.min(code.len()));
        let text = rest.get(1..rest.len().saturating_sub(1)).unwrap_or("");
        run(w, &sym, &|w| w.code_leaf(tag, &[("xml:space", "preserve")], &format!(" {head}")));
        run(w, props, &|w| w.code_leaf(tag, &[("xml:space", "preserve")], ","));
        run(w, &txt, &|w| w.code_leaf(tag, &[("xml:space", "preserve")], text));
        run(w, props, &|w| w.code_leaf(tag, &[("xml:space", "preserve")], ")"));
        run(w, props, &|w| w.empty("w:fldChar", &[("w:fldCharType", "end")]));
    }

    /// A field's begin, instruction and separate runs.
    /// A field's begin, code and separator; `form` is a legacy form field's `w:ffData`, which
    /// belongs inside the begin.
    pub(super) fn field_start(&self, w: &mut W, instr: &str, locked: bool, dirty: bool, form: &str, props: &CharProps) {
        self.field_code(w, instr, (locked, dirty, form), &[], props);
    }

    /// [`Self::field_start`] for a code that runs over several paragraphs: `marks` are the
    /// paragraph marks in it (offset in the trimmed code, the next paragraph's `w:pPr`). The
    /// caller makes sure nothing but the paragraph is open around the field.
    fn field_code(&self, w: &mut W, instr: &str, (locked, dirty, form): (bool, bool, &str), marks: &[(usize, String)], props: &CharProps) {
        let del = self.is_del(props);
        let run = |w: &mut W, f: &dyn Fn(&mut W)| {
            w.open("w:r", &[]);
            rpr(w, props);
            f(w);
            w.close("w:r");
        };
        run(w, &|w| {
            let mut attrs: Vec<(&str, &str)> = vec![("w:fldCharType", "begin")];
            if locked {
                attrs.push(("w:fldLock", "1"));
            }
            if dirty {
                attrs.push(("w:dirty", "true"));
            }
            if form.is_empty() {
                w.empty("w:fldChar", &attrs);
            } else {
                w.open("w:fldChar", &attrs);
                w.raw(&word_ff_data(form));
                w.close("w:fldChar");
            }
        });
        let tag = if del { "w:delInstrText" } else { "w:instrText" };
        let code = instr.trim();
        let parts: Option<Vec<&str>> = (!marks.is_empty())
            .then(|| {
                let mut from = 0usize;
                let mut parts = Vec::with_capacity(marks.len() + 1);
                for (at, _) in marks {
                    parts.push(code.get(from..*at)?);
                    from = *at;
                }
                parts.push(code.get(from..)?);
                Some(parts)
            })
            .flatten();
        match parts {
            Some(parts) => {
                let last = parts.len().saturating_sub(1);
                for (i, part) in parts.into_iter().enumerate() {
                    if let Some((_, ppr)) = i.checked_sub(1).and_then(|m| marks.get(m)) {
                        w.close("w:p");
                        w.open("w:p", &[]);
                        w.raw(ppr);
                    }
                    let text = match (i == 0, i == last) {
                        (true, _) => format!(" {part}"),
                        (false, true) => format!("{part} "),
                        _ => part.to_string(),
                    };
                    if !text.is_empty() {
                        run(w, &|w| w.code_leaf(tag, &[("xml:space", "preserve")], &text));
                    }
                }
            }
            None => {
                let instr_text = format!(" {code} ");
                run(w, &|w| w.code_leaf(tag, &[("xml:space", "preserve")], &instr_text));
            }
        }
        run(w, &|w| w.empty("w:fldChar", &[("w:fldCharType", "separate")]));
    }
}

/// One `w:r` with `props`, holding what `f` writes (a field character or code).
pub(super) fn field_run(w: &mut W, props: &CharProps, f: &dyn Fn(&mut W)) {
    w.open("w:r", &[]);
    rpr(w, props);
    f(w);
    w.close("w:r");
}
