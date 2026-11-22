use wordcraft_engine::cmd::references::list_formats::{FormatOptions, ListKind, format_options, format_style, formats};

use super::{Sense, Tokens, Ui, WordApp, semibold, vec2};

pub(super) fn heading(ui: &mut Ui, s: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tl!(s)).font(semibold(12.5)));
}

/// A choice from `options` ((value, label)) in a drop-down, named by its visible label.
pub(super) fn choice<T: PartialEq + Clone>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, &str)], label: &egui::Response) {
    let shown = options.iter().find(|(v, _)| v == value).map(|(_, l)| tl!(l).to_string()).unwrap_or_default();
    let combo = craft_ui::ComboBox::from_id_salt(id).selected_text(shown).width(150.0).show_ui(ui, |ui| {
        for (v, l) in options {
            ui.selectable_value(value, v.clone(), tl!(l));
        }
    });
    combo.response.labelled_by(label.id);
}

pub(super) const LEADERS: [(&str, &str); 4] = [("none", "(none)"), ("dot", "........"), ("hyphen", "--------"), ("underscore", "________")];

pub(super) fn leader_char(l: &str) -> Option<char> {
    match l {
        "dot" => Some('.'),
        "hyphen" => Some('-'),
        "underscore" => Some('_'),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Formats (Table of Contents, Table of Figures, Index, Table of Authorities)

/// The Formats lists' names, by the value the commands take.
pub(super) const FORMAT_LABELS: [(&str, &str); 9] = [
    ("template", "From template"),
    ("classic", "Classic"),
    ("distinctive", "Distinctive"),
    ("fancy", "Fancy"),
    ("modern", "Modern"),
    ("centered", "Centered"),
    ("bulleted", "Bulleted"),
    ("formal", "Formal"),
    ("simple", "Simple"),
];

/// The Formats list of `kind`'s dialog, in Word's order: (value, English label).
pub(super) fn format_list(kind: ListKind) -> Vec<(String, &'static str)> {
    std::iter::once("template")
        .chain(formats(kind).iter().map(|(n, _)| *n))
        .map(|v| (v.to_string(), FORMAT_LABELS.iter().find(|(k, _)| *k == v).map_or(v, |(_, l)| *l)))
        .collect()
}

/// The labelled Formats drop-down. A named format picked this frame returns what it sets in the
/// dialog (tab leader, right alignment, letter headings), which the caller copies to its boxes.
pub(super) fn formats_choice(ui: &mut Ui, id: &str, kind: ListKind, format: &mut String) -> Option<FormatOptions> {
    let was = format.clone();
    ui.horizontal(|ui| {
        let label = ui.label(tl!("Formats:"));
        choice(ui, id, format, &format_list(kind), &label);
    });
    if was == *format { None } else { format_options(kind, format) }
}

/// How a preview line is drawn: the character look of its entry style.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct LineLook {
    pub bold: bool,
    pub italic: bool,
    pub caps: bool,
    pub small_caps: bool,
    pub centered: bool,
}

/// The look of style `id` in the preview: the format's definition, or with From template the
/// document's own style (with what it is based on).
pub(super) fn line_look(app: &WordApp, kind: ListKind, format: &str, id: &str) -> LineLook {
    let (chr, para) = match format_style(kind, format, id) {
        Some(x) => x,
        None if app.session.doc.styles.get(id).is_some() => {
            let para = app.session.doc.styles.resolve_para(&wordcraft_doc::ParaProps { style: Some(id.into()), ..Default::default() });
            let chr = app.session.doc.styles.resolve_char(Some(id), &wordcraft_doc::CharProps::default());
            return LineLook {
                bold: chr.bold,
                italic: chr.italic,
                caps: chr.caps,
                small_caps: chr.small_caps,
                centered: para.align == wordcraft_doc::Align::Center,
            };
        }
        None => return LineLook::default(),
    };
    LineLook {
        bold: chr.bold.unwrap_or(false),
        italic: chr.italic.unwrap_or(false),
        caps: chr.caps.unwrap_or(false),
        small_caps: chr.small_caps.unwrap_or(false),
        centered: para.align == Some(wordcraft_doc::Align::Center),
    }
}

/// Sample lines on a white card: (indent level, text, page or empty), with `leader` filling up
/// to right-aligned page numbers (or the page right after the text). Line `i` is drawn in
/// `looks[i]` (plain past the end).
pub(super) fn sample_looks(ui: &mut Ui, lines: &[(usize, String, String)], right: bool, leader: Option<char>, looks: &[LineLook]) {
    let t = Tokens::get(ui.ctx());
    let row = 17.0;
    let (rect, _) = ui.allocate_exact_size(vec2(260.0, row * lines.len().max(1) as f32 + 10.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 2.0, egui::Color32::WHITE);
    p.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
    let font = egui::FontId::proportional(11.0);
    let ink = egui::Color32::BLACK;
    for (i, (level, text, page)) in lines.iter().enumerate() {
        let look = looks.get(i).copied().unwrap_or_default();
        let y = rect.top() + 5.0 + row * i as f32;
        let size = if look.small_caps && !look.caps { 9.0 } else { 11.0 };
        let text = if look.caps || look.small_caps { text.to_uppercase() } else { text.clone() };
        let format = egui::TextFormat {
            font_id: if look.bold { semibold(size) } else { egui::FontId::proportional(size) },
            color: ink,
            italics: look.italic,
            ..Default::default()
        };
        let g = p.layout_job(egui::text::LayoutJob::single_section(text, format));
        let w = g.size().x;
        let pg = p.layout_no_wrap(page.clone(), font.clone(), ink);
        let pw = if page.is_empty() { 0.0 } else { pg.size().x + 4.0 };
        let x = if look.centered && !right { rect.center().x - (w + pw) / 2.0 } else { rect.left() + 8.0 + 12.0 * *level as f32 };
        p.galley(egui::pos2(x, y), g, ink);
        if page.is_empty() {
            continue;
        }
        let pw = pg.size().x;
        let px = if right { rect.right() - 8.0 - pw } else { x + w + 4.0 };
        p.galley(egui::pos2(px, y), pg, ink);
        if right && let Some(c) = leader {
            let dots = p.layout_no_wrap(c.to_string(), font.clone(), egui::Color32::from_gray(90));
            let step = dots.size().x.max(2.0);
            let mut dx = x + w + 4.0;
            while dx + step < px - 3.0 {
                p.galley(egui::pos2(dx, y), dots.clone(), egui::Color32::from_gray(90));
                dx += step;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Caption

/// Labels every document has.
pub(super) const BUILT_IN_LABELS: [&str; 3] = ["Equation", "Figure", "Table"];

pub(super) const NUMBER_FORMATS: [(&str, &str); 5] =
    [("ARABIC", "1, 2, 3, …"), ("alphabetic", "a, b, c, …"), ("ALPHABETIC", "A, B, C, …"), ("roman", "i, ii, iii, …"), ("ROMAN", "I, II, III, …")];

pub(super) const SEPARATORS: [(&str, &str); 5] =
    [("-", "- (hyphen)"), (".", ". (period)"), (":", ": (colon)"), ("\u{2014}", "\u{2014} (em dash)"), ("\u{2013}", "\u{2013} (en dash)")];
