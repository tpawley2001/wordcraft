//! Equations (RTF 1.9.1 "Math"): `{\mmath …}` holds an Office Math equation written with one
//! control word per OMML element (ECMA-376 Part 1 §22.1), `m` + the element's local name
//! (`\mf`, `\mnum`, `\mden`, `\mr`…), a property's value being the text of its group
//! (`{\mbegChr [}`). The groups are read into a small element tree, mapped to
//! [`wordcraft_doc::math`] nodes and kept as an equation; `{\*\mmathPict …}`, the picture Word
//! shows to readers without equations, is read only when the equation gives nothing.

use wordcraft_doc::math::{
    Arg, ColJc, FracKind, LimLoc, MAX_DEPTH, MAX_MATRIX_COLS, MAX_MATRIX_ROWS, MNode, MRun, MScr, MSty, ScriptKind, merge_runs, parse_linear,
    to_linear,
};

use super::export::esc;
use super::state::Dest;
use super::{Inline, Reader};

/// Most elements and most text bytes one equation keeps.
const MAX_ELEMENTS: usize = 50_000;
const MAX_TEXT: usize = 200_000;

/// One group of an equation: its element name (the control word without its `m`, empty for a
/// group that names none), its numeric parameter, and its text and groups in order.
#[derive(Debug, Default)]
struct MEl {
    name: String,
    val: Option<i32>,
    items: Vec<Item>,
    /// The group depth it was opened at.
    depth: usize,
}

#[derive(Debug)]
enum Item {
    Text(String),
    El(MEl),
}

/// The `\mmath` group being read: its open groups, outermost (the `\mmath` group) first.
#[derive(Debug, Default)]
pub(super) struct MathRead {
    open: Vec<MEl>,
    elements: usize,
    text: usize,
    /// How many inlines the paragraph held when the equation started.
    para_len: usize,
}

impl MEl {
    /// The groups inside, looking through groups that name no element.
    fn els(&self) -> Vec<&MEl> {
        let mut out = Vec::new();
        let mut stack: Vec<std::slice::Iter<'_, Item>> = vec![self.items.iter()];
        while let Some(it) = stack.last_mut() {
            match it.next() {
                Some(Item::El(e)) if e.name.is_empty() && stack.len() < MAX_DEPTH => stack.push(e.items.iter()),
                Some(Item::El(e)) => out.push(e),
                Some(Item::Text(_)) => {}
                None => {
                    stack.pop();
                }
            }
        }
        out
    }

    fn child(&self, name: &str) -> Option<&MEl> {
        self.els().into_iter().find(|e| e.name == name)
    }

    /// All text inside, except in property groups (`…Pr`).
    fn text(&self) -> String {
        let mut s = String::new();
        let mut stack: Vec<std::slice::Iter<'_, Item>> = vec![self.items.iter()];
        while let Some(it) = stack.last_mut() {
            match it.next() {
                Some(Item::Text(t)) => s.push_str(t),
                Some(Item::El(e)) if !e.name.ends_with("Pr") && stack.len() < MAX_DEPTH => stack.push(e.items.iter()),
                Some(Item::El(_)) => {}
                None => {
                    stack.pop();
                }
            }
        }
        s
    }

    fn has(&self, name: &str) -> bool {
        let mut stack: Vec<&MEl> = vec![self];
        while let Some(e) = stack.pop() {
            if e.name == name {
                return true;
            }
            stack.extend(e.items.iter().filter_map(|i| if let Item::El(e) = i { Some(e) } else { None }));
        }
        false
    }
}

/// An on/off property `name` of properties group `pr` (absent: `default`; present with no value:
/// on).
fn on(pr: Option<&MEl>, name: &str, default: bool) -> bool {
    let Some(p) = pr.and_then(|p| p.child(name)) else { return default };
    if let Some(v) = p.val {
        return v != 0;
    }
    !matches!(p.text().trim(), "off" | "0" | "false")
}

fn opt_on(pr: Option<&MEl>, name: &str) -> Option<bool> {
    pr.and_then(|p| p.child(name)).map(|_| on(pr, name, true))
}

fn val(pr: Option<&MEl>, name: &str) -> Option<String> {
    pr.and_then(|p| p.child(name)).map(|c| c.text().trim().to_string())
}

/// A character property: `None` when absent, `Some(None)` when empty.
fn chr(pr: Option<&MEl>, name: &str) -> Option<Option<char>> {
    pr.and_then(|p| p.child(name)).map(|c| c.text().chars().find(|c| !c.is_control()))
}

fn sub_arg(e: &MEl, name: &str, depth: usize) -> Arg {
    e.child(name).map(|c| arg(c, depth + 1)).unwrap_or_default()
}

fn args(e: &MEl, name: &str, depth: usize) -> Vec<Arg> {
    e.els().into_iter().filter(|c| c.name == name).map(|c| arg(c, depth + 1)).collect()
}

/// The math content of an argument group (`\me`, `\mnum`…): its runs and structures; text right
/// in it is a run too.
fn arg(e: &MEl, depth: usize) -> Arg {
    let mut out = Vec::new();
    if depth > MAX_DEPTH {
        return out;
    }
    for item in &e.items {
        match item {
            Item::Text(t) if !t.trim().is_empty() => out.push(MNode::Run(MRun::new(t.clone()))),
            Item::Text(_) => {}
            Item::El(k) => node(k, depth, &mut out),
        }
    }
    out
}

fn run(r: &MEl) -> Option<MRun> {
    let text = r.text();
    if text.is_empty() {
        return None;
    }
    let mut out = MRun { text, ..Default::default() };
    let pr = r.child("rPr");
    out.sty = match val(pr, "sty").as_deref() {
        Some("p") => Some(MSty::Plain),
        Some("b") => Some(MSty::Bold),
        Some("i") => Some(MSty::Italic),
        Some("bi") => Some(MSty::BoldItalic),
        _ => None,
    };
    out.scr = match val(pr, "scr").as_deref() {
        Some("script") => MScr::Script,
        Some("fraktur") => MScr::Fraktur,
        Some("double-struck") => MScr::DoubleStruck,
        Some("sans-serif") => MScr::SansSerif,
        Some("monospace") => MScr::Monospace,
        _ => MScr::Roman,
    };
    out.nor = on(pr, "nor", false);
    out.lit = on(pr, "lit", false);
    Some(out)
}

fn node(k: &MEl, depth: usize, out: &mut Arg) {
    let d = depth + 1;
    if d > MAX_DEPTH {
        return;
    }
    match k.name.as_str() {
        "r" => out.extend(run(k).map(MNode::Run)),
        "f" => {
            let kind = match val(k.child("fPr"), "type").as_deref() {
                Some("skw") => FracKind::Skewed,
                Some("lin") => FracKind::Linear,
                Some("noBar") => FracKind::NoBar,
                _ => FracKind::Bar,
            };
            out.push(MNode::Frac { kind, num: sub_arg(k, "num", d), den: sub_arg(k, "den", d) });
        }
        "sSup" | "sSub" | "sSubSup" | "sPre" => {
            let kind = match k.name.as_str() {
                "sSup" => ScriptKind::Sup,
                "sSub" => ScriptKind::Sub,
                "sSubSup" => ScriptKind::SubSup,
                _ => ScriptKind::Pre,
            };
            let sub = if kind == ScriptKind::Sup { Vec::new() } else { sub_arg(k, "sub", d) };
            let sup = if kind == ScriptKind::Sub { Vec::new() } else { sub_arg(k, "sup", d) };
            out.push(MNode::Script { kind, base: sub_arg(k, "e", d), sub, sup });
        }
        "rad" => out.push(MNode::Rad { deg: sub_arg(k, "deg", d), deg_hide: on(k.child("radPr"), "degHide", false), e: sub_arg(k, "e", d) }),
        "nary" => {
            let pr = k.child("naryPr");
            let lim_loc = match val(pr, "limLoc").as_deref() {
                Some("undOvr") => Some(LimLoc::UndOvr),
                Some("subSup") => Some(LimLoc::SubSup),
                _ => None,
            };
            out.push(MNode::Nary {
                chr: chr(pr, "chr").flatten().unwrap_or('∫'),
                lim_loc,
                grow: opt_on(pr, "grow"),
                sub_hide: on(pr, "subHide", false),
                sup_hide: on(pr, "supHide", false),
                sub: sub_arg(k, "sub", d),
                sup: sub_arg(k, "sup", d),
                e: sub_arg(k, "e", d),
            });
        }
        "d" => {
            let pr = k.child("dPr");
            let elems = args(k, "e", d);
            out.push(MNode::Delim {
                beg: chr(pr, "begChr").unwrap_or(Some('(')),
                end: chr(pr, "endChr").unwrap_or(Some(')')),
                sep: chr(pr, "sepChr").unwrap_or(Some('|')),
                grow: on(pr, "grow", true),
                shp_match: val(pr, "shp").as_deref() == Some("match"),
                elems: if elems.is_empty() { vec![Vec::new()] } else { elems },
            });
        }
        "func" => out.push(MNode::Func { name: sub_arg(k, "fName", d), e: sub_arg(k, "e", d) }),
        "limLow" | "limUpp" => out.push(MNode::Lim { upper: k.name == "limUpp", e: sub_arg(k, "e", d), lim: sub_arg(k, "lim", d) }),
        "acc" => out.push(MNode::Acc { chr: chr(k.child("accPr"), "chr").flatten().unwrap_or('\u{302}'), e: sub_arg(k, "e", d) }),
        "bar" => out.push(MNode::Bar { top: val(k.child("barPr"), "pos").as_deref() == Some("top"), e: sub_arg(k, "e", d) }),
        "borderBox" => {
            let pr = k.child("borderBoxPr");
            out.push(MNode::BorderBox {
                hide: ["hideTop", "hideBot", "hideLeft", "hideRight"].map(|n| on(pr, n, false)),
                strike: ["strikeH", "strikeV", "strikeBLTR", "strikeTLBR"].map(|n| on(pr, n, false)),
                e: sub_arg(k, "e", d),
            });
        }
        "box" => out.push(MNode::Boxed { e: sub_arg(k, "e", d) }),
        "groupChr" => {
            let pr = k.child("groupChrPr");
            out.push(MNode::GroupChr {
                chr: chr(pr, "chr").flatten().unwrap_or('\u{23DF}'),
                top: val(pr, "pos").as_deref() == Some("top"),
                e: sub_arg(k, "e", d),
            });
        }
        "eqArr" => out.push(MNode::EqArr { rows: args(k, "e", d) }),
        "m" => {
            let rows = k
                .els()
                .into_iter()
                .filter(|r| r.name == "mr")
                .take(MAX_MATRIX_ROWS)
                .map(|r| args(r, "e", d).into_iter().take(MAX_MATRIX_COLS).collect())
                .collect();
            out.push(MNode::Matrix { rows, col_jc: Vec::<ColJc>::new() });
        }
        "phant" => {
            let pr = k.child("phantPr");
            out.push(MNode::Phant {
                show: on(pr, "show", true),
                zero_wid: on(pr, "zeroWid", false),
                zero_asc: on(pr, "zeroAsc", false),
                zero_desc: on(pr, "zeroDesc", false),
                e: sub_arg(k, "e", d),
            });
        }
        // Properties (and the control character's formatting) are read by their element.
        n if n.ends_with("Pr") => {}
        // An equation paragraph, an equation, a group naming no element, or one we don't know:
        // its content, text included.
        _ => out.extend(arg(k, d)),
    }
}

impl Reader {
    /// `\mmath` starts an equation in the text.
    pub(super) fn begin_math(&mut self) {
        let root = MEl { name: "mmath".into(), depth: self.depth(), ..Default::default() };
        self.math = Some(Box::new(MathRead { open: vec![root], para_len: self.para.inlines.len(), ..Default::default() }));
        self.math_pict = false;
    }

    /// A group opened inside the equation.
    pub(super) fn math_open(&mut self) {
        let depth = self.depth();
        let Some(m) = self.math.as_deref_mut() else { return };
        if m.elements >= MAX_ELEMENTS {
            return;
        }
        m.elements += 1;
        m.open.push(MEl { depth, ..Default::default() });
    }

    /// A group is about to close: when it is one of the equation's, it goes into its parent, and
    /// the `\mmath` group's end makes the equation.
    pub(super) fn math_close(&mut self) {
        let depth = self.depth();
        let Some(m) = self.math.as_deref_mut() else { return };
        if m.open.last().is_none_or(|e| e.depth != depth) {
            return;
        }
        let Some(e) = m.open.pop() else { return };
        match m.open.last_mut() {
            Some(parent) => parent.items.push(Item::El(e)),
            None => {
                let para_len = m.para_len;
                self.math = None;
                self.finish_math(&e, para_len);
            }
        }
    }

    /// A control word inside the equation: an element's name (`m` + its OMML name) names its
    /// group; `\mmathPict` reads its picture; `\u` and the character words are text; other
    /// words (character formatting) are skipped. `false`: read the word as anywhere else.
    pub(super) fn math_word(&mut self, w: &str, p: Option<i32>) -> bool {
        if w == "mmathPict" {
            self.st.dest = Dest::Body;
            return true;
        }
        if matches!(
            w,
            "u" | "uc" | "tab" | "emdash" | "endash" | "bullet" | "lquote" | "rquote" | "ldblquote" | "rdblquote" | "emspace" | "enspace" | "qmspace"
        ) {
            return false;
        }
        let depth = self.depth();
        let Some(name) = w.strip_prefix('m').filter(|n| !n.is_empty()) else { return true };
        let Some(m) = self.math.as_deref_mut() else { return true };
        let Some(top) = m.open.last_mut() else { return true };
        if top.depth == depth && top.name.is_empty() {
            top.name = name.to_string();
            top.val = p;
        } else if m.elements < MAX_ELEMENTS {
            m.elements += 1;
            top.items.push(Item::El(MEl { name: name.to_string(), val: p, items: Vec::new(), depth: usize::MAX }));
        }
        true
    }

    /// Text inside the equation.
    pub(super) fn math_text(&mut self, s: &str) {
        let Some(m) = self.math.as_deref_mut() else { return };
        if m.text.saturating_add(s.len()) > MAX_TEXT {
            return;
        }
        m.text += s.len();
        let Some(top) = m.open.last_mut() else { return };
        if let Some(Item::Text(t)) = top.items.last_mut() {
            t.push_str(s);
        } else {
            top.items.push(Item::Text(s.to_string()));
        }
    }

    /// The `\mmath` group ended: an equation that gives anything replaces its fallback picture;
    /// one that gives nothing lets the picture be read.
    fn finish_math(&mut self, root: &MEl, para_len: usize) {
        let nodes = merge_runs(arg(root, 0));
        let linear = to_linear(&nodes);
        if nodes.is_empty() || linear.trim().is_empty() {
            self.math_pict = true;
            return;
        }
        // A fallback picture read inside the group is only the equation's picture.
        let mut k = 0usize;
        self.para.inlines.retain(|i| {
            k += 1;
            k <= para_len || !matches!(i, Inline::Image(_))
        });
        self.para.inlines.push(Inline::Equation { linear, display: root.has("oMathPara") });
        self.para_has = true;
    }
}

/// An equation in the linear format as an RTF `{\mmath …}` group.
pub(super) fn equation(linear: &str, display: bool) -> String {
    let nodes = parse_linear(linear);
    let mut body = String::new();
    write_arg(&nodes, &mut body, 0);
    if display { format!("{{\\mmath{{\\*\\moMathPara{{\\*\\moMath {body}}}}}}}") } else { format!("{{\\mmath{{\\*\\moMath {body}}}}}") }
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn chr_val(c: Option<char>) -> String {
    c.map(|c| esc(&c.to_string())).unwrap_or_default()
}

fn group(name: &str, a: &[MNode], out: &mut String, depth: usize) {
    out.push_str(&format!("{{\\m{name} "));
    write_arg(a, out, depth + 1);
    out.push('}');
}

fn write_arg(a: &[MNode], out: &mut String, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for n in a {
        write_node(n, out, depth);
    }
}

/// The `\mnaryPr` group of an n-ary operator.
fn nary_pr(chr: char, lim_loc: Option<LimLoc>, grow: Option<bool>, sub_hide: bool, sup_hide: bool) -> String {
    let mut out = format!("{{\\mnaryPr{{\\mchr {}}}", chr_val(Some(chr)));
    if let Some(l) = lim_loc {
        out.push_str(&format!("{{\\mlimLoc {}}}", if l == LimLoc::UndOvr { "undOvr" } else { "subSup" }));
    }
    if let Some(g) = grow {
        out.push_str(&format!("{{\\mgrow {}}}", on_off(g)));
    }
    if sub_hide {
        out.push_str("{\\msubHide on}");
    }
    if sup_hide {
        out.push_str("{\\msupHide on}");
    }
    out.push('}');
    out
}

fn write_run(r: &MRun, out: &mut String) {
    out.push_str("{\\mr ");
    let mut pr = String::new();
    if let Some(s) = r.sty {
        let v = match s {
            MSty::Plain => "p",
            MSty::Bold => "b",
            MSty::Italic => "i",
            MSty::BoldItalic => "bi",
        };
        pr.push_str(&format!("{{\\msty {v}}}"));
    }
    let scr = match r.scr {
        MScr::Roman => "",
        MScr::Script => "script",
        MScr::Fraktur => "fraktur",
        MScr::DoubleStruck => "double-struck",
        MScr::SansSerif => "sans-serif",
        MScr::Monospace => "monospace",
    };
    if !scr.is_empty() {
        pr.push_str(&format!("{{\\mscr {scr}}}"));
    }
    if r.nor {
        pr.push_str("{\\mnor on}");
    }
    if r.lit {
        pr.push_str("{\\mlit on}");
    }
    if !pr.is_empty() {
        out.push_str(&format!("{{\\mrPr {pr}}}"));
    }
    out.push_str(&esc(&r.text));
    out.push('}');
}

fn write_node(n: &MNode, out: &mut String, d: usize) {
    match n {
        MNode::Run(r) => write_run(r, out),
        MNode::Frac { kind, num, den } => {
            out.push_str("{\\mf ");
            let t = match kind {
                FracKind::Bar => "",
                FracKind::Skewed => "skw",
                FracKind::Linear => "lin",
                FracKind::NoBar => "noBar",
            };
            if !t.is_empty() {
                out.push_str(&format!("{{\\mfPr{{\\mtype {t}}}}}"));
            }
            group("num", num, out, d);
            group("den", den, out, d);
            out.push('}');
        }
        MNode::Script { kind, base, sub, sup } => {
            let name = match kind {
                ScriptKind::Sup => "sSup",
                ScriptKind::Sub => "sSub",
                ScriptKind::SubSup => "sSubSup",
                ScriptKind::Pre => "sPre",
            };
            out.push_str(&format!("{{\\m{name} "));
            if *kind == ScriptKind::Pre {
                group("sub", sub, out, d);
                group("sup", sup, out, d);
                group("e", base, out, d);
            } else {
                group("e", base, out, d);
                if *kind != ScriptKind::Sup {
                    group("sub", sub, out, d);
                }
                if *kind != ScriptKind::Sub {
                    group("sup", sup, out, d);
                }
            }
            out.push('}');
        }
        MNode::Rad { deg, deg_hide, e } => {
            out.push_str("{\\mrad ");
            if *deg_hide {
                out.push_str("{\\mradPr{\\mdegHide on}}");
            }
            group("deg", deg, out, d);
            group("e", e, out, d);
            out.push('}');
        }
        MNode::Nary { chr, lim_loc, grow, sub_hide, sup_hide, sub, sup, e } => {
            out.push_str(&format!("{{\\mnary {}", nary_pr(*chr, *lim_loc, *grow, *sub_hide, *sup_hide)));
            group("sub", sub, out, d);
            group("sup", sup, out, d);
            group("e", e, out, d);
            out.push('}');
        }
        MNode::Delim { beg, end, sep, grow, shp_match, elems } => {
            out.push_str(&format!("{{\\md {{\\mdPr{{\\mbegChr {}}}{{\\mendChr {}}}{{\\msepChr {}}}", chr_val(*beg), chr_val(*end), chr_val(*sep)));
            if !grow {
                out.push_str("{\\mgrow off}");
            }
            if *shp_match {
                out.push_str("{\\mshp match}");
            }
            out.push('}');
            for e in elems {
                group("e", e, out, d);
            }
            out.push('}');
        }
        MNode::Func { name, e } => {
            out.push_str("{\\mfunc ");
            group("fName", name, out, d);
            group("e", e, out, d);
            out.push('}');
        }
        MNode::Lim { upper, e, lim } => {
            out.push_str(if *upper { "{\\mlimUpp " } else { "{\\mlimLow " });
            group("e", e, out, d);
            group("lim", lim, out, d);
            out.push('}');
        }
        MNode::Acc { chr, e } => {
            out.push_str(&format!("{{\\macc {{\\maccPr{{\\mchr {}}}}}", chr_val(Some(*chr))));
            group("e", e, out, d);
            out.push('}');
        }
        MNode::Bar { top, e } => {
            out.push_str(&format!("{{\\mbar {{\\mbarPr{{\\mpos {}}}}}", if *top { "top" } else { "bot" }));
            group("e", e, out, d);
            out.push('}');
        }
        MNode::BorderBox { hide, strike, e } => {
            out.push_str("{\\mborderBox ");
            let mut pr = String::new();
            for (name, v) in ["hideTop", "hideBot", "hideLeft", "hideRight"]
                .iter()
                .zip(hide)
                .chain(["strikeH", "strikeV", "strikeBLTR", "strikeTLBR"].iter().zip(strike))
            {
                if *v {
                    pr.push_str(&format!("{{\\m{name} on}}"));
                }
            }
            if !pr.is_empty() {
                out.push_str(&format!("{{\\mborderBoxPr {pr}}}"));
            }
            group("e", e, out, d);
            out.push('}');
        }
        MNode::Boxed { e } => {
            out.push_str("{\\mbox ");
            group("e", e, out, d);
            out.push('}');
        }
        MNode::GroupChr { chr, top, e } => {
            out.push_str(&format!(
                "{{\\mgroupChr {{\\mgroupChrPr{{\\mchr {}}}{{\\mpos {}}}}}",
                chr_val(Some(*chr)),
                if *top { "top" } else { "bot" }
            ));
            group("e", e, out, d);
            out.push('}');
        }
        MNode::EqArr { rows } => {
            out.push_str("{\\meqArr ");
            for r in rows {
                group("e", r, out, d);
            }
            out.push('}');
        }
        MNode::Matrix { rows, .. } => {
            out.push_str("{\\mm ");
            for r in rows {
                out.push_str("{\\mmr ");
                for c in r {
                    group("e", c, out, d);
                }
                out.push('}');
            }
            out.push('}');
        }
        MNode::Phant { show, zero_wid, zero_asc, zero_desc, e } => {
            out.push_str(&format!(
                "{{\\mphant {{\\mphantPr{{\\mshow {}}}{{\\mzeroWid {}}}{{\\mzeroAsc {}}}{{\\mzeroDesc {}}}}}",
                on_off(*show),
                on_off(*zero_wid),
                on_off(*zero_asc),
                on_off(*zero_desc)
            ));
            group("e", e, out, d);
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use wordcraft_doc::math::{MNode, parse_linear};
    use wordcraft_doc::para::InlineObject;

    fn equations(rtf: &str) -> Vec<(String, bool)> {
        let d = super::super::import(rtf.as_bytes()).unwrap();
        let mut v = Vec::new();
        d.objects_in_reading_order(&mut |o| {
            if let InlineObject::Equation { linear, display, .. } = o {
                v.push((linear.clone(), *display));
            }
        });
        v
    }

    #[test]
    fn a_document_equation_is_written_as_math_and_reads_back() {
        let mut para = crate::model::Para::default();
        para.push_text("Area ", &Default::default());
        para.inlines.push(crate::model::Inline::Equation { linear: "x^2".into(), display: false });
        let flow = crate::model::Flow { blocks: vec![crate::model::FBlock::Para(para)], ..Default::default() };
        let doc = crate::model::to_doc(&flow);
        let out = super::super::export(&doc);
        assert!(out.contains("\\mmath"), "{out}");
        let eqs = equations(&out);
        assert_eq!(eqs.len(), 1, "{out}");
        assert!(matches!(parse_linear(&eqs[0].0).as_slice(), [MNode::Script { .. }]), "{eqs:?}");
    }

    #[test]
    fn delimiters_sums_and_matrices_survive_a_round_trip() {
        for linear in ["(a+b)", "∑_(i=1)^n▒i", "■(a&b@c&d)", "√(3&x)"] {
            let rtf = format!("{{\\rtf1\\ansi\\pard {}\\par}}", super::equation(linear, true));
            let first = equations(&rtf);
            assert_eq!(first.len(), 1, "{linear}: {rtf}");
            assert!(first[0].1, "{linear}: display");
            assert_eq!(parse_linear(&first[0].0), parse_linear(linear), "{linear}: {rtf}");
        }
    }

    #[test]
    fn hostile_equations_never_panic() {
        let deep = format!("{{\\rtf1\\ansi {{\\mmath{}x{}}}\\par}}", "{\\mf{\\mnum".repeat(400), "}}".repeat(400));
        let wide = format!("{{\\rtf1\\ansi {{\\mmath{{\\*\\moMath{}}}}}\\par}}", "{\\mm{\\mmr{\\me 1}{\\me 2}}}".repeat(2000));
        for rtf in [
            deep.as_str(),
            wide.as_str(),
            "{\\rtf1\\ansi {\\mmath{\\*\\moMath{\\md{\\mdPr{\\mbegChr}{\\mendChr\\u8722?}}{\\me}}}}\\par}",
            "{\\rtf1\\ansi {\\mmath{\\*\\moMath{\\mnary{\\mnaryPr{\\msubHide1}{\\mchr}}{\\mzzz q}}",
            "{\\rtf1\\ansi {\\mmath}{\\*\\mmathPict}\\par}",
        ] {
            let _ = super::super::parse(rtf.as_bytes());
            let _ = super::super::import(rtf.as_bytes());
        }
    }
}
