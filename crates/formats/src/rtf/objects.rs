//! Embedded OLE objects (RTF 1.9.1 "Objects"): `{\object\objemb … {\*\objclass …}{\*\objdata …}
//! {\result …}}`. The `\objdata` hex is an OLE 1.0 object stream (version, format id, class,
//! topic and item names, then the native data, for an embedded OLE2 object its whole compound
//! file). An embedded object whose native data is a compound file is kept on the picture its
//! `\result` shows ([`model::OleObject`]), and written back the same way.

use std::sync::Arc;

use super::model::{self, OleObject};
use super::state::{Dest, MAX_PICT};
use super::{Inline, Reader};

/// The OLE 1.0 version Word writes.
const OLE1_VERSION: u32 = 0x0000_0501;
/// OLE 1.0 format id of an embedded object.
const OLE1_EMBEDDED: u32 = 2;
/// Longest `\objclass` text kept (bytes).
const MAX_CLASS_TEXT: usize = 256;

/// The `\object` group being read.
#[derive(Debug, Default)]
pub(super) struct ObjRead {
    /// The group depth of `\object`.
    pub(super) depth: usize,
    /// `\objemb`: an embedded object (anything else is not kept).
    emb: bool,
    class: String,
    /// `\objw`/`\objh`, twips.
    w: Option<u32>,
    h: Option<u32>,
    data: Vec<u8>,
    half: Option<u8>,
    /// How many inlines the paragraph held when the object started.
    para_len: usize,
}

/// Little-endian reader over an OLE 1.0 stream.
struct Cur<'a>(&'a [u8]);

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = b;
        Some(a)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4)?.try_into().ok().map(u32::from_le_bytes)
    }
    /// A length-prefixed ANSI string (the length counts its trailing NUL; 0 = empty).
    fn name(&mut self) -> Option<String> {
        let n = usize::try_from(self.u32()?).ok()?;
        let b = self.take(n)?;
        let b = b.split(|c| *c == 0).next().unwrap_or_default();
        Some(String::from_utf8_lossy(b).into_owned())
    }
}

/// The class name and native data of an embedded OLE 1.0 object stream whose native data is a
/// compound file; `None` for linked or static objects, other native data and short streams.
pub(super) fn ole1_native(data: &[u8]) -> Option<(String, &[u8])> {
    let mut c = Cur(data);
    let _version = c.u32()?;
    if c.u32()? != OLE1_EMBEDDED {
        return None;
    }
    let class = c.name()?;
    let _topic = c.name()?;
    let _item = c.name()?;
    let n = usize::try_from(c.u32()?).ok()?;
    let native = c.take(n)?;
    native.starts_with(&model::ole_object::COMPOUND_FILE).then_some((class, native))
}

/// The OLE 1.0 stream of an embedded object of class `prog_id` whose native data is `bin`, with
/// a null presentation after it.
pub(super) fn ole1_stream(prog_id: &str, bin: &[u8]) -> Option<Vec<u8>> {
    let class_len = u32::try_from(prog_id.len().checked_add(1)?).ok()?;
    let bin_len = u32::try_from(bin.len()).ok()?;
    let mut v = Vec::new();
    v.try_reserve(bin.len().checked_add(prog_id.len())?.checked_add(40)?).ok()?;
    v.extend(OLE1_VERSION.to_le_bytes());
    v.extend(OLE1_EMBEDDED.to_le_bytes());
    v.extend(class_len.to_le_bytes());
    v.extend(prog_id.as_bytes());
    v.push(0);
    v.extend(0u32.to_le_bytes());
    v.extend(0u32.to_le_bytes());
    v.extend(bin_len.to_le_bytes());
    v.extend(bin);
    v.extend(OLE1_VERSION.to_le_bytes());
    v.extend(0u32.to_le_bytes());
    Some(v)
}

/// The RTF object group around `picture` (a `{\pict …}` group) for `obj`, shown at `w` x `h`
/// points.
pub(super) fn object_group(obj: &OleObject, picture: &str, (w, h): (f32, f32)) -> Option<String> {
    let prog = model::ole_object::prog_id(&obj.prog_id).unwrap_or_else(|| "Package".to_string());
    let data = ole1_stream(&prog, &obj.bin)?;
    let twips = |pt: f32| (f64::from(pt) * 20.0).round().clamp(0.0, f64::from(model::ole_object::MAX_SIZE_TWIPS)) as u32;
    let (ow, oh) = obj.size.unwrap_or((twips(w), twips(h)));
    let mut out = String::new();
    out.try_reserve(data.len().checked_mul(2)?.checked_add(picture.len())?.checked_add(data.len() / 32 + 128)?).ok()?;
    out.push_str(&format!("{{\\object\\objemb\\objw{ow}\\objh{oh}{{\\*\\objclass {prog}}}{{\\*\\objdata\n"));
    for chunk in data.chunks(64) {
        for b in chunk {
            out.push_str(&format!("{b:02x}"));
        }
        out.push('\n');
    }
    out.push_str("}{\\result ");
    out.push_str(picture);
    out.push_str("}}");
    Some(out)
}

impl Reader {
    /// A word of an object group or an equation, read by them (`false`: read as anywhere else).
    pub(super) fn embedded_word(&mut self, w: &str, p: Option<i32>) -> bool {
        match self.st.dest {
            Dest::Math => self.math_word(w, p),
            Dest::Object => self.object_word(w, p),
            _ => false,
        }
    }

    /// The destinations of objects and equations: `\object` and the class and data in it, and
    /// `\mmath` (`super::math`), whose fallback picture is read only when the equation gave
    /// nothing.
    pub(super) fn embedded_destination(&mut self, w: &str) -> Option<Dest> {
        match (w, self.st.dest) {
            ("object", _) => {
                self.begin_object();
                Some(Dest::Object)
            }
            ("objclass", Dest::Object) => Some(Dest::ObjClass),
            ("objdata", Dest::Object) => Some(Dest::ObjData),
            ("objdata", _) => Some(Dest::Skip),
            ("mmath", Dest::Body) if self.math.is_none() => {
                self.begin_math();
                Some(Dest::Math)
            }
            ("mmathPict", Dest::Body) => Some(if std::mem::take(&mut self.math_pict) { Dest::Body } else { Dest::Skip }),
            _ => None,
        }
    }

    /// The bytes of a `\binN`: picture or object data.
    pub(super) fn bin_data(&mut self, data: &[u8]) {
        match self.st.dest {
            Dest::Pict if self.pict_hex.len().saturating_add(data.len()) <= MAX_PICT => self.pict_hex.extend_from_slice(data),
            Dest::ObjData => self.object_bin(data),
            _ => {}
        }
    }

    /// `\object` starts: what it says is collected until its group ends.
    pub(super) fn begin_object(&mut self) {
        if self.obj.is_none() {
            self.obj = Some(Box::new(ObjRead { depth: self.depth(), para_len: self.para.inlines.len(), ..Default::default() }));
        }
    }

    /// A word of the object group itself (`\objemb`, `\objw`…).
    pub(super) fn object_word(&mut self, w: &str, p: Option<i32>) -> bool {
        let depth = self.depth();
        let Some(o) = self.obj.as_deref_mut().filter(|o| o.depth == depth) else { return false };
        let twips = p.and_then(|v| u32::try_from(v).ok()).filter(|v| *v > 0 && *v <= model::ole_object::MAX_SIZE_TWIPS);
        match w {
            "objemb" => o.emb = true,
            "objlink" | "objautlink" | "objsub" | "objpub" | "objicemb" | "objhtml" | "objocx" => o.emb = false,
            "objw" => o.w = twips,
            "objh" => o.h = twips,
            _ => return false,
        }
        true
    }

    /// Text of `{\*\objclass …}` or `{\*\objdata …}`.
    pub(super) fn object_text(&mut self, s: &str) {
        let dest = self.st.dest;
        let Some(o) = self.obj.as_deref_mut() else { return };
        if dest == Dest::ObjClass {
            if o.class.len() + s.len() <= MAX_CLASS_TEXT {
                o.class.push_str(s);
            }
            return;
        }
        for b in s.bytes() {
            let v = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => continue,
            };
            match o.half.take() {
                Some(h) if o.data.len() < MAX_PICT => o.data.push((h << 4) | v),
                Some(_) => {}
                None => o.half = Some(v),
            }
        }
    }

    /// Bytes of a `\binN` inside `{\*\objdata …}`.
    fn object_bin(&mut self, data: &[u8]) {
        if let Some(o) = self.obj.as_deref_mut()
            && o.data.len().saturating_add(data.len()) <= MAX_PICT
        {
            o.data.extend_from_slice(data);
        }
    }

    /// The object group ended (the group depth fell below its start): an embedded object whose
    /// native data is a compound file is kept on the one picture its result showed.
    pub(super) fn end_object(&mut self) {
        let depth = self.depth();
        if !self.obj.as_ref().is_some_and(|o| depth < o.depth) {
            return;
        }
        let Some(o) = self.obj.take() else { return };
        if !o.emb {
            return;
        }
        let Some((class, native)) = ole1_native(&o.data) else { return };
        let Some(prog_id) = model::ole_object::prog_id(o.class.trim()).or_else(|| model::ole_object::prog_id(&class)) else {
            return self.attach_object(&o, "Package".to_string(), native);
        };
        self.attach_object(&o, prog_id, native);
    }

    fn attach_object(&mut self, o: &ObjRead, prog_id: String, native: &[u8]) {
        let added = self.para.inlines.get(o.para_len..).unwrap_or_default();
        if added.iter().filter(|i| matches!(i, Inline::Image(_))).count() != 1 {
            return;
        }
        let Some(Inline::Image(img)) = self.para.inlines.iter_mut().skip(o.para_len).find(|i| matches!(i, Inline::Image(_))) else { return };
        let size = o.w.zip(o.h);
        img.ole = Some(Arc::new(OleObject { prog_id, bin: Arc::new(native.to_vec()), size }));
    }
}
