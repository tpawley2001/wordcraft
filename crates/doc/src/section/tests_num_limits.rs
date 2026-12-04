//! Word writes nothing for a hexadecimal list or page number past 65,535; Chicago has no such
//! limit in Word.

use super::NumFormat;

#[test]
fn chicago_keeps_cycling_past_116() {
    // Real Word (tests/num_formats_cjk_word.rs) shows Chicago going on past 116: no limit here.
    assert_eq!(NumFormat::Chicago.format(117), "*".repeat(30));
}

#[test]
fn hex_stops_after_65535() {
    assert_eq!(NumFormat::Hex.format(10), "A");
    assert_eq!(NumFormat::Hex.format(255), "FF");
    assert_eq!(NumFormat::Hex.format(65_535), "FFFF");
    for n in [65_536, u32::MAX] {
        assert_eq!(NumFormat::Hex.format(n), "", "hex {n}");
    }
}

#[test]
fn other_limits_are_unchanged() {
    assert!(!NumFormat::CardinalText.format(999_999).is_empty());
    assert_eq!(NumFormat::CardinalText.format(1_000_000), "");
    assert_eq!(NumFormat::Decimal.format(1_000_000), "1000000");
}
