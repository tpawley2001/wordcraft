//! Type a New List: Word's New Address List columns, and Customize Address List (Add, Delete,
//! Rename, Move Up, Move Down) moving every row's cells with their field.

use super::mailings::{ColumnOp, NEW_LIST_FIELDS, customize_columns};

fn v(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

fn add(after: Option<usize>, name: &str) -> ColumnOp {
    ColumnOp::Add { after, name: name.into() }
}

#[test]
fn a_new_list_has_words_thirteen_columns_in_order() {
    assert_eq!(
        NEW_LIST_FIELDS.to_vec(),
        [
            "Title",
            "First Name",
            "Last Name",
            "Company Name",
            "Address Line 1",
            "Address Line 2",
            "City",
            "State",
            "ZIP Code",
            "Country or Region",
            "Home Phone",
            "Work Phone",
            "E-mail Address"
        ]
    );
}

#[test]
fn add_goes_after_the_selected_field_or_at_the_end() {
    let (mut f, mut r) = (v(&["A", "B", "C"]), vec![v(&["a", "b", "c"]), v(&["x"])]);
    assert_eq!(customize_columns(&mut f, &mut r, add(Some(1), " Nickname ")), Ok(2));
    assert_eq!(f, v(&["A", "B", "Nickname", "C"]));
    assert_eq!(r, vec![v(&["a", "b", "", "c"]), v(&["x", "", "", ""])]);
    assert_eq!(customize_columns(&mut f, &mut r, add(None, "Z")), Ok(4));
    assert_eq!(f.last().map(String::as_str), Some("Z"));
    assert!(r.iter().all(|row| row.len() == 5));
}

#[test]
fn empty_and_duplicate_names_are_refused() {
    let (mut f, mut r) = (v(&["A", "B"]), vec![v(&["a", "b"])]);
    assert!(customize_columns(&mut f, &mut r, add(None, "  ")).is_err());
    assert!(customize_columns(&mut f, &mut r, add(None, " b ")).is_err());
    assert!(customize_columns(&mut f, &mut r, ColumnOp::Rename(0, "B".into())).is_err());
    assert_eq!((f.clone(), r.clone()), (v(&["A", "B"]), vec![v(&["a", "b"])]));
    // Its own name in another case is fine.
    assert_eq!(customize_columns(&mut f, &mut r, ColumnOp::Rename(0, "a".into())), Ok(0));
    assert_eq!(f, v(&["a", "B"]));
    assert_eq!(r, vec![v(&["a", "b"])], "renaming keeps the cells");
}

#[test]
fn delete_takes_the_cells_and_keeps_one_field() {
    let (mut f, mut r) = (v(&["A", "B", "C"]), vec![v(&["a", "b", "c"])]);
    assert_eq!(customize_columns(&mut f, &mut r, ColumnOp::Delete(2)), Ok(1));
    assert_eq!((f.clone(), r.clone()), (v(&["A", "B"]), vec![v(&["a", "b"])]));
    assert_eq!(customize_columns(&mut f, &mut r, ColumnOp::Delete(0)), Ok(0));
    assert_eq!((f.clone(), r.clone()), (v(&["B"]), vec![v(&["b"])]));
    assert!(customize_columns(&mut f, &mut r, ColumnOp::Delete(0)).is_err());
    assert_eq!(f, v(&["B"]));
}

#[test]
fn move_up_and_down_swap_cells_and_stop_at_the_ends() {
    let (mut f, mut r) = (v(&["A", "B", "C"]), vec![v(&["a", "b", "c"])]);
    assert_eq!(customize_columns(&mut f, &mut r, ColumnOp::MoveDown(0)), Ok(1));
    assert_eq!((f.clone(), r.clone()), (v(&["B", "A", "C"]), vec![v(&["b", "a", "c"])]));
    assert_eq!(customize_columns(&mut f, &mut r, ColumnOp::MoveUp(2)), Ok(1));
    assert_eq!(f, v(&["B", "C", "A"]));
    assert_eq!(customize_columns(&mut f, &mut r, ColumnOp::MoveUp(0)), Ok(0));
    assert_eq!(customize_columns(&mut f, &mut r, ColumnOp::MoveDown(2)), Ok(2));
    assert_eq!(f, v(&["B", "C", "A"]));
}

#[test]
fn bad_indexes_and_limits_change_nothing() {
    let (mut f, mut r) = (v(&["A"]), vec![v(&["a"])]);
    for op in [ColumnOp::Delete(5), ColumnOp::Rename(1, "X".into()), ColumnOp::MoveUp(9), add(Some(3), "X")] {
        assert!(customize_columns(&mut f, &mut r, op).is_err());
    }
    assert!(customize_columns(&mut f, &mut r, add(None, &"n".repeat(256))).is_err());
    let mut many: Vec<String> = (0..255).map(|i| format!("F{i}")).collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    assert!(customize_columns(&mut many, &mut rows, add(None, "One more")).is_err());
    assert_eq!(many.len(), 255);
    assert_eq!((f, r), (v(&["A"]), vec![v(&["a"])]));
}
