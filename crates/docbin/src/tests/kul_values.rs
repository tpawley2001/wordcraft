//! sprmCKul operands: each Kul value of [MS-DOC] 2.9.127 is its own underline style.

use wordcraft_doc::props::Underline;

use crate::fmt::kul;

#[test]
fn every_kul_value_reads_as_its_style() {
    let table = [
        (0x00, Underline::None),
        (0x01, Underline::Single),
        (0x02, Underline::Words),
        (0x03, Underline::Double),
        (0x04, Underline::Dotted),
        (0x06, Underline::Thick),
        (0x07, Underline::Dash),
        (0x09, Underline::DotDash),
        (0x0A, Underline::DotDotDash),
        (0x0B, Underline::Wave),
        (0x14, Underline::DottedHeavy),
        (0x17, Underline::DashedHeavy),
        (0x19, Underline::DashDotHeavy),
        (0x1A, Underline::DashDotDotHeavy),
        (0x1B, Underline::WavyHeavy),
        (0x27, Underline::DashLong),
        (0x2B, Underline::DoubleWave),
        (0x37, Underline::DashLongHeavy),
    ];
    for (v, u) in table {
        assert_eq!(kul(v), u, "Kul {v:#04x}");
    }
    assert_eq!(table.len(), Underline::ALL.len(), "every style has a Kul value");
    assert_eq!(kul(0xFF), Underline::Single, "an unknown value is still underlined");
}
