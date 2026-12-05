use super::{MeasureExt, Ui, Value, WordApp, json, semibold};
use wordcraft_doc::section::MultiplePages;

/// Labels of Page Setup's paper size (#1433), in one place in case Word's wording differs.
pub(crate) const PAPER_LABELS: PaperLabels =
    PaperLabels { group: "Paper", size: "Paper size:", custom: "Custom size", width: "Width:", height: "Height:", more: "More Paper Sizes…" };

pub(crate) struct PaperLabels {
    pub group: &'static str,
    pub size: &'static str,
    pub custom: &'static str,
    pub width: &'static str,
    pub height: &'static str,
    /// The Size menu's last item, opening Page Setup.
    pub more: &'static str,
}

/// The named paper size `paper` (in the measurement unit, either orientation) is, or None for a
/// custom size.
pub(crate) fn paper_entry(paper: (f32, f32)) -> Option<&'static str> {
    let ppu = crate::options::unit().pt_per_unit();
    wordcraft_geom::paper_name(paper.0 * ppu, paper.1 * ppu)
}

/// The Sheets per booklet list, 0 being All: All and 4 to 40 in fours, as Word for Mac 16.113.4
/// offers (user-checked). Word's "Auto" entry is left out: what it writes is unknown. A
/// document's own count (1-40) is listed too, so it can be kept.
pub(super) fn booklet_sheet_choices(current: u16) -> Vec<u16> {
    let mut v: Vec<u16> = std::iter::once(0).chain((4..=wordcraft_doc::MAX_BOOKLET_SHEETS).step_by(4)).collect();
    if current <= wordcraft_doc::MAX_BOOKLET_SHEETS && !v.contains(&current) {
        v.push(current);
        v.sort_unstable();
    }
    v
}

/// The commands Page Setup's OK runs for the paper, orientation and margins (#1433), all in the
/// measurement unit as the dialog shows them. Refuses when the margins don't fit the paper.
/// Otherwise it orders them so that none is refused on the way: the size first
/// when the section's margins fit it, else the margins first, else margins of 0 in between.
/// `layout.size` keeps the section's orientation; `layout.orientation` then turns the page and
/// its margins to what the dialog shows. A size equal to the opened one (either way round,
/// within 0.01 pt) doesn't run `layout.size`. The gutter and the header and footer distances
/// are the ones the dialog changed (None: as opened); only those go into `layout.margins`, so
/// each selected section keeps its own others.
/// The margins must fit the page as the Multiple pages mode lays it out (half the sheet for 2
/// pages per sheet and Book fold).
/// An exact (negative) top or bottom the dialog still shows as the section has it, on a page
/// not turned, is left out of `layout.margins`, which keeps a side left out (a negative given
/// counts as zero): changing another side keeps it exact, as the ruler does. The fit checks
/// count an exact margin at its size.
pub(super) fn page_layout_commands(
    app: &WordApp,
    (paper, was): ((f32, f32), (f32, f32)),
    landscape: bool,
    (top, bottom, left, right): (f32, f32, f32, f32),
    (gutter, header, footer): (Option<f32>, Option<f32>, Option<f32>),
    multiple: MultiplePages,
) -> Result<Vec<(&'static str, Value)>, &'static str> {
    use wordcraft_engine::cmd::page::{MARGINS_DONT_FIT, margins_fit, sect};
    let ppu = crate::options::unit().pt_per_unit();
    let (paper, was) = ((paper.0 * ppu, paper.1 * ppu), (was.0 * ppu, was.1 * ppu));
    let m = (top * ppu, bottom * ppu, left * ppu, right * ppu);
    let gutter = gutter.map(|g| g * ppu);
    let cur = sect(&app.session);
    // The dialog shows a margin in its unit; within 0.01 pt it is the one the section has.
    let kept = |shown: f32, now: f32| landscape == cur.landscape && now < 0.0 && (shown - now).abs() < 0.01;
    let (keep_top, keep_bottom) = (kept(m.0, cur.margin_top), kept(m.1, cur.margin_bottom));
    let sizes = |(t, b, l, r): (f32, f32, f32, f32)| (t.abs(), b.abs(), l.abs(), r.abs());
    // The sides `layout.margins` sets: all but the exact ones kept.
    let drop_kept = |mut v: Value| {
        for (keep, k) in [(keep_top, "top"), (keep_bottom, "bottom")] {
            if keep && let Some(o) = v.as_object_mut() {
                o.remove(k);
            }
        }
        v
    };
    let m = sizes(m);
    let new_gutter = gutter.unwrap_or(cur.gutter);
    let turned = |on: bool, (a, b): (f32, f32)| if on { (a.max(b), a.min(b)) } else { (a.min(b), a.max(b)) };
    // The margins must fit the page, which is half the sheet in a multiple-pages mode.
    let sheet = turned(landscape, paper);
    if !margins_fit(multiple.page_size(sheet.0, sheet.1, landscape), m, new_gutter) {
        return Err(MARGINS_DONT_FIT);
    }
    let ((w0, h0), (w1, h1)) = (turned(false, paper), turned(false, was));
    let new_size = (w0 - w1).abs() >= 0.01 || (h0 - h1).abs() >= 0.01;
    let size = ("layout.size", json!({"width": paper.0, "height": paper.1}));
    let orientation = ("layout.orientation", json!({"value": if landscape { "landscape" } else { "portrait" }}));
    // A changed gutter and header and footer distances go with the margins, in points.
    let mut margins = json!({"top": m.0, "bottom": m.1, "left": m.2, "right": m.3});
    for (key, value) in [("gutter", gutter), ("header", header.map(|h| h * ppu)), ("footer", footer.map(|f| f * ppu))] {
        if let Some(value) = value {
            margins[key] = json!(value);
        }
    }
    let margins = ("layout.margins", drop_kept(margins));
    let old_margins = sizes((cur.margin_top, cur.margin_bottom, cur.margin_left, cur.margin_right));
    // `layout.size` run first checks the section's margins and gutter as they are now.
    Ok(if !new_size || margins_fit(turned(cur.landscape, paper), old_margins, cur.gutter) {
        let mut v = if new_size { vec![size] } else { Vec::new() };
        v.extend([orientation, margins]);
        v
    } else if margins_fit(turned(landscape, (cur.page_w, cur.page_h)), m, new_gutter) {
        vec![orientation, margins, size]
    } else {
        // A changed gutter is 0 in between too; an unchanged one stays as each section has it.
        let mut zero = json!({"top": 0.0, "bottom": 0.0, "left": 0.0, "right": 0.0});
        if gutter.is_some() {
            zero["gutter"] = json!(0.0);
        }
        vec![orientation, ("layout.margins", drop_kept(zero)), size, margins]
    })
}

/// Run a dialog's commands as one undo step. If one fails, put the document and the undo stack
/// back as they were (nothing applied) and return its error.
pub(super) fn run_as_one_step(app: &mut WordApp, commands: Vec<(&str, Value)>) -> Result<(), String> {
    let snapshot = app.session.edit_snapshot();
    for (i, (id, params)) in commands.into_iter().enumerate() {
        if i > 0 {
            app.session.join_next_undo();
        }
        if let Err(e) = app.run(id, params) {
            app.session.restore(snapshot);
            return Err(e);
        }
    }
    Ok(())
}

/// Page Setup's Paper group (#1433): a Paper size list (the named sizes and Custom size) and
/// the width and height. The fields follow the orientation (the wide side is the width in
/// landscape), and a typed size that is wider than tall turns the orientation to landscape.
pub(super) fn page_paper_group(ui: &mut Ui, paper: &mut (f32, f32), landscape: &mut bool, custom: &mut bool, lock: bool) {
    if !lock && ((*landscape && paper.0 < paper.1) || (!*landscape && paper.0 > paper.1)) {
        *paper = (paper.1, paper.0);
    }
    let unit = crate::options::unit();
    let ppu = unit.pt_per_unit();
    let l = &PAPER_LABELS;
    ui.label(egui::RichText::new(tl!(l.group)).font(semibold(12.5)));
    ui.horizontal(|ui| {
        let label = ui.label(tl!(l.size));
        let entry = paper_entry(*paper).filter(|_| !*custom);
        let shown = tl!(entry.unwrap_or(l.custom));
        let combo = craft_ui::ComboBox::from_id_salt("ps_paper_size").width(180.0).height(400.0).selected_text(shown).show_ui(ui, |ui| {
            for (n, w, h) in wordcraft_geom::PAPER_SIZES {
                if ui.selectable_label(entry == Some(*n), tl!(n)).clicked() {
                    let (w, h) = (w / ppu, h / ppu);
                    *paper = if *landscape { (w.max(h), w.min(h)) } else { (w.min(h), w.max(h)) };
                    *custom = false;
                }
            }
            // Custom size keeps the numbers to edit, and stays chosen while they match a name.
            if ui.selectable_label(entry.is_none(), tl!(l.custom)).clicked() {
                *custom = true;
            }
        });
        combo.response.labelled_by(label.id);
    });
    crate::rtl::Table::new("ps_paper").columns(4).show(ui, |t| {
        use wordcraft_engine::cmd::page::{MAX_PAGE_SIDE, MIN_PAGE_SIDE};
        let range = MIN_PAGE_SIDE / ppu..=MAX_PAGE_SIDE / ppu;
        t.row(|r| {
            let width_label = r.cell(|ui| ui.label(tl!(l.width)));
            let w = r.cell(|ui| {
                ui.add(egui::DragValue::new(&mut paper.0).speed(3.6 / ppu).range(range.clone()).measure(unit).max_decimals(2).clip_text(true))
                    .labelled_by(width_label.id)
            });
            let height_label = r.cell(|ui| ui.label(tl!(l.height)));
            let h = r.cell(|ui| {
                ui.add(egui::DragValue::new(&mut paper.1).speed(3.6 / ppu).range(range).measure(unit).max_decimals(2).clip_text(true))
                    .labelled_by(height_label.id)
            });
            if !lock && (w.changed() || h.changed()) && paper.0 != paper.1 {
                *landscape = paper.0 > paper.1;
            }
        });
    });
}

/// Page Setup's "Vertical alignment:" box (Word's Layout tab).
pub(super) fn page_valign_combo(ui: &mut egui::Ui, valign: &mut wordcraft_doc::section::PageVAlign) {
    use wordcraft_doc::section::PageVAlign;
    const CHOICES: [(PageVAlign, &str); 4] =
        [(PageVAlign::Top, "Top"), (PageVAlign::Center, "Center"), (PageVAlign::Justify, "Justified"), (PageVAlign::Bottom, "Bottom")];
    ui.horizontal(|ui| {
        let label = ui.label(tl!("Vertical alignment:"));
        let shown = CHOICES.iter().find(|(v, _)| v == valign).map_or("", |(_, l)| tl!(l));
        let combo = craft_ui::ComboBox::from_id_salt("ps_valign").selected_text(shown).show_ui(ui, |ui| {
            for (v, l) in CHOICES {
                ui.selectable_value(valign, v, tl!(l));
            }
        });
        combo.response.labelled_by(label.id);
    });
}

/// Page Setup's "Section start:" box (Word's Layout tab): the section's break type
/// (`layout.sectionStart`, DOCX `w:type` ST_SectionMark).
pub(super) fn page_section_start_combo(ui: &mut egui::Ui, start: &mut wordcraft_doc::section::SectionStart) {
    use wordcraft_doc::section::SectionStart;
    const CHOICES: [(SectionStart, &str); 5] = [
        (SectionStart::Continuous, "Continuous"),
        (SectionStart::NextColumn, "New column"),
        (SectionStart::NextPage, "New page"),
        (SectionStart::EvenPage, "Even page"),
        (SectionStart::OddPage, "Odd page"),
    ];
    ui.horizontal(|ui| {
        let label = ui.label(tl!("Section start:"));
        let shown = CHOICES.iter().find(|(v, _)| v == start).map_or("", |(_, l)| tl!(l));
        let combo = craft_ui::ComboBox::from_id_salt("ps_section_start").selected_text(shown).show_ui(ui, |ui| {
            for (v, l) in CHOICES {
                ui.selectable_value(start, v, tl!(l));
            }
        });
        combo.response.labelled_by(label.id);
    });
}

/// Whether Page Setup's "Suppress endnotes" box is available: the caret section's endnotes go at
/// the end of each section (Word greys the box while they go at the end of the document).
pub(super) fn page_endnotes_at_section_end(app: &super::WordApp) -> bool {
    let sect = wordcraft_engine::cmd::page::sect(&app.session);
    app.session.doc.note_options(&sect, true).pos == wordcraft_doc::section::NotePos::SectEnd
}

/// `layout.sectionStart`'s name for a value.
pub(super) fn page_section_start_value(v: wordcraft_doc::section::SectionStart) -> &'static str {
    use wordcraft_doc::section::SectionStart;
    match v {
        SectionStart::NextPage => "nextPage",
        SectionStart::Continuous => "continuous",
        SectionStart::EvenPage => "evenPage",
        SectionStart::OddPage => "oddPage",
        SectionStart::NextColumn => "nextColumn",
    }
}

/// The printer trays Page Setup's Paper source lists offer, by the DEVMODE `dmDefaultSource`
/// code DOCX `w:paperSrc` stores (ECMA-376 Part 1 §17.6.9). None is the default tray.
const PAPER_TRAYS: [(Option<u16>, &str); 12] = [
    (None, "Default tray"),
    (Some(1), "Upper tray"),
    (Some(2), "Lower tray"),
    (Some(3), "Middle tray"),
    (Some(4), "Manual feed"),
    (Some(5), "Envelope"),
    (Some(6), "Envelope manual feed"),
    (Some(7), "Automatically select"),
    (Some(8), "Tractor feed"),
    (Some(11), "Large capacity"),
    (Some(14), "Cassette"),
    (Some(15), "Form source"),
];

/// The name a Paper source list shows for `tray`: its entry, or "Tray N" for a code the list
/// doesn't know (the document keeps it).
fn paper_tray_name(tray: Option<u16>) -> String {
    match PAPER_TRAYS.iter().find(|(code, _)| *code == tray) {
        Some((_, name)) => tl!(name).to_string(),
        None => format!("{} {}", tl!("Tray"), tray.unwrap_or_default()),
    }
}

/// Page Setup's Paper source group: the tray for the section's first page and for its other
/// pages (`layout.paperSource`).
pub(super) fn page_paper_source_group(ui: &mut Ui, first: &mut Option<u16>, other: &mut Option<u16>) {
    ui.label(egui::RichText::new(tl!("Paper source")).font(semibold(12.5)));
    for (id, label, tray) in [("ps_tray_first", "First page:", first), ("ps_tray_other", "Other pages:", other)] {
        ui.horizontal(|ui| {
            let label = ui.label(tl!(label));
            let shown = paper_tray_name(*tray);
            let combo = craft_ui::ComboBox::from_id_salt(id).width(180.0).height(400.0).selected_text(shown).show_ui(ui, |ui| {
                for (code, name) in PAPER_TRAYS {
                    if ui.selectable_label(*tray == code, tl!(name)).clicked() {
                        *tray = code;
                    }
                }
            });
            combo.response.labelled_by(label.id);
        });
    }
}

/// `layout.verticalAlign`'s name for a value.
pub(super) fn page_valign_value(v: wordcraft_doc::section::PageVAlign) -> &'static str {
    use wordcraft_doc::section::PageVAlign;
    match v {
        PageVAlign::Top => "top",
        PageVAlign::Center => "center",
        PageVAlign::Justify => "justify",
        PageVAlign::Bottom => "bottom",
    }
}
