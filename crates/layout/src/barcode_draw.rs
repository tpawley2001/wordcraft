//! DISPLAYBARCODE symbols as drawable geometry: Word's symbol box, bars and human-readable text, in points.

/// One dark rectangle, in points from the symbol box's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Human-readable text drawn with the symbol (Arial), in points from the box's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct BarText {
    pub x: f32,
    pub y: f32,
    pub size_pt: f32,
    pub text: String,
}

/// A symbol ready to draw: the white box, the dark rectangles and any text.
#[derive(Debug, Clone, PartialEq)]
pub struct BarcodeSymbol {
    pub width_pt: f32,
    pub height_pt: f32,
    pub bars: Vec<BarRect>,
    pub texts: Vec<BarText>,
}

/// Lay out the symbol for a DISPLAYBARCODE field code (the text after the field name, e.g. `"490123456789" JAN13 \t`).
/// `Err` is the text Word shows instead of the symbol.
pub fn barcode_symbol(code: &str) -> Result<BarcodeSymbol, &'static str> {
    let _ = code;
    Err("Required parameters are missing or incorrect.")
}
