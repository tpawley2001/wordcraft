//! Word writes nothing for a list or page number past a format's limit: Chicago after 116,
//! hexadecimal after 65,535.

use super::NumFormat;

#[test]
fn chicago_stops_after_116() {
    assert_eq!(NumFormat::Chicago.format(1), "*");
    assert_eq!(NumFormat::Chicago.format(6), "\u{2020}\u{2020}");
    assert!(!NumFormat::Chicago.format(116).is_empty());
    for n in [117, 1000, u32::MAX] {
        assert_eq!(NumFormat::Chicago.format(n), "", "chicago {n}");
    }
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
