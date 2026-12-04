//! Format crates registered with the I/O dispatcher.

use wordcraft_doc::Document;

/// Open a format other than plain text / JSON; files that give no page size (Markdown, HTML)
/// start on `page`.
pub fn open(ext: &str, bytes: &[u8], page: &wordcraft_doc::SectionProps) -> Option<Result<Document, String>> {
    match ext {
        "docx" | "docm" | "dotx" | "dotm" => Some(crate::io::read_docx(bytes, None).map_err(|e| e.to_string())),
        "doc" | "dot" => Some(wordcraft_docbin::read(bytes).map_err(|e| e.to_string())),
        // Word XML Document (Flat OPC) or Word 2003 XML, told apart by the root element.
        "xml" => Some(wordcraft_docx::read_xml(bytes).map_err(|e| e.to_string())),
        // HTML, Markdown…: pictures fit the text width (see `io::fit_pictures`). An
        // OpenDocument file says how big they are, and one wider than the text is meant to be;
        // changing it would take its paragraph off being written as read. Its reader fits those
        // that state no size. An RTF picture keeps its own size too: Word lays a 436 pt
        // `\picwgoal` picture out 436 pt wide on a 432 pt column (the RTF reader already caps a
        // picture with no goal size at the page's usual text width).
        other => wordcraft_formats::import_on(other, bytes, page).map(|r| {
            r.map(|mut doc| {
                if !matches!(other, "odt" | "ott" | "fodt" | "rtf") {
                    crate::io::fit_pictures(&mut doc);
                }
                draw_charts(&mut doc);
                doc
            })
        }),
    }
}

/// Draw the charts a reader left undrawn (ODT charts come as their chart model alone): in the
/// document's theme colours, at their size.
fn draw_charts(doc: &mut Document) {
    use wordcraft_doc::para::InlineObject;
    /// Groups nest at most this deep here (the readers flatten deeper ones).
    const DEPTH: usize = 16;
    fn undrawn(o: &InlineObject, depth: usize) -> bool {
        match o {
            InlineObject::Graphic { graphic, .. } => graphic.chart.is_some() && graphic.items.is_empty(),
            InlineObject::Group { children, .. } if depth < DEPTH => children.iter().any(|c| undrawn(&c.obj, depth + 1)),
            _ => false,
        }
    }
    fn draw(o: &mut InlineObject, theme: &[wordcraft_doc::Rgb], depth: usize) {
        match o {
            InlineObject::Group { children, .. } if depth < DEPTH => children.iter_mut().for_each(|c| draw(&mut c.obj, theme, depth + 1)),
            o if undrawn(o, depth) => crate::cmd::chart::redraw(o, theme),
            _ => {}
        }
    }
    let theme = doc.settings.theme_colors.clone();
    // (Drawing them doesn't change the document: markup kept as read for them still is.)
    doc.fill_objects(&|o| undrawn(o, 0), &mut |o| draw(o, &theme, 0));
}

/// Save to a format other than plain text / JSON.
pub fn save(ext: &str, doc: &Document, opts: &crate::io::ExportOptions) -> Option<Result<Vec<u8>, String>> {
    // .docx/.docm/.dotx/.dotm: the extension picks the package flavour Word expects.
    if let Some(flavor) = wordcraft_docx::Flavor::from_ext(ext) {
        let fonts = crate::font_embed::fonts_to_embed(doc);
        return Some(wordcraft_docx::write_as_with_fonts(doc, flavor, &fonts).map_err(|e| e.to_string()));
    }
    match ext {
        "xml" if opts.word2003 => Some(wordcraft_docx::write_wordml2003(doc).map_err(|e| e.to_string())),
        "xml" => Some(wordcraft_docx::write_flat(doc).map_err(|e| e.to_string())),
        "png" => Some(render_png(doc, 0, 2.0, opts)),
        "pdf" => {
            // Output shows the fields Word fills in as it prints (see `output_fields`).
            let out = crate::cmd::references::output_fields_in(doc, opts.output.as_ref(), crate::strict::pdf_hides_deleted(opts));
            let doc = pdf_document(out.as_ref().unwrap_or(doc));
            Some(crate::strict::export_pdf(&doc, opts))
        }
        other => wordcraft_formats::export_with(other, doc, &wordcraft_formats::ExportOptions { comments: opts.markup && opts.comments }),
    }
}

/// A UTC date and time (a `Z` or an offset) as Word writes `w:date`: the wall-clock time in the
/// zone `zone` gives for an instant (seconds east of UTC), with a `Z` Word writes but doesn't
/// mean. Word read the UTC dates WordCraft wrote as local time, shifted by the user's offset from
/// UTC (#6851). None for anything else (no zone or no time of day, before 1970, unreadable).
pub(crate) fn word_date(date: &str, zone: impl Fn(u64) -> i64) -> Option<String> {
    let utc = u64::try_from(chrono::DateTime::parse_from_rfc3339(date.trim()).ok()?.timestamp()).ok()?;
    Some(crate::cmd::iso_from_unix_secs(utc.checked_add_signed(zone(utc))?))
}

/// How a page image is drawn: the printed page, headers and footers at full strength, tracked
/// changes marked as Track Changes Options mark them. One place for `file.exportPng`,
/// `file.strictReport`'s page check and a downloaded page image.
pub(crate) fn page_image_options(opts: &crate::io::ExportOptions) -> wordcraft_render::RenderOptions {
    let mut ro = wordcraft_render::RenderOptions { display: crate::strict::png_display(), ..Default::default() };
    ro.display.revisions = opts.revisions.clone();
    ro
}

/// Render page `page` as PNG at `scale` px/pt. With Print Markup's comments the page has its
/// markup area with the comments in balloons (page images always show tracked changes).
pub fn render_png(doc: &Document, page: usize, scale: f32, opts: &crate::io::ExportOptions) -> Result<Vec<u8>, String> {
    let lo = wordcraft_layout::LayoutOptions {
        comment_balloons: opts.markup && opts.comments,
        hide_marked: opts.revisions.hidden_deletions(),
        numeral: opts.numeral,
        font_substitutes: opts.font_substitutes.clone(),
        output_page_refs: true,
        bookmark_error: crate::locale::bookmark_error(),
        ..Default::default()
    };
    let out = crate::cmd::references::output_fields_in(doc, opts.output.as_ref(), lo.hides_deleted(wordcraft_doc::StoryRef::Body));
    let doc = out.as_ref().unwrap_or(doc);
    let l = wordcraft_layout::layout(doc, &mut wordcraft_layout::LayoutCache::new(), &lo);
    let p = l.pages.get(page).ok_or_else(|| format!("no page {}", page + 1))?;
    if opts.strict {
        let display = page_image_options(opts).display;
        let report = crate::strict::strict_report(doc, &l, &display, Some(page..=page), wordcraft_layout::StrictOutput::Png);
        if !report.passed() {
            return Err(report.refusal());
        }
    }
    let img = wordcraft_render::render_page(doc, p, scale, &page_image_options(opts));
    Ok(img.to_png())
}

/// Supply an absent or unreadable PDF creation date without changing the document or advancing
/// its revision. This covers direct exports and web downloads, which do not pass through
/// `stamp_save`.
///
/// Unreadable, not only absent: the DOCX reader takes `core.created` as it finds it, so a file can
/// arrive carrying something like `not-a-date`. The PDF writer cannot put that in a document and
/// falls back to the clock, which is the one thing a pinned date is meant to stop -- so the
/// question asked here is the writer's own (`reads_as_date`), not whether the string is empty.
pub(crate) fn pdf_document(doc: &Document) -> std::borrow::Cow<'_, Document> {
    let mut output = std::borrow::Cow::Borrowed(doc);
    if !wordcraft_pdf::reads_as_date(&doc.core.created) {
        output.to_mut().core.created = crate::cmd::saved_iso();
    }
    output
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// New York in 2026: daylight saving time from 8 March 07:00 UTC to 1 November 06:00 UTC.
    pub(crate) fn new_york(t: u64) -> i64 {
        if (1_772_953_200..1_793_512_800).contains(&t) { -4 * 3600 } else { -5 * 3600 }
    }

    /// Word dates `w:date` in local wall-clock time with a `Z`; the change keeps UTC (#6851).
    #[test]
    fn word_dates_tracked_changes_in_local_time() {
        let plus8 = |_| 8 * 3600;
        // The issue's edit: 08:33:24 UTC at UTC+8, which Word showed as 8:33 AM.
        assert_eq!(word_date("2026-11-16T08:33:24Z", plus8).as_deref(), Some("2026-11-16T16:33:24Z"));
        // A date naming its offset is that instant, whatever the zone.
        assert_eq!(word_date("2026-11-16T16:33:24+08:00", plus8).as_deref(), Some("2026-11-16T16:33:24Z"));
        // West of UTC, the date can go back a day.
        assert_eq!(word_date("2026-01-01T03:00:00Z", new_york).as_deref(), Some("2025-12-31T22:00:00Z"));

        // The repeated hour: 05:30 and 06:30 UTC are both 01:30 in New York; `dateUtc` keeps them
        // apart. Either side of a change of offset takes the offset at that instant.
        assert_eq!(word_date("2026-11-01T05:30:00Z", new_york).as_deref(), Some("2026-11-01T01:30:00Z"));
        assert_eq!(word_date("2026-11-01T06:30:00Z", new_york).as_deref(), Some("2026-11-01T01:30:00Z"));
        assert_eq!(word_date("2026-11-01T04:30:00Z", new_york).as_deref(), Some("2026-11-01T00:30:00Z"));
        assert_eq!(word_date("2026-11-01T07:30:00Z", new_york).as_deref(), Some("2026-11-01T02:30:00Z"));
        assert_eq!(word_date("2026-03-08T06:30:00Z", new_york).as_deref(), Some("2026-03-08T01:30:00Z"));
        assert_eq!(word_date("2026-03-08T07:30:00Z", new_york).as_deref(), Some("2026-03-08T03:30:00Z"));

        // Anything else is left as it is: no zone, no time of day, before 1970, not a date.
        for date in ["", "2026-11-16T08:33:24", "2026-11-16", "1969-12-31T23:00:00Z", "yesterday", "2026-13-01T00:00:00Z"] {
            assert_eq!(word_date(date, plus8), None, "{date:?}");
        }
        // A hostile zone or a far date doesn't overflow.
        for zone in [i64::MAX, i64::MIN] {
            let _ = word_date("2026-11-16T08:33:24Z", |_| zone);
        }
        assert!(word_date("9999-12-31T23:59:59Z", plus8).is_some());
    }
}
