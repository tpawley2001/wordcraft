//! Mailings › Labels › Options…: the Label Options sheet picks the product and shows its
//! Type, Height, Width and Page size, as in Word.

use super::*;
use crate::dialogs::dialogs_layout::print::CustomLabel;

fn labels(a: &mut WordApp) -> LabelsForm {
    assert_eq!(a.run("mailings.labels", json!({})).unwrap(), json!({"pending": "labels"}));
    let LayoutDialog::Labels(f) = form(a) else { panic!("labels") };
    f
}

fn product(id: &str) -> usize {
    LABEL_PRODUCTS.iter().position(|p| p.id == id).unwrap()
}

fn info(product: usize) -> Vec<(String, String)> {
    LabelOptionsForm { product }.information()
}

#[test]
fn label_options_information_for_a_letter_sheet() {
    let rows = info(product("letter-3x10"));
    let want: Vec<(String, String)> = [("Type", "Address labels"), ("Height", "1\""), ("Width", "2.63\""), ("Page size", "8.5\" × 11\"")]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(rows, want);
}

#[test]
fn label_options_page_size_of_an_a4_sheet() {
    let a4 = LABEL_PRODUCTS.iter().position(|p| p.paper == "A4").expect("an A4 sheet");
    let rows = info(a4);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[3], ("Page size".to_string(), "8.27\" × 11.69\"".to_string()));
}

#[test]
fn label_options_ok_picks_the_product_and_cancel_keeps_it() {
    let mut a = app();
    let mut f = labels(&mut a);
    assert!(f.options.is_none(), "the sheet opens from Options…");
    let start = f.product;
    let other = (start + 1) % LABEL_PRODUCTS.len();

    f.open_options();
    assert_eq!(f.options.as_ref().map(|o| o.product), Some(start));
    f.options.as_mut().unwrap().product = other;
    f.cancel_options();
    assert!(f.options.is_none());
    assert_eq!(f.product, start, "Cancel keeps the label");

    f.custom = Some(CustomLabel::from_product(&LABEL_PRODUCTS[start]));
    f.open_options();
    f.options.as_mut().unwrap().product = other;
    f.apply_options();
    assert!(f.options.is_none());
    assert_eq!(f.product, other, "OK makes the highlighted product the label");
    assert!(f.custom.is_none(), "a product replaces a custom label");
    assert_eq!(f.params()["product"], json!(LABEL_PRODUCTS[other].id));
}
