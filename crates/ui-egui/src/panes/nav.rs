use super::{Counters, Document, LevelSuffix, NumFormat, Path, Pos, StoryRef, Stroke, Tokens, Ui, WordApp, json, regular, semibold, vec2};

/// Draws the Navigation pane: search box and tabs, page list, find results and heading outline.
pub(super) fn nav(app: &mut WordApp, ui: &mut Ui) {
    let qid = app.window_id("nav_query");
    let mut q = ui.data(|d| d.get_temp::<String>(qid)).unwrap_or_default();
    // Ctrl+F with text selected searches for it, as Word does (a selection within one line).
    let focus = std::mem::take(&mut app.nav_search_focus);
    let picked = focus.then(|| app.session.selected_text()).filter(|t| !t.is_empty() && !t.contains(['\n', '\r']) && t.chars().count() <= 255);
    if let Some(t) = &picked {
        q = t.clone();
    }
    let mut out = egui::TextEdit::singleline(&mut q).hint_text(tl!("Search document")).desired_width(f32::INFINITY).show(ui);
    let r = out.response.clone();
    if focus {
        // Focused with its text selected, so typing replaces it.
        r.request_focus();
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(q.chars().count()));
        out.state.cursor.set_char_range(Some(all));
        out.state.store(ui.ctx(), r.id);
    }
    if r.changed() || picked.is_some() {
        app.ui.nav_tab = "results".into();
        ui.data_mut(|d| d.insert_temp(qid, q.clone()));
        if !q.is_empty() {
            let before = app.session.sel.clone();
            let _ = app.session.run("edit.find", &json!({"text": q}));
            if app.session.sel != before {
                crate::mini_toolbar::put_away(app);
            }
        } else {
            app.session.find.results.clear();
            app.session.find.results_revision = None;
        }
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (k, l) in [("headings", "Headings"), ("pages", "Pages"), ("results", "Results")] {
            if ui.selectable_label(app.ui.nav_tab == k, tl!(l)).clicked() {
                app.ui.nav_tab = k.into();
            }
        }
    });
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| match app.ui.nav_tab.as_str() {
        "pages" => page_thumbnails(app, ui),
        "results" => {
            let results = app.session.find_results().to_vec();
            ui.label(egui::RichText::new(format!("{} results", results.len())).small().weak());
            let story = results.first().map_or(StoryRef::Body, |(a, _)| a.story);
            let fields = wordcraft_engine::cmd::fields::FieldShow::of(&app.session, story);
            for (a, b) in results.iter().take(500) {
                let Some(p) = app.session.doc.para_at(a) else { continue };
                let from = p.clamp(a.off.saturating_sub(30));
                let to = p.clamp((b.off + 40).min(p.len()));
                let (pre, hit, post) = (snippet_text(p, (from, a.off), &fields), snippet_text(p, (a.off, b.off), &fields), snippet_text(p, (b.off, to), &fields));
                let mut job = egui::text::LayoutJob::default();
                let fmt = |c| egui::TextFormat { font_id: regular(12.0), color: c, ..Default::default() };
                job.append(&pre, 0.0, fmt(ui.visuals().text_color()));
                // The match is marked the way Find marks it on the page, per theme (#656).
                let mark = Tokens::get(ui.ctx()).find_highlight;
                job.append(&hit, 0.0, egui::TextFormat { font_id: semibold(12.0), background: mark, color: ui.visuals().text_color(), ..Default::default() });
                job.append(&post, 0.0, fmt(ui.visuals().text_color()));
                job.wrap.max_width = ui.available_width();
                if ui.add(egui::Button::new(job).frame(false)).clicked() {
                    let _ = app.run("select.range", json!({"anchor": a, "focus": b}));
                    crate::mini_toolbar::put_away(app);
                }
                ui.separator();
            }
        }
        _ => {
            let caret = app.session.sel.focus.clone();
            let items = nav_headings(&app.session.doc);
            let current = items.iter().rposition(|(path, ..)| *path <= caret.path);
            if items.is_empty() {
                ui.label(egui::RichText::new(tl!("Create an interactive outline of your document.\n\nIt's a great way to keep track of where you are or quickly move your content around.\n\nTo get started, go to the Home tab and apply Heading styles to the headings in your document.")).weak());
            }
            // A heading has children when the next heading is a deeper level (#1997).
            let has_children: Vec<bool> = items.iter().enumerate().map(|(i, (_, lv, _))| items.get(i + 1).is_some_and(|n| n.1 > *lv)).collect();
            let collapsed_flags: Vec<bool> = items.iter().enumerate().map(|(i, (p, _, _))| has_children[i] && app.ui.nav_collapsed.contains(p)).collect();
            let levels: Vec<u8> = items.iter().map(|(_, lv, _)| *lv).collect();
            let visible = visible_headings(&levels, &collapsed_flags);
            let parents: Vec<Path> = items.iter().zip(&has_children).filter(|(_, c)| **c).map(|((p, ..), _)| p.clone()).collect();
            for (i, (path, lv, txt)) in items.into_iter().enumerate() {
                if !visible[i] {
                    continue;
                }
                let collapsed = collapsed_flags[i];
                let (toggle, r) = nav_heading(ui, lv, &txt, current == Some(i), has_children[i].then_some(collapsed));
                // Right-click, as in Word's Navigation pane (#3573).
                r.context_menu(|ui| heading_menu(app, ui, &path, &parents));
                if toggle {
                    if !app.ui.nav_collapsed.remove(&path) {
                        app.ui.nav_collapsed.insert(path);
                    }
                } else if r.clicked() {
                    let _ = app.run("caret.set", json!({"pos": Pos { story: StoryRef::Body, path, off: 0 }}));
                    // Align the chosen heading's page immediately against this pane, rather
                    // than the indeterminate minimum movement from scroll_to_rect.
                    app.canvas.nav_to_caret = true;
                    app.canvas.scroll_to_caret = false;
                    app.canvas.want_focus = true;
                }
            }
        }
    });
}

/// Paragraph `p`'s text from byte `a` to `b` as a one-line Results snippet, as plain text reads
/// it: a field shows the text Find matched (#5552), another inline object the text it
/// contributes (an equation its linear form, a ruby its base), and an object with no text (a
/// picture, found by `^g`) a blank, so it still separates its neighbours and its hit stays marked.
/// Every control character (line, page and column breaks, tabs) becomes a space, so none reaches
/// the font as a box and the row never splits.
pub(crate) fn snippet_text(p: &wordcraft_doc::Paragraph, (a, b): (usize, usize), fields: &wordcraft_engine::cmd::fields::FieldShow) -> String {
    use wordcraft_doc::InlineObject;
    use wordcraft_doc::para::OBJ;
    let Some(t) = p.text.get(a..b) else { return String::new() };
    let mut out = String::with_capacity(t.len());
    let push = |out: &mut String, s: &str| out.extend(s.chars().map(|c| if c.is_control() { ' ' } else { c }));
    if !t.contains(OBJ) {
        push(&mut out, t);
        return out;
    }
    let mut at = a;
    for (off, o) in p.objects_with_offsets().skip_while(|(off, _)| *off < a).take_while(|(off, _)| *off < b) {
        push(&mut out, p.text.get(at..off).unwrap_or(""));
        let text = match o {
            InlineObject::Field { .. } => fields.text(o).unwrap_or_default(),
            _ => o.plain_text().to_string(),
        };
        push(&mut out, if text.is_empty() { " " } else { &text });
        at = off + OBJ.len_utf8();
    }
    push(&mut out, p.text.get(at..b).unwrap_or(""));
    out
}

/// Thumbnails kept for pages this many either side of those in the Pages tab's view.
pub(super) const THUMBNAILS_KEPT: usize = 8;

/// The Pages tab: a picture of each page, as Word's Pages and Thumbnails show; a click goes to
/// the page, and the page with the caret is outlined. Only thumbnails scrolled into view are
/// drawn, two a frame at most ([`crate::canvas::page_thumbnail`]).
fn page_thumbnails(app: &mut WordApp, ui: &mut egui::Ui) {
    let layout = app.session.layout();
    let mut shown: Option<(usize, usize)> = None;
    let width = (ui.available_width() - 32.0).clamp(60.0, 220.0);
    let mut budget = 2;
    for (i, page) in layout.pages.iter().enumerate() {
        let label = crate::i18n::fmt(tl!("Page {page}"), &[("page", &page.number.to_string())]);
        let current = app.session.page_hint == i;
        let size = egui::vec2(width, width * page.h / page.w.max(1.0));
        ui.vertical_centered(|ui| {
            let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
            if ui.is_rect_visible(rect) {
                shown = Some(shown.map_or((i, i), |(first, _)| (first, i)));
                let painter = ui.painter();
                match crate::canvas::page_thumbnail(app, ui.ctx(), &layout, i, width, &mut budget) {
                    Some(tex) => {
                        painter.image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    }
                    None => {
                        painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
                    }
                }
                let stroke = if current || r.hovered() {
                    egui::Stroke::new(if current { 2.5 } else { 1.5 }, ui.visuals().selection.stroke.color)
                } else {
                    egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
                };
                painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Outside);
            }
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, current, &label));
            if r.clicked() {
                let _ = app.run("edit.goto", json!({"page": i + 1}));
            }
            ui.label(egui::RichText::new(page.number.to_string()).small().weak());
        });
        ui.add_space(6.0);
    }
    // Only the thumbnails near the pane's view stay: scrolling through a long document would
    // otherwise keep a picture of every page it passed.
    let keep = shown.map_or(0..0, |(first, last)| first.saturating_sub(THUMBNAILS_KEPT)..last.saturating_add(THUMBNAILS_KEPT + 1));
    crate::canvas::keep_thumbnails(app, keep);
    // Thumbnails left out of date wait for the next frame.
    if budget == 0 {
        ui.ctx().request_repaint();
    }
}

/// A heading's right-click menu: Delete removes the heading with everything under it
/// (`outline.deleteSubtree`), and Expand All / Collapse All open or fold every heading that has
/// headings under it. A heading inside a table has no subtree to delete.
fn heading_menu(app: &mut WordApp, ui: &mut Ui, path: &Path, parents: &[Path]) {
    ui.set_min_width(180.0);
    let block = (path.0.len() == 1).then(|| path.0.first().copied()).flatten();
    let deletable = block.is_some() && crate::widgets::enabled(app, "outline.deleteSubtree");
    if ui.add_enabled(deletable, crate::rtl::menu_item(ui, tl!("Delete"), "", 0.0)).clicked() {
        if let Some(b) = block {
            let len = app.session.doc.body.len();
            if app.run("outline.deleteSubtree", json!({"block": b})).is_ok() {
                let removed = len.saturating_sub(app.session.doc.body.len());
                shift_collapsed(&mut app.ui.nav_collapsed, b, removed);
            }
        }
        ui.close();
    }
    ui.separator();
    if ui.add_enabled(!app.ui.nav_collapsed.is_empty(), crate::rtl::menu_item(ui, tl!("Expand All"), "", 0.0)).clicked() {
        app.ui.nav_collapsed.clear();
        ui.close();
    }
    if ui.add_enabled(parents.iter().any(|p| !app.ui.nav_collapsed.contains(p)), crate::rtl::menu_item(ui, tl!("Collapse All"), "", 0.0)).clicked() {
        app.ui.nav_collapsed.extend(parents.iter().cloned());
        ui.close();
    }
}

/// Collapsed headings are kept by where they are, so after a deletion took out `removed` body
/// blocks from block `start` on, the ones taken out are forgotten and the ones after move up.
pub(super) fn shift_collapsed(collapsed: &mut std::collections::HashSet<Path>, start: u32, removed: usize) {
    let Ok(removed) = u32::try_from(removed) else {
        collapsed.clear();
        return;
    };
    if removed == 0 {
        return;
    }
    let end = start.saturating_add(removed);
    *collapsed = std::mem::take(collapsed)
        .into_iter()
        .filter_map(|mut p| {
            let first = p.0.first_mut()?;
            if *first >= end {
                *first -= removed;
            } else if *first >= start {
                return None;
            }
            Some(p)
        })
        .collect();
}

/// Which headings the pane shows: those under a collapsed heading (every following heading
/// of a deeper level) are hidden (#1997).
pub(super) fn visible_headings(levels: &[u8], collapsed: &[bool]) -> Vec<bool> {
    let mut hide_below: Option<u8> = None;
    levels
        .iter()
        .zip(collapsed)
        .map(|(&lv, &c)| {
            if hide_below.is_some_and(|h| lv > h) {
                return false;
            }
            hide_below = c.then_some(lv);
            true
        })
        .collect()
}

/// The body's headings (paragraphs with an outline level) in document order, as (path, level,
/// text). A numbered heading starts with the number it shows (`2.1 Method`), as in Word.
pub(super) fn nav_headings(doc: &Document) -> Vec<(Path, u8, String)> {
    // Every numbered paragraph advances the list counters, headings or not.
    let mut counters = Counters::default();
    let mut items = Vec::new();
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        let rp = doc.styles.resolve_para(&p.props);
        let number = p
            .props
            .numbering
            .or(rp.numbering)
            .filter(|n| n.num != 0)
            .and_then(|n| counters.next_label(&doc.numbering, n.num, n.level))
            .filter(|(label, def)| !label.is_empty() && !matches!(def.format, NumFormat::Bullet | NumFormat::None));
        if let Some(lv) = rp.outline_level {
            let txt = p.plain_text().trim().to_string();
            if txt.is_empty() || rp.style.starts_with("TOC") {
                continue;
            }
            let txt = match number {
                Some((label, def)) if def.suffix == LevelSuffix::Nothing => format!("{label}{txt}"),
                Some((label, _)) => format!("{label} {txt}"),
                None => txt,
            };
            items.push((path, lv, txt));
        }
    }
    items
}

/// Constrain each heading to the available pane width so long document text cannot
/// enlarge the panel. A heading too long for the width wraps onto further lines — a word
/// wider than the pane is broken too — and the row grows with it, so the label reads whole
/// instead of ending in an ellipsis (#3015).
pub(super) fn nav_heading(ui: &mut Ui, level: u8, text: &str, selected: bool, collapsed: Option<bool>) -> (bool, egui::Response) {
    ui.horizontal(|ui| {
        ui.add_space(level as f32 * 14.0);
        // The triangle is drawn in code; headings without children keep an empty slot so text aligns.
        let mut toggled = false;
        let (rect, tri) = ui.allocate_exact_size(vec2(14.0, ui.spacing().interact_size.y), egui::Sense::click());
        if let Some(c) = collapsed {
            let ctr = rect.center();
            let col = ui.visuals().text_color();
            let pts = if c {
                vec![ctr + vec2(-2.5, -4.0), ctr + vec2(-2.5, 4.0), ctr + vec2(3.0, 0.0)]
            } else {
                vec![ctr + vec2(-4.0, -2.5), ctr + vec2(4.0, -2.5), ctr + vec2(0.0, 3.0)]
            };
            ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
            toggled = tri.clicked();
        }
        let label = egui::RichText::new(text).font(if level == 0 { semibold(12.5) } else { regular(12.5) });
        let width = ui.available_width();
        let r = ui.add(
            // The trailing grow atom takes the spare width, so the text starts flush left
            // under its parent instead of centred, as in Word (#1199). A minimum height
            // keeps short headings on one row; a wrapped one becomes as tall as it needs.
            egui::Button::selectable(selected, (label, egui::Atom::grow())).wrap().min_size(vec2(width, ui.spacing().interact_size.y)),
        );
        (toggled, r)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use wordcraft_doc::{Document, InlineObject, Path, Pos, StoryRef};

    /// A Navigation result shows what Find matched in a field: a legacy drop-down's selected
    /// entry even when its cached result is empty, its code in braces while codes show, and a
    /// blank (not the object character, drawn as a box) for a field that shows no searchable
    /// text (a SET).
    #[test]
    fn a_result_shows_the_field_text_find_matched() {
        let mut d = Document::from_text("from  to");
        let form = r#"<w:ffData><w:name w:val="City"/><w:ddList><w:result w:val="1"/><w:listEntry w:val="Vienna"/><w:listEntry w:val="Graz"/></w:ddList></w:ffData>"#;
        let field = |instr: &str, result: &str, form: &str| InlineObject::Field {
            instr: instr.into(),
            result: result.into(),
            locked: false,
            dirty: false,
            code: false,
            form: form.into(),
            code_paras: None,
        };
        d.insert_object(&Pos::body(0, 8), field("SET Code \"COD\"", "COD", ""), &Default::default()).unwrap();
        d.insert_object(&Pos::body(0, 5), field("FORMDROPDOWN", "", form), &Default::default()).unwrap();
        let mut s = wordcraft_engine::Session::new(d);
        let read = |s: &wordcraft_engine::Session| {
            let fields = wordcraft_engine::cmd::fields::FieldShow::of(s, StoryRef::Body);
            let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
            super::snippet_text(p, (0, p.text.len()), &fields)
        };
        assert_eq!(read(&s), "from Graz to ");
        s.view.field_codes = true;
        assert_eq!(read(&s), "from { FORMDROPDOWN } to{ SET Code \"COD\" }");
    }

    /// Results snippets read as one line of plain text: breaks and tabs are spaces, an object
    /// shows its text, and a textless one (a picture) keeps a blank so a `^g` hit stays marked
    /// (storytold/wordcraft#4028).
    #[test]
    fn results_snippet_has_no_control_characters_or_line_breaks() {
        use wordcraft_doc::para::OBJ;
        use wordcraft_doc::{CharProps, Paragraph};
        let s = wordcraft_engine::Session::new(Document::from_text(""));
        let fields = wordcraft_engine::cmd::fields::FieldShow::of(&s, StoryRef::Body);
        let snip = |p: &Paragraph, a: usize, b: usize| super::snippet_text(p, (a, b), &fields);

        let p = Paragraph::with_text("one\ntwo\u{c}three\u{e}four\tfive", CharProps::default());
        assert_eq!(snip(&p, 0, p.len()), "one two three four five");
        assert_eq!(snip(&p, 4, 7), "two");
        assert_eq!(snip(&p, 0, 0), "", "an empty slice stays empty");

        let opaque = |text: &str| InlineObject::Opaque { format: "docx".into(), xml: String::new(), text: text.into() };
        let mut p = Paragraph::with_text("", CharProps::default());
        p.text = format!("a{OBJ}b{OBJ}c");
        p.objects = vec![opaque("X\nY"), opaque("Z")];
        let second = 1 + OBJ.len_utf8() + 1;
        assert_eq!(snip(&p, 0, p.len()), "aX YbZc");
        assert_eq!(snip(&p, 1, 1 + OBJ.len_utf8()), "X Y");
        assert_eq!(snip(&p, second, p.len()), "Zc", "the object counted is the one at the slice, not the paragraph's first");
        p.objects[0] = opaque("");
        assert_eq!(snip(&p, 1, 1 + OBJ.len_utf8()), " ", "a textless object keeps a blank for its highlight");
        assert_eq!(snip(&p, 0, p.len()), "a bZc");
        assert!(!snip(&p, 0, p.len()).chars().any(|c| c == OBJ || c.is_control()));

        let mut p = Paragraph::with_text("", CharProps::default());
        p.text = format!("x{OBJ}y");
        let field = InlineObject::Field {
            instr: "QUOTE".into(),
            result: "東京\u{b}".into(),
            locked: false,
            dirty: false,
            code: false,
            form: String::new(),
            code_paras: None,
        };
        p.objects = vec![field];
        assert_eq!(snip(&p, 0, p.len()), "x東京 y", "a field shows its result");
    }
}
