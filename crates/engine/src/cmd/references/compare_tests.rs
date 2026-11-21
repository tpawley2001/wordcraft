//! COMPARE fields give Word's results. Every row was measured in Microsoft 365 Word (16.0.20625,
//! 2026-11-21): synthetic .docx files whose COMPARE fields Word updated on open, read from Word's PDF.

use super::compare::result;

fn check(rows: &[(&str, &str)]) {
    for (instr, want) in rows {
        assert_eq!(result(instr, None).as_deref(), Some(*want), "{instr}");
    }
}

#[test]
fn numbers_compare_as_numbers() {
    check(&[
        ("COMPARE 5 > 3", "1"),
        ("COMPARE 2 = 2.0", "1"),
        ("COMPARE 10 < 9", "0"),
        ("COMPARE -1 < 0", "1"),
        ("COMPARE 1,000 = 1000", "1"),
        ("COMPARE $1,000 = 1000", "1"),
        // No exponents: 1e3 is text.
        ("COMPARE 1e3 = 1000", "0"),
    ]);
}

#[test]
fn the_left_operand_decides_number_or_text() {
    check(&[(r#"COMPARE "10" < "9""#, "1"), (r#"COMPARE "10" < 9"#, "1"), (r#"COMPARE 10 < "9""#, "0"), (r#"COMPARE "5" = 5"#, "1")]);
}

#[test]
fn text_equality_is_exact_with_wildcards_on_the_right() {
    check(&[
        (r#"COMPARE "abc" = "a*""#, "1"),
        (r#"COMPARE "abc" = "A*""#, "0"),
        (r#"COMPARE "abc" = "a?c""#, "1"),
        ("COMPARE abc = ab?", "1"),
        (r#"COMPARE x = "*""#, "1"),
        (r#"COMPARE "A" = "a""#, "0"),
        (r#"COMPARE "a" <> "A""#, "1"),
        (r#"COMPARE "a b" <> "a b""#, "0"),
        (r#"COMPARE "" = """#, "1"),
    ]);
}

#[test]
fn text_order_is_alphabetical_with_lowercase_first() {
    check(&[
        (r#"COMPARE "b" > "a""#, "1"),
        (r#"COMPARE "B" > "a""#, "1"),
        (r#"COMPARE "a" < "B""#, "1"),
        (r#"COMPARE "ab" < "B""#, "1"),
        (r#"COMPARE "Z" < "a""#, "0"),
        (r#"COMPARE "a" < "A""#, "1"),
        (r#"COMPARE "A" < "a""#, "0"),
        (r#"COMPARE "A" <= "a""#, "0"),
        (r#"COMPARE "a" >= "A""#, "0"),
        (r#"COMPARE "a-b" < "ab""#, "1"),
        ("COMPARE \"\u{e9}\" > \"f\"", "0"),
    ]);
}

#[test]
fn missing_parts_and_unknown_operators() {
    check(&[
        ("COMPARE", "Error! Missing test condition."),
        ("COMPARE 5 =", "Error! Missing second part of test condition."),
        ("COMPARE 1 ? 2", "Error! Unknown op code for conditional."),
        ("COMPARE 1 == 1", "Error! Unknown op code for conditional."),
        // One operand alone holds; words after the second operand are ignored.
        ("COMPARE 5", "1"),
        ("COMPARE 0", "1"),
        ("COMPARE abc", "1"),
        ("COMPARE = 5", "1"),
        ("COMPARE 1 = 1 = 2", "1"),
    ]);
}

#[test]
fn format_switches_apply_to_the_result() {
    check(&[(r"COMPARE 3 >= 3 \* Arabic", "1"), (r"COMPARE 3 = 3 \* roman", "i")]);
}
