//! A paragraph kept with the next (`keepNext`) before a table, and tables at the foot of a page
//! before Word 2013 layout (compatibility mode 12 and 14), from storytold/wordcraft#3833.

use super::*;

/// The page holding body paragraph `block`.
fn page_of_para(l: &DocLayout, block: usize) -> usize {
    l.pages
        .iter()
        .position(|p| p.items.iter().any(|it| matches!(it, Placed::Lines { story: StoryRef::Body, path, .. } if *path == Path::top(block))))
        .unwrap()
}

/// Lines of the text in the table's second row (index 1) on page `pi`.
fn second_row_lines(l: &DocLayout, pi: usize) -> usize {
    l.pages.get(pi).map_or(0, |p| {
        p.items
            .iter()
            .filter_map(|it| match it {
                Placed::Lines { path, l0, l1, .. } if path.0.len() > 1 && path.0.get(1) == Some(&1) => Some(l1 - l0),
                _ => None,
            })
            .sum()
    })
}

/// A two-row table whose first row repeats as a header and whose second row runs on for many
/// lines.
fn header_table() -> Table {
    let mut t = Table::new(2, 1, 468.0);
    t.rows[0].props.header = true;
    t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Header", Default::default()))];
    t.rows[1].cells[0].blocks =
        vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(&"first row words go on and on ".repeat(60), Default::default()))];
    t
}

/// A caption kept with a table goes over with the table when the table's repeated header row and
/// the start of its first row don't fit under it, as in Word, instead of staying alone at the foot
/// of the page. The first row need not fit whole: the caption stays where the row splits under it
/// with two lines. Swept over the filler lines above, so the caption lands at every offset from
/// the foot of the page.
#[test]
fn a_caption_kept_with_a_table_goes_over_with_the_start_of_its_first_row() {
    let mut split_under_it = false;
    for fill in 20..40 {
        let mut d = Document::from_text(&format!("{}Caption", "filler\n".repeat(fill)));
        // No space after: what a kept paragraph's space after adds is not this test's.
        d.format_paragraphs(&Pos::body(fill, 0), &Pos::body(fill, 0), &|p| {
            p.keep_next = Some(true);
            p.space_after = Some(0.0);
        })
        .unwrap();
        d.insert_block(StoryRef::Body, &Path::top(fill + 1), wordcraft_doc::Block::Table(header_table())).unwrap();
        let l = lay(&d);
        let page = page_of_para(&l, fill);
        let here = second_row_lines(&l, page);
        assert!(here >= 2, "{fill} filler lines: the caption's page {} holds {here} lines of the first row", page + 1);
        split_under_it |= second_row_lines(&l, page + 1) > 0;
    }
    assert!(split_under_it, "the caption never stays above a first row that splits");
}

/// Looking ahead at a table for keep with next lays it out once more: the list items in its cells
/// are still counted once, where the table is placed.
#[test]
fn list_items_in_a_table_after_a_kept_caption_are_counted_once() {
    let mut d = Document::from_text("Caption");
    d.format_paragraphs(&Pos::body(0, 0), &Pos::body(0, 0), &|p| p.keep_next = Some(true)).unwrap();
    let items = numbered(&mut d, &["first item", "second item"], ParaProps::default());
    let mut t = Table::new(1, 1, 468.0);
    t.rows[0].cells[0].blocks = items.into_iter().map(wordcraft_doc::para_block).collect();
    d.insert_block(StoryRef::Body, &Path::top(1), wordcraft_doc::Block::Table(t)).unwrap();
    assert_eq!(labels(&lay(&d)), ["1.", "2."]);
}

/// A double-spaced caption kept with a table fits by itself where its text does, its last line's
/// leading running into the bottom margin, and so it goes over with the table that doesn't fit
/// under it. Measured in Word for Mac (12 pt text, double spacing, the caption's top 0, 4 and 8 pt
/// below the foot of 52 exactly 12 pt lines): not kept, the caption stays at the foot of page 1;
/// kept, it starts page 2 with the table.
#[test]
fn a_kept_caption_whose_leading_runs_into_the_bottom_margin_goes_with_the_table() {
    use wordcraft_doc::props::LineSpacing;
    let fill = 52;
    for push in [0.0f32, 4.0, 8.0] {
        for keep in [false, true] {
            let mut d = Document::from_text(&format!("{}Caption", "filler\n".repeat(fill)));
            let styles = Arc::make_mut(&mut d.styles);
            styles.default_chr.font = Some(WRAP_TEST_FONT.into());
            styles.default_chr.size = Some(12.0);
            for i in 0..=fill {
                let p = d.para_mut(StoryRef::Body, &Path::top(i)).unwrap();
                p.props.line_spacing = Some(if i < fill { LineSpacing::Exactly(12.0) } else { LineSpacing::Multiple(2.0) });
                p.props.space_before = Some(if i < fill { 0.0 } else { push });
                p.props.space_after = Some(0.0);
                p.props.keep_next = Some(i == fill && keep);
            }
            let mut t = Table::new(3, 1, 468.0);
            t.rows[0].props.cant_split = true;
            for row in &mut t.rows {
                row.cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("row", Default::default()))];
            }
            d.insert_block(StoryRef::Body, &Path::top(fill + 1), wordcraft_doc::Block::Table(t)).unwrap();
            let caption = page_of_para(&lay(&d), fill);
            assert_eq!(caption, usize::from(keep), "{push} pt before the caption, kept with the table: {keep}");
        }
    }
}

/// Before Word 2013 layout (compatibility mode 15, measured in Word for Mac in modes 12 and 14) a
/// row split across pages divides its cells' text at any line, the repeated header row may stay
/// alone at the foot of a page, and a caption kept with the table keeps with the header row only.
/// The caption's space before grows a point at a time under lines exactly 12 pt high, so it lands
/// at every offset from the foot of the page, whatever the font's metrics.
#[test]
fn before_word_2013_layout_a_kept_caption_goes_with_the_header_row_only() {
    let (mut one_line, mut header_alone) = (false, false);
    // 44 lines end 120 pt above the bottom margin.
    let fill = 44;
    for push in 0..120 {
        let mut d = Document::from_text(&format!("{}Caption", "filler\n".repeat(fill)));
        d.settings.compat_mode = wordcraft_doc::LEGACY_COMPAT_MODE;
        d.format_paragraphs(&Pos::body(0, 0), &Pos::body(fill - 1, 0), &|p| {
            p.line_spacing = Some(wordcraft_doc::props::LineSpacing::Exactly(12.0));
            p.space_before = Some(0.0);
            p.space_after = Some(0.0);
        })
        .unwrap();
        // (No space after the caption: the table starts right under it.)
        d.format_paragraphs(&Pos::body(fill, 0), &Pos::body(fill, 0), &|p| {
            p.keep_next = Some(true);
            p.space_before = Some(push as f32);
            p.space_after = Some(0.0);
        })
        .unwrap();
        d.insert_block(StoryRef::Body, &Path::top(fill + 1), wordcraft_doc::Block::Table(header_table())).unwrap();
        let l = lay(&d);
        let pi = page_of_para(&l, fill);
        let page = &l.pages[pi];
        let rows: Vec<usize> = page.items.iter().filter_map(|it| if let Placed::Cell { row, .. } = it { Some(*row) } else { None }).collect();
        let lines = second_row_lines(&l, pi);
        assert!(rows.contains(&0), "{push} pt before the caption: the caption is alone on its page");
        one_line |= lines == 1;
        header_alone |= !rows.contains(&1);
    }
    assert!(one_line && header_alone, "one line of the first row: {one_line}, the header row alone: {header_alone}");
}

/// A first row that can't split starts under a kept caption only where it fits with the border
/// below it, as placing it needs: otherwise the caption goes over with it instead of staying
/// alone at the foot of the page. Swept over the caption's space before in 1 pt steps, so the
/// room left lands between the row's height and its height with the border.
#[test]
fn a_caption_kept_with_an_unsplittable_row_counts_the_border_below_it() {
    for fill in 20..34 {
        for push in 0..24 {
            let mut d = ruled_table(fill, 3, 6.0);
            let Some(wordcraft_doc::Block::Table(t)) = d.body.get_mut(fill).map(std::sync::Arc::make_mut) else { panic!("no table") };
            t.rows[0].props.cant_split = true;
            let mut caption = wordcraft_doc::Paragraph::with_text("Caption", Default::default());
            caption.props.keep_next = Some(true);
            caption.props.space_before = Some(push as f32);
            // No space after: what a kept paragraph's space after adds is not this test's.
            caption.props.space_after = Some(0.0);
            d.insert_block(StoryRef::Body, &Path::top(fill), wordcraft_doc::Block::Para(caption)).unwrap();
            let l = lay(&d);
            let page_of = |hit: &dyn Fn(&Placed) -> bool| l.pages.iter().position(|p| p.items.iter().any(hit)).unwrap();
            let caption = page_of(&|it| matches!(it, Placed::Lines { story: StoryRef::Body, path, .. } if *path == Path::top(fill)));
            let row = page_of(&|it| matches!(it, Placed::Cell { row: 0, .. }));
            assert_eq!(caption, row, "{fill} filler lines, {push} pt before the caption: the caption stays on page {} alone", caption + 1);
        }
    }
}
