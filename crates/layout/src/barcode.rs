//! Barcode symbols for Word's DISPLAYBARCODE and MERGEBARCODE fields.

/// A DISPLAYBARCODE field's barcode type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarcodeKind {
    UpcA,
    UpcE,
    Ean13,
    Ean8,
    Itf14,
    Nw7,
    Code39,
    Code128,
    JpPost,
    Qr,
}

impl BarcodeKind {
    /// Case-insensitive field type; JAN13 is EAN13, JAN8 is EAN8, CASE is ITF14.
    pub fn parse(_s: &str) -> Option<BarcodeKind> {
        None
    }
}

/// The `\x` and `\d` switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LinearOptions {
    pub fix_check_digit: bool,
    pub start_stop: bool,
}

/// A linear symbol: one entry per module, true for a bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Linear {
    pub modules: Vec<bool>,
    pub text: String,
}

/// Why data can't be drawn as the chosen type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarcodeError {
    BadType,
    BadCharacter,
    BadLength,
    BadCheckDigit,
}

/// Encode `data` as a linear symbol of `kind`.
pub fn encode_linear(_data: &str, _kind: BarcodeKind, _opts: &LinearOptions) -> Result<Linear, BarcodeError> {
    Err(BarcodeError::BadType)
}
