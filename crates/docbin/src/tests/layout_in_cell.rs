//! Layout in table cell (`fLayoutInCell`, bit 15 of the Group Shape Boolean Properties 0x03BF, valid
//! only with `fUsefLayoutInCell`, bit 31; [MS-ODRAW] 2.3.4.44): a floating shape with it off is placed
//! outside the table cell it is anchored in (`Float::outside_cell`). Without the use bit it stays on.

use super::drawing::{art_content, fopt, fsp, sp, spa, spa_flags};
use super::{StructSpec, plc, read, struct_doc, structured_spec};
use wordcraft_doc::para::InlineObject;

/// `outside_cell` of a floating rectangle whose 0x03BF is `bools` (none when `None`).
fn outside_cell(bools: Option<u32>) -> bool {
    let props: Vec<(u16, u32)> = bools.map(|v| vec![(0x03BF, v)]).unwrap_or_default();
    let rect = sp(&[fsp(1, 1026, 0xA00), fopt(&props, &[])]);
    let art = art_content(&[], &[rect]);
    let spas = plc(&[1, 3], &spa(1026, [1440, 720, 4320, 2160], spa_flags(1, 0, 2, false)));
    let text = "A\u{8}B\r";
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, extra_pairs: vec![(40, spas), (50, art)], ..structured_spec(text, ccp) };
    let doc = read(&struct_doc(&spec)).expect("opens");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    let Some(InlineObject::Shape { float, .. }) = p0.objects.first() else { panic!("no shape: {:?}", p0.objects) };
    float.outside_cell
}

#[test]
fn layout_in_table_cell_off_places_the_shape_outside_its_cell() {
    // What Word writes for a text box with Layout in table cell off.
    assert!(outside_cell(Some(0x8200_0200)));
    assert!(outside_cell(Some(0x8000_0000)), "use bit alone, value bit clear");
}

#[test]
fn layout_in_table_cell_on_or_unset_keeps_the_shape_in_its_cell() {
    assert!(!outside_cell(None), "no Group Shape Boolean Properties");
    assert!(!outside_cell(Some(0x8200_8200)), "Word's 'on'");
    assert!(!outside_cell(Some(0x0000_0200)), "no use bit: the default, on");
    assert!(!outside_cell(Some(0x0000_0000)), "no use bit, value bit clear: still on");
}

#[test]
fn the_other_group_shape_bits_are_still_read() {
    // fEditedWrap (bit 6, use bit 22) next to Layout in table cell off: neither hides the other.
    assert!(outside_cell(Some(0x8240_0240)));
}
