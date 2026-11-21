//! QR Code symbols (ISO/IEC 18004) for Word's DISPLAYBARCODE field, type QR.
//!
//! One segment in numeric, alphanumeric or byte mode, error correction L/M/Q/H, versions 1-40.
//! The smallest version that holds the data is chosen, and the mask with the lowest penalty.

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
    pub fn parse(s: &str) -> Option<EcLevel> {
        match s {
            "l" | "L" => Some(EcLevel::L),
            "m" | "M" => Some(EcLevel::M),
            "q" | "Q" => Some(EcLevel::Q),
            "h" | "H" => Some(EcLevel::H),
            _ => None,
        }
    }

    /// Row in the block tables.
    fn index(self) -> usize {
        match self {
            EcLevel::L => 0,
            EcLevel::M => 1,
            EcLevel::Q => 2,
            EcLevel::H => 3,
        }
    }

    /// The two-bit indicator in the format information.
    fn format_indicator(self) -> u16 {
        match self {
            EcLevel::L => 0b01,
            EcLevel::M => 0b00,
            EcLevel::Q => 0b11,
            EcLevel::H => 0b10,
        }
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

/// Error correction codewords per block, by level (L, M, Q, H) then version 1-40 (ISO 18004 Table 9).
const EC_PER_BLOCK: [[u8; 40]; 4] = [
    [
        7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30,
        30, 30, 30, 30, 30,
    ],
    [
        10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
        28, 28, 28, 28, 28,
    ],
    [
        13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30,
        30, 30, 30, 30, 30,
    ],
    [
        17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
        30, 30, 30, 30, 30,
    ],
];

/// Number of error correction blocks, by level (L, M, Q, H) then version 1-40 (ISO 18004 Table 9).
const BLOCKS: [[u8; 40]; 4] = [
    [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    [
        1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47,
        49,
    ],
    [
        1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62,
        65, 68,
    ],
    [
        1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74,
        77, 81,
    ],
];

/// The 45 alphanumeric-mode characters, in value order.
const ALPHANUMERIC: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Numeric,
    Alphanumeric,
    Byte,
}

impl Mode {
    fn of(data: &str) -> Mode {
        if data.bytes().all(|b| b.is_ascii_digit()) {
            Mode::Numeric
        } else if data.bytes().all(|b| ALPHANUMERIC.contains(&b)) {
            Mode::Alphanumeric
        } else {
            Mode::Byte
        }
    }

    fn indicator(self) -> u32 {
        match self {
            Mode::Numeric => 0b0001,
            Mode::Alphanumeric => 0b0010,
            Mode::Byte => 0b0100,
        }
    }

    /// Length of the character count field at `version`.
    fn count_bits(self, version: u8) -> usize {
        let range = match version {
            1..=9 => 0,
            10..=26 => 1,
            _ => 2,
        };
        let bits: [usize; 3] = match self {
            Mode::Numeric => [10, 12, 14],
            Mode::Alphanumeric => [9, 11, 13],
            Mode::Byte => [8, 16, 16],
        };
        bits.get(range).copied().unwrap_or(16)
    }
}

/// A growing bit string, most significant bit first.
#[derive(Default)]
struct Bits(Vec<bool>);

impl Bits {
    fn push(&mut self, value: u32, len: usize) {
        for i in (0..len).rev() {
            self.0.push((value >> i) & 1 == 1);
        }
    }
}

/// The segment's data bits, without mode indicator and count.
fn segment_payload(data: &str, mode: Mode) -> Bits {
    let mut bits = Bits::default();
    match mode {
        Mode::Numeric => {
            for chunk in data.as_bytes().chunks(3) {
                let value = chunk.iter().fold(0u32, |acc, b| acc * 10 + u32::from(b - b'0'));
                bits.push(value, chunk.len() * 3 + 1);
            }
        }
        Mode::Alphanumeric => {
            let value_of = |b: &u8| ALPHANUMERIC.iter().position(|c| c == b).unwrap_or(0) as u32;
            for chunk in data.as_bytes().chunks(2) {
                match chunk {
                    [a, b] => bits.push(value_of(a) * 45 + value_of(b), 11),
                    [a] => bits.push(value_of(a), 6),
                    _ => {}
                }
            }
        }
        Mode::Byte => {
            for &b in data.as_bytes() {
                bits.push(u32::from(b), 8);
            }
        }
    }
    bits
}

/// Number of character count units: digits, characters or bytes.
fn char_count(data: &str) -> usize {
    data.len()
}

/// Modules available for codewords and remainder bits at `version` (everything outside the function patterns).
fn raw_data_modules(version: u8) -> usize {
    let v = usize::from(version);
    let mut n = (16 * v + 128) * v + 64;
    if v >= 2 {
        let align = v / 7 + 2;
        n -= (25 * align - 10) * align - 55;
        if v >= 7 {
            n -= 36;
        }
    }
    n
}

/// (blocks, EC codewords per block) for `version` and `level`.
fn block_shape(version: u8, level: EcLevel) -> (usize, usize) {
    let v = usize::from(version).saturating_sub(1);
    let blocks = BLOCKS.get(level.index()).and_then(|row| row.get(v)).copied().unwrap_or(1);
    let ec = EC_PER_BLOCK.get(level.index()).and_then(|row| row.get(v)).copied().unwrap_or(0);
    (usize::from(blocks), usize::from(ec))
}

fn data_codewords(version: u8, level: EcLevel) -> usize {
    let (blocks, ec) = block_shape(version, level);
    (raw_data_modules(version) / 8).saturating_sub(blocks * ec)
}

/// GF(256) product, field polynomial x^8 + x^4 + x^3 + x^2 + 1 (0x11D).
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0u8;
    while b != 0 {
        if b & 1 == 1 {
            product ^= a;
        }
        let carry = a & 0x80 != 0;
        a <<= 1;
        if carry {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    product
}

/// Generator polynomial (x - α^0)(x - α^1)…(x - α^(n-1)), coefficients after the leading 1, highest first.
fn rs_generator(n: usize) -> Vec<u8> {
    let mut poly = vec![0u8; n];
    if let Some(last) = poly.last_mut() {
        *last = 1;
    }
    let mut root = 1u8;
    for _ in 0..n {
        // Multiply by (x - root): shift up, then add root × the old polynomial.
        for j in 0..n {
            let next = poly.get(j + 1).copied().unwrap_or(0);
            if let Some(c) = poly.get_mut(j) {
                *c = gf_mul(*c, root) ^ next;
            }
        }
        root = gf_mul(root, 2);
    }
    poly
}

/// Reed-Solomon remainder of `data` × x^n by the degree-`n` generator.
fn rs_remainder(data: &[u8], generator: &[u8]) -> Vec<u8> {
    let mut rem = vec![0u8; generator.len()];
    for &d in data {
        let factor = d ^ rem.first().copied().unwrap_or(0);
        rem.rotate_left(1);
        if let Some(last) = rem.last_mut() {
            *last = 0;
        }
        for (r, &g) in rem.iter_mut().zip(generator) {
            *r ^= gf_mul(g, factor);
        }
    }
    rem
}

/// The version chosen for `data` and the final interleaved codeword sequence.
pub fn codewords(data: &str, level: EcLevel) -> Result<(u8, Vec<u8>), QrError> {
    if data.is_empty() {
        return Err(QrError::Empty);
    }
    let mode = Mode::of(data);
    let payload = segment_payload(data, mode);
    let count = char_count(data);
    let version = (1..=40u8)
        .find(|&v| {
            let count_bits = mode.count_bits(v);
            count < (1usize << count_bits) && 4 + count_bits + payload.0.len() <= data_codewords(v, level) * 8
        })
        .ok_or(QrError::TooLong)?;

    let capacity = data_codewords(version, level) * 8;
    let mut bits = Bits::default();
    bits.push(mode.indicator(), 4);
    bits.push(count as u32, mode.count_bits(version));
    bits.0.extend(payload.0);
    let terminator = (capacity - bits.0.len()).min(4);
    bits.push(0, terminator);
    let pad = (8 - bits.0.len() % 8) % 8;
    bits.push(0, pad);
    let mut data_words: Vec<u8> = bits.0.chunks(8).map(|byte| byte.iter().fold(0u8, |acc, &b| (acc << 1) | u8::from(b))).collect();
    for pad in [0xEC, 0x11].into_iter().cycle() {
        if data_words.len() * 8 >= capacity {
            break;
        }
        data_words.push(pad);
    }

    let (blocks, ec) = block_shape(version, level);
    let total = raw_data_modules(version) / 8;
    let long_blocks = total % blocks;
    let short_len = total / blocks - ec;
    let generator = rs_generator(ec);
    let mut data_blocks: Vec<&[u8]> = Vec::with_capacity(blocks);
    let mut ec_blocks: Vec<Vec<u8>> = Vec::with_capacity(blocks);
    let mut rest = data_words.as_slice();
    for i in 0..blocks {
        let len = short_len + usize::from(i >= blocks - long_blocks);
        let (block, tail) = rest.split_at(len.min(rest.len()));
        rest = tail;
        ec_blocks.push(rs_remainder(block, &generator));
        data_blocks.push(block);
    }
    let mut out = Vec::with_capacity(total);
    for i in 0..=short_len {
        out.extend(data_blocks.iter().filter_map(|b| b.get(i)));
    }
    for i in 0..ec {
        out.extend(ec_blocks.iter().filter_map(|b| b.get(i)));
    }
    Ok((version, out))
}

/// Remainder of `value` (already shifted up) divided by the BCH `generator` of degree `degree`.
fn bch_remainder(mut value: u32, generator: u32, degree: u32) -> u32 {
    let top = 31 - generator.leading_zeros();
    while value >> degree != 0 {
        let shift = (31 - value.leading_zeros()) - top;
        value ^= generator << shift;
    }
    value
}

/// The 15-bit format information for `level` and `mask`.
pub fn format_bits(level: EcLevel, mask: u8) -> u16 {
    let data = (u32::from(level.format_indicator()) << 3) | u32::from(mask & 7);
    let word = (data << 10) | bch_remainder(data << 10, 0b101_0011_0111, 10);
    (word ^ 0b101_0100_0001_0010) as u16
}

/// The 18-bit version information (versions 7-40).
pub fn version_bits(version: u8) -> u32 {
    let data = u32::from(version & 0x3F);
    (data << 12) | bch_remainder(data << 12, 0b1_1111_0010_0101, 12)
}

/// The symbol being built: module colours and which modules belong to function patterns.
struct Matrix {
    size: usize,
    dark: Vec<bool>,
    function: Vec<bool>,
}

impl Matrix {
    fn new(size: usize) -> Matrix {
        Matrix { size, dark: vec![false; size * size], function: vec![false; size * size] }
    }

    fn at(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.dark.get(y * self.size + x).copied().unwrap_or(false)
    }

    fn is_function(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.function.get(y * self.size + x).copied().unwrap_or(false)
    }

    fn set_function(&mut self, x: usize, y: usize, dark: bool) {
        if x < self.size && y < self.size {
            let i = y * self.size + x;
            if let Some(m) = self.dark.get_mut(i) {
                *m = dark;
            }
            if let Some(f) = self.function.get_mut(i) {
                *f = true;
            }
        }
    }

    /// Finder pattern centred at (cx, cy) with its separator.
    fn finder(&mut self, cx: isize, cy: isize) {
        for dy in -4..=4isize {
            for dx in -4..=4isize {
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 {
                    continue;
                }
                let ring = dx.abs().max(dy.abs());
                self.set_function(x as usize, y as usize, ring != 2 && ring != 4);
            }
        }
    }

    fn alignment(&mut self, cx: usize, cy: usize) {
        for dy in 0..5usize {
            for dx in 0..5usize {
                let ring = dx.abs_diff(2).max(dy.abs_diff(2));
                self.set_function(cx + dx - 2, cy + dy - 2, ring != 1);
            }
        }
    }

    fn draw_format(&mut self, bits: u16) {
        let n = self.size;
        let bit = |i: usize| (bits >> i) & 1 == 1;
        for i in 0..6 {
            self.set_function(8, i, bit(i));
        }
        self.set_function(8, 7, bit(6));
        self.set_function(8, 8, bit(7));
        self.set_function(7, 8, bit(8));
        for i in 9..15 {
            self.set_function(14 - i, 8, bit(i));
        }
        for i in 0..8 {
            self.set_function(n - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.set_function(8, n - 15 + i, bit(i));
        }
        // The dark module always sits above the second copy's column part.
        self.set_function(8, n - 8, true);
    }

    fn draw_function_patterns(&mut self, version: u8) {
        let n = self.size;
        for i in 0..n {
            self.set_function(6, i, i % 2 == 0);
            self.set_function(i, 6, i % 2 == 0);
        }
        self.finder(3, 3);
        self.finder(n as isize - 4, 3);
        self.finder(3, n as isize - 4);
        let centres = alignment_centres(version);
        let last = centres.len().saturating_sub(1);
        for (i, &cy) in centres.iter().enumerate() {
            for (j, &cx) in centres.iter().enumerate() {
                // Skip the three corners the finder patterns occupy.
                if (i == 0 && j == 0) || (i == 0 && j == last) || (i == last && j == 0) {
                    continue;
                }
                self.alignment(cx, cy);
            }
        }
        // Reserve the format areas (drawn for real once the mask is known).
        self.draw_format(0);
        if version >= 7 {
            let bits = version_bits(version);
            for i in 0..18 {
                let dark = (bits >> i) & 1 == 1;
                let (a, b) = (n - 11 + i % 3, i / 3);
                self.set_function(a, b, dark);
                self.set_function(b, a, dark);
            }
        }
    }

    /// Codeword bits in the two-column zig-zag from the bottom-right corner, skipping the vertical timing pattern.
    fn draw_codewords(&mut self, words: &[u8]) {
        let n = self.size;
        let total = words.len() * 8;
        let mut i = 0;
        let mut right = n as isize - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            let upward = ((right + 1) & 2) == 0;
            for vert in 0..n {
                let y = if upward { n - 1 - vert } else { vert };
                for dx in 0..2 {
                    let x = (right - dx) as usize;
                    if !self.is_function(x, y) && i < total {
                        let dark = words.get(i / 8).is_some_and(|w| (w >> (7 - i % 8)) & 1 == 1);
                        if let Some(m) = self.dark.get_mut(y * n + x) {
                            *m = dark;
                        }
                        i += 1;
                    }
                }
            }
            right -= 2;
        }
    }

    fn apply_mask(&mut self, mask: u8) {
        let n = self.size;
        for y in 0..n {
            for x in 0..n {
                if !self.is_function(x, y) && mask_hit(mask, x, y) {
                    if let Some(m) = self.dark.get_mut(y * n + x) {
                        *m = !*m;
                    }
                }
            }
        }
    }

    /// ISO 18004 penalty score: runs (N1), 2×2 blocks (N2), finder-like patterns (N3) and dark balance (N4).
    fn penalty(&self) -> usize {
        let n = self.size;
        let mut score = 0;
        for horizontal in [true, false] {
            for a in 0..n {
                let line: Vec<bool> = (0..n).map(|b| if horizontal { self.at(b, a) } else { self.at(a, b) }).collect();
                let mut run = 1;
                for b in 1..=n {
                    if b < n && line.get(b) == line.get(b - 1) {
                        run += 1;
                    } else {
                        if run >= 5 {
                            score += 3 + (run - 5);
                        }
                        run = 1;
                    }
                }
                const BEFORE: [bool; 11] = [false, false, false, false, true, false, true, true, true, false, true];
                const AFTER: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
                // The quiet zone around the symbol is light, so a finder-like run at the edge counts too.
                let padded: Vec<bool> = [false; 4].iter().chain(&line).chain(&[false; 4]).copied().collect();
                for window in padded.windows(11) {
                    if window == BEFORE || window == AFTER {
                        score += 40;
                    }
                }
            }
        }
        for y in 0..n.saturating_sub(1) {
            for x in 0..n.saturating_sub(1) {
                let c = self.at(x, y);
                if self.at(x + 1, y) == c && self.at(x, y + 1) == c && self.at(x + 1, y + 1) == c {
                    score += 3;
                }
            }
        }
        let total = n * n;
        let dark = self.dark.iter().filter(|&&d| d).count();
        if total > 0 {
            score += (20 * dark).abs_diff(10 * total) / total * 10;
        }
        score
    }
}

/// Whether mask pattern `mask` flips the module at column `x`, row `y`.
fn mask_hit(mask: u8, x: usize, y: usize) -> bool {
    let (i, j) = (y, x);
    match mask {
        0 => (i + j) % 2 == 0,
        1 => i % 2 == 0,
        2 => j % 3 == 0,
        3 => (i + j) % 3 == 0,
        4 => (i / 2 + j / 3) % 2 == 0,
        5 => (i * j) % 2 + (i * j) % 3 == 0,
        6 => ((i * j) % 2 + (i * j) % 3) % 2 == 0,
        _ => ((i + j) % 2 + (i * j) % 3) % 2 == 0,
    }
}

/// Row/column centres of the alignment patterns at `version` (none at version 1).
fn alignment_centres(version: u8) -> Vec<usize> {
    if version < 2 {
        return Vec::new();
    }
    let v = usize::from(version);
    let count = v / 7 + 2;
    let size = 17 + 4 * v;
    // Evenly spaced from the last centre back towards 6, with an even step; version 32 is the one exception.
    let step = if v == 32 { 26 } else { (v * 4 + count * 2 + 1) / (count * 2 - 2) * 2 };
    let mut centres: Vec<usize> = (0..count - 1).map(|k| size - 7 - k * step).collect();
    centres.push(6);
    centres.reverse();
    centres
}

/// Encode `data` as a QR symbol at `level`.
pub fn encode_qr(data: &str, level: EcLevel) -> Result<Qr, QrError> {
    let (version, words) = codewords(data, level)?;
    let size = 17 + 4 * usize::from(version);
    let mut base = Matrix::new(size);
    base.draw_function_patterns(version);
    base.draw_codewords(&words);
    let mut best: Option<(usize, u8, Matrix)> = None;
    for mask in 0..8u8 {
        let mut m = Matrix { size, dark: base.dark.clone(), function: base.function.clone() };
        m.apply_mask(mask);
        m.draw_format(format_bits(level, mask));
        let score = m.penalty();
        if best.as_ref().is_none_or(|(s, _, _)| score < *s) {
            best = Some((score, mask, m));
        }
    }
    let (_, mask, m) = best.ok_or(QrError::TooLong)?;
    Ok(Qr { version, level, mask, size, modules: m.dark })
}

#[cfg(test)]
#[path = "tests_qr.rs"]
mod tests;
