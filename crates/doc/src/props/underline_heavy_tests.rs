//! Every ECMA-376 `ST_Underline` value (Part 1 §17.18.99) is its own underline style and keeps its name.

use super::Underline;

const NAMES: [&str; 18] = [
    "none",
    "single",
    "words",
    "double",
    "thick",
    "dotted",
    "dottedHeavy",
    "dash",
    "dashedHeavy",
    "dashLong",
    "dashLongHeavy",
    "dotDash",
    "dashDotHeavy",
    "dotDotDash",
    "dashDotDotHeavy",
    "wave",
    "wavyHeavy",
    "wavyDouble",
];

#[test]
fn every_w_u_value_round_trips_through_the_model() {
    for name in NAMES {
        assert_eq!(Underline::from_ooxml(name).ooxml(), name, "w:u {name}");
    }
}

#[test]
fn every_w_u_value_is_a_distinct_style() {
    assert_eq!(Underline::ALL.len(), NAMES.len());
    for (i, a) in Underline::ALL.iter().enumerate() {
        for b in Underline::ALL.iter().skip(i + 1) {
            assert_ne!(a, b);
        }
    }
}

#[test]
fn the_older_word_2007_thick_dash_name_reads_as_dashed_heavy() {
    assert_eq!(Underline::from_ooxml("thickDash").ooxml(), "dashedHeavy");
}
