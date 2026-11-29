//! Tracked table structure changes: a row's or cell's insertion and deletion, a cell's vertical
//! merge or split (`w:cellMerge`) and a row's exceptions change (`w:tblPrExChange`) are listed,
//! and Accept or Reject resolves them (from storytold/wordcraft#5950).

use super::run;
use crate::Session;
use serde_json::json;
use std::sync::Arc;
use wordcraft_doc::props::{CellMergeChange, MergeState, PropChange, TableProps, VMerge};
use wordcraft_doc::{Block, CharProps, Document, Paragraph, Path, Pos, Revision, RevisionKind, StoryRef, Table};

fn rev(d: &mut Document, kind: RevisionKind, author: &str) -> u32 {
    d.revisions.push(Revision::new(kind, author, ""));
    (d.revisions.len() - 1) as u32
}

fn caret(path: Vec<u32>) -> crate::Selection {
    crate::Selection::caret(Pos { story: StoryRef::Body, path: Path(path), off: 0 })
}

fn table(s: &Session) -> &Table {
    s.doc.body.iter().find_map(|b| b.as_table()).expect("a table")
}

#[test]
fn row_and_cell_changes_are_listed_and_resolved_at_the_caret() {
    let mut d = Document::new();
    let fmt = rev(&mut d, RevisionKind::Format, "Alice");
    let del = rev(&mut d, RevisionKind::Delete, "Bob");
    let ins = rev(&mut d, RevisionKind::Insert, "Carol");
    let mut t = Table::new(2, 2, 200.0);
    t.rows[0].props.exceptions = Some(Box::new(TableProps {
        width: Some(180.0),
        fmt_change: Some(Box::new(PropChange { rev: fmt, old: TableProps { width: Some(120.0), ..Default::default() } })),
        ..Default::default()
    }));
    t.rows[0].cells[1].props.del = Some(del);
    t.rows[1].props.ins = Some(ins);
    d.body = vec![Arc::new(Block::Table(t)), Arc::new(Block::Para(Paragraph::new()))];
    assert!(crate::cmd::review::has_format_changes(&d));
    assert!(crate::cmd::review::has_deletions(&d));

    let mut s = Session::new(d);
    let listed = run(&mut s, "review.changes", json!({}));
    let kinds: Vec<&str> = listed.as_array().unwrap().iter().filter_map(|c| c["kind"].as_str()).collect();
    assert_eq!(kinds, ["format", "delete", "insert"], "{listed}");

    // Rejecting the exceptions change gives the row its old width back.
    s.sel = caret(vec![0, 0, 0, 0]);
    run(&mut s, "review.reject", json!({}));
    assert!(!crate::cmd::review::has_format_changes(&s.doc));
    assert_eq!(table(&s).rows[0].props.exceptions.as_ref().and_then(|e| e.width), Some(120.0));

    // Accepting the cell's deletion removes the cell.
    s.sel = caret(vec![0, 0, 1, 0]);
    run(&mut s, "review.accept", json!({}));
    assert!(!crate::cmd::review::has_deletions(&s.doc));
    assert_eq!(table(&s).rows[0].cells.len(), 1);

    // Rejecting the row's insertion removes the row.
    s.sel = caret(vec![0, 1, 0, 0]);
    run(&mut s, "review.reject", json!({}));
    assert_eq!(table(&s).rows.len(), 1);
}

#[test]
fn a_ranged_reject_resolves_cells_before_earlier_paragraphs_go() {
    let mut d = Document::new();
    let ins = rev(&mut d, RevisionKind::Insert, "Carol");
    let mut t = Table::new(1, 1, 200.0);
    t.rows[0].props.ins = Some(ins);
    d.body = vec![
        Arc::new(Block::Para(Paragraph::with_text("Inserted para", CharProps { ins: Some(ins), ..Default::default() }))),
        Arc::new(Block::Para(Paragraph::with_text("Kept para", CharProps::default()))),
        Arc::new(Block::Table(t)),
        Arc::new(Block::Para(Paragraph::new())),
    ];
    let mut s = Session::new(d);
    s.sel = crate::Selection {
        anchor: Pos { story: StoryRef::Body, path: Path(vec![0]), off: 0 },
        focus: Pos { story: StoryRef::Body, path: Path(vec![2, 0, 0, 0]), off: 0 },
    };
    run(&mut s, "review.reject", json!({}));
    assert!(s.doc.body.iter().all(|b| b.as_table().is_none()), "the inserted row went, and its table with it");
    assert_eq!(s.doc.body.first().and_then(|b| b.as_para()).map(|p| p.text.as_str()), Some("Kept para"));

    // A range from a table in a cell to the end of that cell: the inner cell's insertion and the
    // outer cell's are both rejected.
    let mut inner = Table::new(1, 2, 100.0);
    inner.rows[0].cells[0].props.ins = Some(ins);
    let mut outer = Table::new(1, 2, 200.0);
    outer.rows[0].cells[0].blocks = vec![
        Arc::new(Block::Para(Paragraph::with_text("Outer lead", CharProps::default()))),
        Arc::new(Block::Table(inner)),
        Arc::new(Block::Para(Paragraph::with_text("Outer tail", CharProps::default()))),
    ];
    outer.rows[0].cells[0].props.ins = Some(ins);
    outer.rows[0].cells[1].blocks = vec![Arc::new(Block::Para(Paragraph::with_text("Outer sibling", CharProps::default())))];
    s.doc.body = vec![Arc::new(Block::Table(outer)), Arc::new(Block::Para(Paragraph::new()))];
    s.sel = crate::Selection {
        anchor: Pos { story: StoryRef::Body, path: Path(vec![0, 0, 0, 1, 0, 0, 0]), off: 0 },
        focus: Pos { story: StoryRef::Body, path: Path(vec![0, 0, 0, 2]), off: 5 },
    };
    run(&mut s, "review.reject", json!({}));
    let t = table(&s);
    assert_eq!(t.rows[0].cells.len(), 1);
    assert_eq!(t.rows[0].cells[0].blocks.first().and_then(|b| b.as_para()).map(|p| p.text.as_str()), Some("Outer sibling"));
}

/// Review point 1: a row added after a tracked-inserted last row (Tab in its last cell) is not
/// that insertion, so rejecting it keeps the new row.
#[test]
fn a_row_added_after_a_tracked_insertion_is_not_part_of_it() {
    let mut d = Document::new();
    let alice = rev(&mut d, RevisionKind::Insert, "Alice");
    let mut t = Table::new(2, 2, 200.0);
    t.rows[1].props.ins = Some(alice);
    t.rows[1].cells[1].props.ins = Some(alice);
    t.rows[0].cells[0].blocks = vec![Arc::new(Block::Para(Paragraph::with_text("Top", CharProps::default())))];
    d.body = vec![Arc::new(Block::Table(t)), Arc::new(Block::Para(Paragraph::new()))];
    let mut s = Session::new(d);
    s.author = "Bob".into();
    run(&mut s, "review.trackChanges", json!({"value": true}));
    s.sel = caret(vec![0, 1, 1, 0]);
    run(&mut s, "text.tab", json!({}));
    let t = table(&s);
    assert_eq!(t.rows.len(), 3);
    let new = &t.rows[2];
    assert_ne!(new.props.ins, Some(alice), "the new row isn't Alice's insertion");
    assert!(new.cells.iter().all(|c| c.props.ins != Some(alice) && c.props.del.is_none()));
    run(&mut s, "review.rejectAll", json!({}));
    let t = table(&s);
    assert_eq!(t.rows.len(), 2, "Alice's row goes, Bob's stays");
    assert!(t.rows.iter().all(|r| r.props.ins.is_none()));
}

#[test]
fn new_and_split_rows_and_cells_carry_no_revisions() {
    let mut t = Table::new(2, 2, 200.0);
    t.rows[0].props.ins = Some(0);
    t.rows[0].props.del = Some(1);
    t.rows[0].props.fmt_change = Some(Box::new(PropChange { rev: 0, old: Default::default() }));
    t.rows[0].cells[0].props.ins = Some(0);
    t.rows[0].cells[0].props.del = Some(1);
    t.rows[0].cells[0].props.merge_change = Some(Box::new(CellMergeChange { rev: 0, vmerge: None, vmerge_orig: Some(MergeState::Cont) }));
    t.insert_row(1, 0);
    let row = &t.rows[1];
    assert_eq!((row.props.ins, row.props.del, row.props.fmt_change.is_some()), (None, None, false));
    assert_eq!((row.cells[0].props.ins, row.cells[0].props.del, row.cells[0].props.merge_change.is_some()), (None, None, false));
    assert_eq!(t.rows[0].props.ins, Some(0), "the source row keeps its own");

    assert!(t.split_cell_grid(0, 0, 1, 2));
    let row = &t.rows[1];
    assert_eq!((row.props.ins, row.props.del), (None, None));
    assert_eq!((row.cells[0].props.ins, row.cells[0].props.del), (None, None));
}

/// Review point 2: removing a row that starts a vertical merge leaves the merge starting in the
/// row below, whether Accept or Reject, one change or all, removes it.
#[test]
fn removing_a_row_keeps_the_vertical_merge_below_it() {
    for (kind, cmd) in [
        (RevisionKind::Insert, "review.reject"),
        (RevisionKind::Insert, "review.rejectAll"),
        (RevisionKind::Delete, "review.accept"),
        (RevisionKind::Delete, "review.acceptAll"),
    ] {
        let mut d = Document::new();
        let r = rev(&mut d, kind, "Ann");
        let mut t = Table::new(3, 2, 200.0);
        t.merge(0, 2, 0, 0);
        assert_eq!(t.rows[1].cells[0].props.vmerge, VMerge::Continue);
        t.rows[1].cells[0].blocks = vec![Arc::new(Block::Para(Paragraph::with_text("Kept", CharProps::default())))];
        if kind == RevisionKind::Insert {
            t.rows[0].props.ins = Some(r);
        } else {
            t.rows[0].props.del = Some(r);
        }
        d.body = vec![Arc::new(Block::Table(t)), Arc::new(Block::Para(Paragraph::new()))];
        let mut s = Session::new(d);
        s.sel = caret(vec![0, 0, 0, 0]);
        run(&mut s, cmd, json!({}));
        let t = table(&s);
        assert_eq!(t.rows.len(), 2, "{cmd}");
        let first = &t.rows[0].cells[0];
        assert_eq!(first.props.vmerge, VMerge::Restart, "{cmd}: the merge starts in the old second row");
        assert_eq!(t.rows[1].cells[0].props.vmerge, VMerge::Continue, "{cmd}");
        assert_eq!(first.blocks.first().and_then(|b| b.as_para()).map(|p| p.text.as_str()), Some("Kept"), "{cmd}");
    }
}

/// A 2 x 2 table whose right column is merged (or split) with tracking in its second row.
fn merge_doc(merged: bool) -> Session {
    let mut d = Document::new();
    let r = rev(&mut d, RevisionKind::Format, "Reviewer");
    let mut t = Table::new(2, 2, 200.0);
    let (now, orig) = if merged { (MergeState::Cont, MergeState::Rest) } else { (MergeState::Rest, MergeState::Cont) };
    if merged {
        t.rows[0].cells[1].props.vmerge = VMerge::Restart;
        t.rows[1].cells[1].props.vmerge = VMerge::Continue;
    }
    t.rows[1].cells[1].props.merge_change = Some(Box::new(CellMergeChange { rev: r, vmerge: Some(now), vmerge_orig: Some(orig) }));
    d.body = vec![Arc::new(Block::Table(t)), Arc::new(Block::Para(Paragraph::new()))];
    Session::new(d)
}

#[test]
fn a_tracked_merge_is_listed_and_accept_or_reject_resolves_it() {
    let mut s = merge_doc(true);
    assert!(crate::cmd::review::has_format_changes(&s.doc));
    let listed = run(&mut s, "review.changes", json!({}));
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");

    run(&mut s, "review.acceptAll", json!({}));
    let t = table(&s);
    assert_eq!(t.rows[1].cells[1].props.vmerge, VMerge::Continue, "accepting keeps the merge");
    assert!(t.rows[1].cells[1].props.merge_change.is_none());

    // Rejecting a merge splits the cells again.
    let mut s = merge_doc(true);
    s.sel = caret(vec![0, 1, 1, 0]);
    run(&mut s, "review.reject", json!({}));
    let t = table(&s);
    assert_ne!(t.rows[1].cells[1].props.vmerge, VMerge::Continue);
    assert!(!crate::cmd::review::has_format_changes(&s.doc));

    // Rejecting a split merges them again, the cell above starting the merge.
    let mut s = merge_doc(false);
    run(&mut s, "review.rejectAll", json!({}));
    let t = table(&s);
    assert_eq!(t.rows[0].cells[1].props.vmerge, VMerge::Restart);
    assert_eq!(t.rows[1].cells[1].props.vmerge, VMerge::Continue);
}
