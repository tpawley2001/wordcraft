//! WordCraft metafiles: reads Windows Metafiles (WMF), Enhanced Metafiles (EMF) and QuickDraw
//! pictures (PICT) into a neutral vector model of filled and stroked paths, RGBA bitmaps and text
//! runs, in a picture frame with y down.
//!
//! The reader is pure Rust over byte slices (no file system), so it builds for wasm. Every read is
//! bounds-checked and every count is capped; hostile input yields a shorter picture or an [`Error`],
//! never a panic.
//!
//! Records follow MS-WMF and MS-EMF, and PICT opcodes Apple's *Imaging With QuickDraw*. Records
//! outside the supported set are skipped.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod bytes;
mod canvas;
mod dib;
mod emf;
mod geom;
mod pict;
mod place;
mod size;
mod wmf;
mod wmf_text;

#[cfg(test)]
mod emf_face_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod wmf_text_tests;

use bytes::Bytes;
use std::sync::Arc;

use canvas::{Raw, RawText};
use geom::{Op, P};
pub use pict::{is_pict, parse as parse_pict};
pub use place::bez_path;
pub use place::{MAX_BITMAP_SIDE, PlacedItem, TextLayout, crop_window, frame_window};
pub use size::size;

/// Items kept from one file. Past the cap the parse stops and keeps what it has.
pub(crate) const MAX_ITEMS: usize = 200_000;
/// Object table slots (WMF handles, EMF object indices).
pub(crate) const MAX_OBJECTS: usize = 4096;
/// Largest bitmap in pixels (about 40 megapixels, 160 MB of RGBA).
pub(crate) const MAX_PIXELS: usize = 40_000_000;
/// DC save-stack depth.
pub(crate) const MAX_STACK: usize = 1024;
/// Points in one open path bracket.
pub(crate) const MAX_PATH_OPS: usize = 2_000_000;
/// Bytes of path ops and pixels kept from one file (about 256 MB).
pub(crate) const MAX_BYTES: usize = 256 * 1024 * 1024;

/// A parsed metafile. Items use coordinates in `0..width` and `0..height`, y down.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Picture {
    /// Size of the drawing in its own units: points for placeable WMF, EMF and PICT (from the frame),
    /// device or logical units otherwise.
    pub width: f32,
    pub height: f32,
    pub items: Vec<Item>,
    /// Records the reader knows but does not draw, or could not read (PICT).
    pub skipped_records: u32,
    /// The picture ended early (cut short, or past a limit), so what follows is missing (PICT).
    pub truncated: bool,
    /// Images left out: undecodable, compressed in an unsupported way, or past a budget (PICT).
    pub dropped_images: u32,
    /// Clip regions left out or cut to the rectangle limit (PICT).
    pub ignored_clips: u32,
    /// Drawing modes other than copy, drawn as copy (PICT).
    pub unplayed_raster_ops: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// A filled and/or stroked path, in picture coordinates.
    Path {
        segs: Vec<Seg>,
        fill: Option<[u8; 4]>,
        /// Colour and width in picture units.
        stroke: Option<([u8; 4], f32)>,
        even_odd: bool,
        /// The clip region: the union of these `[x0, y0, x1, y1]` rectangles (picture units) shows.
        region: Option<Vec<[f32; 4]>>,
    },
    /// A path filled with `tile` repeated from the picture origin, one tile pixel to one picture unit.
    Pattern { segs: Vec<Seg>, even_odd: bool, tile: Arc<Tile>, region: Option<Vec<[f32; 4]>> },
    /// A bitmap stretched into `rect` = `[x, y, w, h]` (picture units), RGBA8 rows top-down.
    Bitmap { rect: [f32; 4], width: u32, height: u32, rgba: Vec<u8>, region: Option<Vec<[f32; 4]>> },
    /// A run of text; the renderers shape it with the named font (see [`Text::layout`]).
    Text(Text),
}

/// A pattern's pixels: RGBA8 rows top-down.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Tile {
    /// The mean colour of the tile's pixels (opaque): what a renderer that cannot tile paints.
    pub fn average(&self) -> [u8; 4] {
        let px = self.rgba.as_chunks::<4>().0;
        let n = px.len().max(1) as f64;
        let mut sum = [0.0f64; 3];
        for p in px {
            for (s, c) in sum.iter_mut().zip(p) {
                *s += f64::from(*c);
            }
        }
        let [r, g, b] = sum.map(|v| (v / n).round().clamp(0.0, 255.0) as u8);
        [r, g, b, 255]
    }
}

/// A text run's font as a logical font: the face name, the height in picture units (negative: the
/// em size; positive: the cell height) and the weight (400 regular, 700 bold).
#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    pub family: String,
    pub height: f32,
    pub weight: u16,
}

impl Font {
    /// The face name.
    pub fn as_str(&self) -> &str {
        &self.family
    }
}

/// A text run, in picture units.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub text: String,
    /// The reference point that `halign` and `valign` refer to.
    pub x: f32,
    pub y: f32,
    /// Font height: the em size, or the cell height (ascent + descent) when `cell` is set.
    pub size: f32,
    pub cell: bool,
    pub font: Font,
    pub bold: bool,
    pub italic: bool,
    pub color: [u8; 4],
    /// Baseline direction in radians, clockwise from +x (y down).
    pub angle: f32,
    pub halign: HAlign,
    pub valign: VAlign,
    /// Advance of each character along the baseline; empty when the font's own advances apply.
    pub dx: Vec<f32>,
    /// The run's own space (the reference point at the origin, the baseline along +x) to picture
    /// units, `[a, b, c, d, e, f]` as in `x' = a·x + c·y + e`: the angle and the reference point.
    pub transform: [f32; 6],
}

/// Where the reference point sits along the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

/// Where the reference point sits across the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Baseline,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum Error {
    #[error("not a WMF or EMF file")]
    NotMetafile,
    #[error("not a PICT file")]
    NotPict,
    #[error("metafile header is truncated or invalid")]
    BadHeader,
    #[error("metafile has no readable records")]
    NoRecords,
}

/// The picture frame in device units (`rect` = `[x, y, w, h]`) and, when the file states one, its
/// size in picture units.
pub(crate) struct Frame {
    pub rect: [f64; 4],
    pub size: Option<(f64, f64)>,
}

/// Parses a WMF (placeable or plain), an EMF or a QuickDraw PICT (version 1 or 2, with or without
/// the 512 bytes of a PICT file's application data). WMF and EMF are tried first.
pub fn parse(bytes: &[u8]) -> Result<Picture, Error> {
    let b = Bytes(bytes);
    let (cv, frame) = if emf::is_emf(b) {
        emf::parse(b)?
    } else if wmf::is_wmf(b) {
        wmf::parse(b)?
    } else if pict::is_pict(bytes) {
        return pict::parse(bytes);
    } else {
        return Err(Error::NotMetafile);
    };
    Ok(build(cv.items, frame))
}

/// True when the bytes start like a WMF (placeable or plain header), an EMF or a PICT.
pub fn is_metafile(bytes: &[u8]) -> bool {
    let b = Bytes(bytes);
    emf::is_emf(b) || wmf::is_wmf(b) || pict::is_pict(bytes)
}

/// Maps device-space output into the picture frame. Without a usable frame the frame is the bounding
/// box of the drawing, so the origin is still the top-left of what was drawn.
pub(crate) fn build(raw: Vec<Raw>, frame: Option<Frame>) -> Picture {
    let frame = frame.filter(|f| f.rect.iter().all(|v| v.is_finite()) && f.rect[2] > 0.0 && f.rect[3] > 0.0);
    let (rect, size) = match frame {
        Some(f) => (f.rect, f.size.unwrap_or((f.rect[2], f.rect[3]))),
        None => match bbox(&raw) {
            Some([x0, y0, x1, y1]) => ([x0, y0, x1 - x0, y1 - y0], (x1 - x0, y1 - y0)),
            None => return Picture::default(),
        },
    };
    let sx = if rect[2] > 0.0 { size.0 / rect[2] } else { 1.0 };
    let sy = if rect[3] > 0.0 { size.1 / rect[3] } else { 1.0 };
    let tf = move |p: P| ((p.0 - rect[0]) * sx, (p.1 - rect[1]) * sy);
    let stroke_scale = (sx + sy) / 2.0;
    // No stroke is wider than the picture's diagonal: anything wider is a mapping artefact.
    let diag = size.0.hypot(size.1);
    // A clip region maps like the points; a rectangle that is not finite there is left out.
    let clip = move |region: Option<Vec<[f64; 4]>>| {
        region.map(|rects| {
            rects
                .into_iter()
                .filter_map(|[x0, y0, x1, y1]| {
                    let (a, b) = (tf((x0, y0)), tf((x1, y1)));
                    Some([f(a.0.min(b.0))?, f(a.1.min(b.1))?, f(a.0.max(b.0))?, f(a.1.max(b.1))?])
                })
                .collect::<Vec<_>>()
        })
    };
    let items = raw.into_iter().filter_map(|r| match r {
        Raw::Path { ops, fill, stroke, even_odd, region } => {
            let segs = ops.iter().map(|op| seg(op, tf)).collect::<Option<Vec<Seg>>>()?;
            if segs.len() < 2 {
                return None;
            }
            let stroke = stroke.and_then(|(c, w)| Some((c, f((w * stroke_scale).min(diag))?)));
            Some(Item::Path { segs, fill, stroke, even_odd, region: clip(region) })
        }
        Raw::Pattern { ops, even_odd, tile, region } => {
            let segs = ops.iter().map(|op| seg(op, tf)).collect::<Option<Vec<Seg>>>()?;
            (segs.len() >= 2).then(|| Item::Pattern { segs, even_odd, tile, region: clip(region) })
        }
        Raw::Bitmap { rect: r, img, region } => {
            let (x, y) = tf((r[0], r[1]));
            let rect = [f(x)?, f(y)?, f(r[2] * sx)?, f(r[3] * sy)?];
            Some(Item::Bitmap { rect, width: img.w as u32, height: img.h as u32, rgba: img.px, region: clip(region) })
        }
        Raw::Text(t) => text_item(t, tf, sx, sy),
    });
    let items = items.collect();
    Picture { width: f(size.0).unwrap_or(0.0), height: f(size.1).unwrap_or(0.0), items, ..Picture::default() }
}

/// A device-space text run mapped into the picture: the reference point through `tf`, lengths by the
/// frame scale. TA_* flags become the alignment.
fn text_item(t: RawText, tf: impl Fn(P) -> P, sx: f64, sy: f64) -> Option<Item> {
    let (x, y) = tf(t.origin);
    let halign = match t.align & 6 {
        2 => HAlign::Right,
        6 => HAlign::Center,
        _ => HAlign::Left,
    };
    let valign = match t.align & 24 {
        8 => VAlign::Bottom,
        24 => VAlign::Baseline,
        _ => VAlign::Top,
    };
    let dx = t.dx.iter().map(|d| f(d * sx.abs())).collect::<Option<Vec<f32>>>()?;
    let size = f(t.size * sy.abs()).filter(|s| *s > 0.0)?;
    let (x, y, angle) = (f(x)?, f(y)?, f(t.angle).unwrap_or(0.0));
    let (sin, cos) = angle.sin_cos();
    Some(Item::Text(Text {
        text: t.text,
        x,
        y,
        size,
        cell: t.cell,
        font: Font { family: t.font, height: if t.cell { size } else { -size }, weight: if t.bold { 700 } else { 400 } },
        bold: t.bold,
        italic: t.italic,
        color: t.color,
        angle,
        halign,
        valign,
        dx,
        transform: [cos, sin, -sin, cos, x, y],
    }))
}

fn f(v: f64) -> Option<f32> {
    let v = v as f32;
    v.is_finite().then_some(v)
}

fn seg(op: &Op, tf: impl Fn(P) -> P) -> Option<Seg> {
    let pt = |p: P| {
        let (x, y) = tf(p);
        Some((f(x)?, f(y)?))
    };
    Some(match *op {
        Op::M(p) => {
            let (x, y) = pt(p)?;
            Seg::Move(x, y)
        }
        Op::L(p) => {
            let (x, y) = pt(p)?;
            Seg::Line(x, y)
        }
        Op::C(a, b, c) => {
            let (x1, y1) = pt(a)?;
            let (x2, y2) = pt(b)?;
            let (x3, y3) = pt(c)?;
            Seg::Cubic(x1, y1, x2, y2, x3, y3)
        }
        Op::Z => Seg::Close,
    })
}

/// Bounding box `[x0, y0, x1, y1]` over the finite points of the output.
fn bbox(raw: &[Raw]) -> Option<[f64; 4]> {
    let mut b: Option<[f64; 4]> = None;
    let mut grow = |p: P| {
        if p.0.is_finite() && p.1.is_finite() {
            b = Some(match b {
                None => [p.0, p.1, p.0, p.1],
                Some([x0, y0, x1, y1]) => [x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1)],
            });
        }
    };
    for r in raw {
        match r {
            Raw::Path { ops, .. } | Raw::Pattern { ops, .. } => {
                for op in ops {
                    match *op {
                        Op::M(p) | Op::L(p) => grow(p),
                        Op::C(a, c, d) => {
                            grow(a);
                            grow(c);
                            grow(d);
                        }
                        Op::Z => {}
                    }
                }
            }
            Raw::Bitmap { rect, .. } => {
                grow((rect[0], rect[1]));
                grow((rect[0] + rect[2], rect[1] + rect[3]));
            }
            Raw::Text(t) => grow(t.origin),
        }
    }
    b
}
