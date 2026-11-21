//! DISPLAYBARCODE linear encoders: module patterns computed from the GS1, Code 39 and Code 128
//! tables (wide elements 3 modules), for Word's barcode field types.

use crate::barcode::{BarcodeError, BarcodeKind, LinearOptions, encode_linear};

fn bits(modules: &[bool]) -> String {
    modules.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

#[test]
fn field_types_parse_case_insensitively_with_aliases() {
    let cases = [
        ("EAN13", Some(BarcodeKind::Ean13)),
        ("jan13", Some(BarcodeKind::Ean13)),
        ("Jan8", Some(BarcodeKind::Ean8)),
        ("ean8", Some(BarcodeKind::Ean8)),
        ("UPCA", Some(BarcodeKind::UpcA)),
        ("upce", Some(BarcodeKind::UpcE)),
        ("CASE", Some(BarcodeKind::Itf14)),
        ("ITF14", Some(BarcodeKind::Itf14)),
        ("NW7", Some(BarcodeKind::Nw7)),
        ("code39", Some(BarcodeKind::Code39)),
        ("CODE128", Some(BarcodeKind::Code128)),
        ("JPPOST", Some(BarcodeKind::JpPost)),
        ("qr", Some(BarcodeKind::Qr)),
        ("EAN", None),
        ("", None),
    ];
    for (s, want) in cases {
        assert_eq!(BarcodeKind::parse(s), want, "{s}");
    }
}

#[test]
fn linear_symbols_match_the_standards_tables() {
    // (data, type, \x, \d, human-readable text, modules)
    let cases = [
        (
            "490123456789",
            BarcodeKind::Ean13,
            false,
            false,
            "4901234567894",
            "10100010110100111001100100100110100001001110101010100111010100001000100100100011101001011100101",
        ),
        (
            "4901234567894",
            BarcodeKind::Ean13,
            false,
            false,
            "4901234567894",
            "10100010110100111001100100100110100001001110101010100111010100001000100100100011101001011100101",
        ),
        (
            "4901234567890",
            BarcodeKind::Ean13,
            true,
            false,
            "4901234567894",
            "10100010110100111001100100100110100001001110101010100111010100001000100100100011101001011100101",
        ),
        ("9638507", BarcodeKind::Ean8, false, false, "96385074", "1010001011010111101111010110111010101001110111001010001001011100101"),
        (
            "03600029145",
            BarcodeKind::UpcA,
            false,
            false,
            "036000291452",
            "10100011010111101010111100011010001101000110101010110110011101001100110101110010011101101100101",
        ),
        ("123456", BarcodeKind::UpcE, false, false, "01234565", "101011001100100110111101001110101110010101111010101"),
        ("01234565", BarcodeKind::UpcE, false, false, "01234565", "101011001100100110111101001110101110010101111010101"),
        (
            "1540014128876",
            BarcodeKind::Itf14,
            false,
            false,
            "15400141288763",
            "101011100010100010111010101110001000111010001011101110100010001011101011100010001110101000111011101010111000100010001110001110101011101",
        ),
        (
            "ABC-12",
            BarcodeKind::Code39,
            false,
            true,
            "ABC-12",
            "1000101110111010111010100010111010111010001011101110111010001010100010101110111011101000101011101011100010101110100010111011101",
        ),
        (
            "ABC-12",
            BarcodeKind::Code39,
            false,
            false,
            "ABC-12",
            "11101010001011101011101000101110111011101000101010001010111011101110100010101110101110001010111",
        ),
        (
            "Word 1",
            BarcodeKind::Code128,
            false,
            false,
            "Word 1",
            "11010010000111010001101000111101010010011110100001001101101100110010011100110110010001001100011101011",
        ),
    ];
    for (data, kind, fix, start_stop, text, modules) in cases {
        let got = encode_linear(data, kind, &LinearOptions { fix_check_digit: fix, start_stop }).unwrap_or_else(|e| panic!("{data} {kind:?}: {e:?}"));
        assert_eq!(got.text, text, "{data} {kind:?}");
        assert_eq!(bits(&got.modules), modules, "{data} {kind:?}");
    }
}

#[test]
fn bad_data_is_refused() {
    let plain = LinearOptions { fix_check_digit: false, start_stop: false };
    let cases = [
        ("4901234567890", BarcodeKind::Ean13, BarcodeError::BadCheckDigit),
        ("49012345678", BarcodeKind::Ean13, BarcodeError::BadLength),
        ("49012345678A", BarcodeKind::Ean13, BarcodeError::BadCharacter),
        ("", BarcodeKind::Ean8, BarcodeError::BadCharacter),
        ("96385075", BarcodeKind::Ean8, BarcodeError::BadCheckDigit),
        ("ABC_1", BarcodeKind::Code39, BarcodeError::BadCharacter),
        ("caf\u{e9}", BarcodeKind::Code128, BarcodeError::BadCharacter),
        ("15400141288762", BarcodeKind::Itf14, BarcodeError::BadCheckDigit),
        ("12345", BarcodeKind::UpcE, BarcodeError::BadLength),
        ("123", BarcodeKind::Qr, BarcodeError::BadType),
    ];
    for (data, kind, want) in cases {
        assert_eq!(encode_linear(data, kind, &plain).err(), Some(want), "{data} {kind:?}");
    }
}

#[test]
fn code39_lower_case_is_upper_cased() {
    let o = LinearOptions { fix_check_digit: false, start_stop: true };
    let lower = encode_linear("abc-12", BarcodeKind::Code39, &o).unwrap();
    let upper = encode_linear("ABC-12", BarcodeKind::Code39, &o).unwrap();
    assert_eq!(lower.modules, upper.modules);
}

#[test]
fn every_code128_symbol_is_eleven_modules() {
    let o = LinearOptions::default();
    // One character between start and check: start + char + check + stop (13) = 46 modules.
    for c in ' '..='~' {
        let got = encode_linear(&c.to_string(), BarcodeKind::Code128, &o).unwrap();
        assert_eq!(got.modules.len(), 46, "{c:?}");
    }
}

#[test]
fn fixed_check_digits_and_lengths() {
    let fix = LinearOptions { fix_check_digit: true, start_stop: false };
    let plain = LinearOptions::default();
    // UPC-E with a wrong check digit: refused, or replaced under \x.
    assert_eq!(encode_linear("01234560", BarcodeKind::UpcE, &plain).err(), Some(BarcodeError::BadCheckDigit));
    assert_eq!(encode_linear("01234560", BarcodeKind::UpcE, &fix).map(|l| l.text), Ok("01234565".to_string()));
    // EAN-8 fixed under \x matches the computed symbol.
    let fixed = encode_linear("96385075", BarcodeKind::Ean8, &fix).unwrap();
    assert_eq!(fixed, encode_linear("9638507", BarcodeKind::Ean8, &plain).unwrap());
    // Too many digits stay a length error even under \x.
    assert_eq!(encode_linear("49012345678941", BarcodeKind::Ean13, &fix).err(), Some(BarcodeError::BadLength));
    // Code 39 without start/stop refuses `*` in the data.
    assert_eq!(encode_linear("A*B", BarcodeKind::Code39, &plain).err(), Some(BarcodeError::BadCharacter));
}
