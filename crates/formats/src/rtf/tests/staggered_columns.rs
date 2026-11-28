//! Rows whose narrow cells end at different edges keep every row's own `\cellx` edge in the
//! table grid, as Word draws them (Word-measured: a first cell of 3, 6, 9 ... pt ends at its own
//! edge in each row, not at 6 pt steps). Columns of a point or less still merge.

use super::*;

/// The grid widths in points and each row's cell spans.
fn grid(rows: &[&[usize]]) -> (Vec<f32>, Vec<Vec<u32>>) {
    let body: String = rows.iter().map(|r| rtf_row(r)).collect();
    let f = parse(format!(r"{{\rtf1\ansi {body}\pard\par}}").as_bytes()).unwrap();
    let FBlock::Table(t) = &f.blocks[0] else { panic!("no table") };
    let spans: Vec<Vec<u32>> = t.rows.iter().map(|r| r.iter().map(|c| c.colspan).collect()).collect();
    (t.widths.clone(), spans)
}

#[test]
fn staggered_three_point_cells_keep_their_own_edges() {
    let (widths, spans) = grid(&[&[60, 1200], &[120, 1200], &[180, 1200], &[60, 120, 180, 2000]]);
    assert_eq!(widths, [3.0, 3.0, 3.0, 51.0, 40.0]);
    assert_eq!(spans, [vec![1, 3], vec![2, 2], vec![3, 1], vec![1, 1, 1, 2]]);
}

#[test]
fn twenty_rows_of_growing_first_cells_keep_three_point_columns() {
    let rows: Vec<Vec<usize>> = (1..=19).map(|k| vec![k * 60, 1200]).collect();
    let refs: Vec<&[usize]> = rows.iter().map(Vec::as_slice).collect();
    let (widths, spans) = grid(&refs);
    assert_eq!(widths, vec![3.0; 20]);
    for (k, s) in (1..=19u32).zip(&spans) {
        assert_eq!(s, &[k, 20 - k], "row {k}");
    }
}

#[test]
fn edges_within_a_point_still_merge() {
    let (widths, spans) = grid(&[&[3000, 9000], &[3005, 9000]]);
    assert_eq!(widths.len(), 2, "{widths:?}");
    assert_eq!(widths.iter().sum::<f32>(), 450.0);
    assert_eq!(spans, [vec![1, 1], vec![1, 1]]);
}
