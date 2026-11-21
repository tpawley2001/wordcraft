//! QR Code symbols (ISO/IEC 18004) for Word's DISPLAYBARCODE field, type QR.

/// Error correction level, the field's `\q` switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EcLevel {
    L,
    M,
    Q,
    H,
}

impl EcLevel {
    /// `L`, `M`, `Q` or `H`, either case.
    pub fn parse(_s: &str) -> Option<EcLevel> {
        None
    }
}

/// A QR symbol: `size` × `size` modules, row-major, true for dark.
#[derive(Debug, Clone, PartialEq)]
pub struct Qr {
    pub version: u8,
    pub level: EcLevel,
    pub mask: u8,
    pub size: usize,
    pub modules: Vec<bool>,
}

impl Qr {
    /// Whether the module at column `x`, row `y` is dark (false outside the symbol).
    pub fn dark(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.modules.get(y * self.size + x).copied().unwrap_or(false)
    }
}

/// Why data can't be drawn as a QR symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrError {
    Empty,
    TooLong,
}

/// The version chosen for `data` and the final interleaved codeword sequence.
pub fn codewords(_data: &str, _level: EcLevel) -> Result<(u8, Vec<u8>), QrError> {
    Err(QrError::Empty)
}

/// The 15-bit format information for `level` and `mask`.
pub fn format_bits(_level: EcLevel, _mask: u8) -> u16 {
    0
}

/// The 18-bit version information (versions 7-40).
pub fn version_bits(_version: u8) -> u32 {
    0
}

/// Encode `data` as a QR symbol at `level`.
pub fn encode_qr(_data: &str, _level: EcLevel) -> Result<Qr, QrError> {
    Err(QrError::Empty)
}

#[cfg(test)]
#[path = "tests_qr.rs"]
mod tests;
