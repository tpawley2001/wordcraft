//! QR Code encoder (ISO/IEC 18004) for DISPLAYBARCODE's QR type. Expected codewords and format/version
//! words computed independently (ISO 18004 Annex I's example, and a GF(256) Reed-Solomon in Python).

use super::{EcLevel, QrError, codewords, encode_qr, format_bits, version_bits};

#[test]
fn error_correction_levels_parse() {
    let cases = [("L", Some(EcLevel::L)), ("m", Some(EcLevel::M)), ("q", Some(EcLevel::Q)), ("H", Some(EcLevel::H)), ("X", None), ("", None)];
    for (s, want) in cases {
        assert_eq!(EcLevel::parse(s), want, "{s}");
    }
}

#[test]
fn codewords_match_reference_values() {
    let sentence = "The quick brown fox jumps over the lazy dog 012345";
    let cases: [(&str, EcLevel, u8, Vec<u8>); 3] = [
        (
            "01234567",
            EcLevel::M,
            1,
            vec![16, 32, 12, 86, 97, 128, 236, 17, 236, 17, 236, 17, 236, 17, 236, 17, 165, 36, 212, 193, 237, 54, 199, 135, 44, 85],
        ),
        (
            "HELLO WORLD",
            EcLevel::Q,
            1,
            vec![32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 168, 72, 22, 82, 217, 54, 156, 0, 46, 15, 180, 122, 16],
        ),
        (
            sentence,
            EcLevel::Q,
            5,
            vec![
                67, 118, 87, 3, 37, 226, 34, 19, 70, 6, 7, 35, 134, 102, 70, 51, 82, 247, 134, 67, 7, 130, 82, 80, 23, 6, 6, 236, 86, 167, 198, 17,
                150, 86, 23, 236, 54, 215, 167, 17, 178, 7, 146, 236, 6, 50, 6, 17, 39, 6, 70, 236, 38, 247, 246, 17, 247, 102, 114, 236, 3, 17, 223,
                120, 52, 120, 201, 13, 27, 190, 37, 42, 191, 194, 196, 251, 223, 125, 236, 3, 110, 100, 151, 227, 159, 54, 123, 108, 191, 4, 176, 86,
                120, 74, 50, 222, 103, 44, 45, 113, 21, 39, 134, 206, 191, 70, 242, 209, 27, 118, 98, 34, 181, 7, 222, 194, 50, 92, 252, 225, 213,
                160, 198, 119, 167, 126, 73, 47, 110, 118, 179, 148, 241, 67,
            ],
        ),
    ];
    for (data, level, version, want) in cases {
        assert_eq!(codewords(data, level), Ok((version, want)), "{data} {level:?}");
    }
}

#[test]
fn smallest_version_that_holds_the_bytes() {
    let cases = [
        (17, EcLevel::L, Ok(1)),
        (18, EcLevel::L, Ok(2)),
        (14, EcLevel::M, Ok(1)),
        (15, EcLevel::M, Ok(2)),
        (7, EcLevel::H, Ok(1)),
        (8, EcLevel::H, Ok(2)),
        (32, EcLevel::L, Ok(2)),
        (33, EcLevel::L, Ok(3)),
        (2953, EcLevel::L, Ok(40)),
        (2954, EcLevel::L, Err(QrError::TooLong)),
        (0, EcLevel::L, Err(QrError::Empty)),
    ];
    for (n, level, want) in cases {
        let data = "a".repeat(n);
        assert_eq!(codewords(&data, level).map(|(v, _)| v), want, "{n} bytes at {level:?}");
    }
}

#[test]
fn format_and_version_information_words() {
    let cases = [
        (EcLevel::L, 0, 0b111011111000100),
        (EcLevel::L, 5, 0b110001100011000),
        (EcLevel::L, 7, 0b110100101110110),
        (EcLevel::M, 0, 0b101010000010010),
        (EcLevel::M, 5, 0b100000011001110),
        (EcLevel::M, 7, 0b100101010100000),
        (EcLevel::Q, 0, 0b011010101011111),
        (EcLevel::Q, 5, 0b010000110000011),
        (EcLevel::Q, 7, 0b010101111101101),
        (EcLevel::H, 0, 0b001011010001001),
        (EcLevel::H, 5, 0b000001001010101),
        (EcLevel::H, 7, 0b000100000111011),
    ];
    for (level, mask, want) in cases {
        assert_eq!(format_bits(level, mask), want, "{level:?} mask {mask}");
    }
    assert_eq!(version_bits(7), 0b000111110010010100);
    assert_eq!(version_bits(40), 0b101000110001101001);
}

#[test]
fn matrix_has_finders_timing_and_dark_module() {
    for (data, level, version) in [("01234567", EcLevel::M, 1u8), ("https://example.com", EcLevel::M, 2), ("HELLO WORLD", EcLevel::H, 2)] {
        let qr = encode_qr(data, level).unwrap();
        let v = usize::from(version);
        assert_eq!((qr.version, qr.level), (version, level), "{data}");
        assert!(qr.mask < 8);
        assert_eq!(qr.size, 17 + 4 * v);
        assert_eq!(qr.modules.len(), qr.size * qr.size);
        let n = qr.size;
        for (ox, oy) in [(0, 0), (n - 7, 0), (0, n - 7)] {
            for y in 0..7 {
                for x in 0..7 {
                    let ring = x == 0 || y == 0 || x == 6 || y == 6;
                    let core = (2..=4).contains(&x) && (2..=4).contains(&y);
                    assert_eq!(qr.dark(ox + x, oy + y), ring || core, "{data} finder at ({ox},{oy}) + ({x},{y})");
                }
            }
        }
        for i in 8..n - 8 {
            assert_eq!(qr.dark(i, 6), i % 2 == 0, "{data} timing row at {i}");
            assert_eq!(qr.dark(6, i), i % 2 == 0, "{data} timing column at {i}");
        }
        assert!(qr.dark(8, 4 * v + 9), "{data} dark module");
        assert!(!qr.dark(n, 0));
    }
}

#[test]
fn alphanumeric_and_numeric_capacity_at_version_1() {
    // ISO 18004 Table 7: 1-H holds 10 alphanumeric characters or 17 digits; 1-L holds 25 and 41.
    let cases = [
        ("HELLO WORL", EcLevel::H, 1),
        ("HELLO WORLD", EcLevel::H, 2),
        ("ABCDEFGHIJKLMNOPQRSTUVWXY", EcLevel::L, 1),
        ("ABCDEFGHIJKLMNOPQRSTUVWXYZ", EcLevel::L, 2),
    ];
    for (data, level, want) in cases {
        assert_eq!(codewords(data, level).map(|(v, _)| v), Ok(want), "{data} at {level:?}");
    }
    assert_eq!(codewords(&"1".repeat(17), EcLevel::H).map(|(v, _)| v), Ok(1));
    assert_eq!(codewords(&"1".repeat(18), EcLevel::H).map(|(v, _)| v), Ok(2));
    assert_eq!(codewords(&"1".repeat(41), EcLevel::L).map(|(v, _)| v), Ok(1));
    assert_eq!(codewords(&"1".repeat(42), EcLevel::L).map(|(v, _)| v), Ok(2));
}

#[test]
fn large_versions_carry_version_information_and_alignment_patterns() {
    let qr = encode_qr(&"7".repeat(1000), EcLevel::H).unwrap();
    assert!(qr.version >= 7);
    let n = qr.size;
    let bits = version_bits(qr.version);
    for i in 0..18 {
        let want = (bits >> i) & 1 == 1;
        assert_eq!(qr.dark(n - 11 + i % 3, i / 3), want, "top-right version bit {i}");
        assert_eq!(qr.dark(i / 3, n - 11 + i % 3), want, "bottom-left version bit {i}");
    }
    // The alignment pattern nearest the bottom-right corner, centred 7 modules in.
    let c = n - 7;
    assert!(qr.dark(c, c) && !qr.dark(c + 1, c) && qr.dark(c + 2, c + 2));
}

#[test]
fn format_information_is_drawn_for_the_chosen_mask() {
    let qr = encode_qr("HELLO WORLD", EcLevel::Q).unwrap();
    let bits = format_bits(qr.level, qr.mask);
    let n = qr.size;
    for i in 0..8 {
        assert_eq!(qr.dark(n - 1 - i, 8), (bits >> i) & 1 == 1, "format bit {i}");
    }
    for i in 8..15 {
        assert_eq!(qr.dark(8, n - 15 + i), (bits >> i) & 1 == 1, "format bit {i}");
    }
}
