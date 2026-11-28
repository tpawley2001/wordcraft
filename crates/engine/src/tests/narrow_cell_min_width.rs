//! A table cell narrower than its left and right cell margins is laid out as wide as them, and
//! the rest of its row moves right, as Word draws it (Word-measured on an RTF table with
//! `\trgaph108`: 3 pt cells are drawn about 10.8 pt wide; their text no longer runs into the
//! next cell). Ordinary cells keep their edges.
use crate::Session;

/// The x of each cell of the table's first row, relative to its first cell.
fn cell_lefts(edges: &[u32]) -> Vec<f32> {
    let defs: String = edges.iter().map(|e| format!("\\clbrdrl\\brdrs\\brdrw10\\clbrdrr\\brdrs\\brdrw10\\cellx{e}")).collect();
    let cells: String = ["x", "y", "z", "W"].iter().take(edges.len()).map(|t| format!("{t}\\cell ")).collect();
    let rtf = format!(
        "{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0\\fmodern Courier New;}}}}\\margl1440\\margr1440 \\trowd\\trgaph108\\trleft0{defs}\\pard\\intbl\\f0\\fs20 {cells}\\row\\pard after\\par}}"
    );
    let d = crate::io::open_bytes("narrow.rtf", rtf.as_bytes()).unwrap();
    let mut s = Session::new(d);
    let mut xs: Vec<(usize, f32)> = s
        .layout()
        .pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|it| match it {
            wordcraft_layout::Placed::Cell { rect, row: 0, cell, covered: false, .. } => Some((*cell, rect.x)),
            _ => None,
        })
        .collect();
    xs.sort_by_key(|&(c, _)| c);
    assert_eq!(xs.len(), edges.len(), "{xs:?}");
    let x0 = xs[0].1;
    xs.iter().map(|&(_, x)| x - x0).collect()
}

#[test]
fn a_cell_narrower_than_its_margins_is_as_wide_as_them() {
    let l = cell_lefts(&[60, 120, 180, 2000]);
    for (i, word) in [(1, 11.77), (2, 23.65), (3, 35.41)] {
        let min = 10.8 * i as f32 - 0.01;
        assert!(l[i] >= min && l[i] <= word, "cell {i} at {} (want {min}..={word}): {l:?}", l[i]);
    }
}

#[test]
fn the_next_cell_starts_after_the_widened_one() {
    let l = cell_lefts(&[60, 1200]);
    assert!(l[1] >= 10.79 && l[1] <= 11.79, "{l:?}");
}

#[test]
fn ordinary_cells_keep_their_edges() {
    let l = cell_lefts(&[2000, 4000]);
    assert!((l[1] - 100.0).abs() < 0.01, "{l:?}");
}
