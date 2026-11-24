//! Base64 picture data whose last character carries nonzero unused ("padding") bits opens, as in
//! Word (#7357): Word 2003 XML `w:binData` and Flat OPC `pkg:binaryData`. Hand-written samples.

use base64::Engine as _;
use wordcraft_doc::{Document, InlineObject};
use wordcraft_docx::read_xml;

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// A small PNG of `n`×`n` pixels whose length is not a multiple of 3, so its base64 has padding
/// and therefore unused bits in the last data character.
fn png(seed: u8) -> Vec<u8> {
    for n in 2..40u32 {
        let img = image::RgbaImage::from_fn(n, n, |x, y| image::Rgba([x as u8 * 40, y as u8 * 30, seed, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        let bytes = out.into_inner();
        if bytes.len() % 3 != 0 {
            return bytes;
        }
    }
    unreachable!("some size gives a length that is not a multiple of 3")
}

fn canonical(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The same bytes spelled with the lowest unused bit of the last data character set
/// (e.g. `...RK5CYII=` -> `...RK5CYIJ=`).
fn nonzero_bits(bytes: &[u8]) -> String {
    let b64 = canonical(bytes);
    let data_len = b64.trim_end_matches('=').len();
    assert!(data_len < b64.len(), "the sample must be padded");
    let mut v = b64.into_bytes();
    let last = v[data_len - 1];
    let idx = ALPHABET.iter().position(|&c| c == last).unwrap();
    assert_eq!(idx & 1, 0, "the canonical spelling has zero unused bits");
    v[data_len - 1] = ALPHABET[idx | 1];
    let out = String::from_utf8(v).unwrap();
    assert_ne!(out, canonical(bytes));
    out
}

fn media(doc: &Document) -> Vec<Vec<u8>> {
    let mut m: Vec<Vec<u8>> = doc.media.values().map(|x| x.to_vec()).collect();
    m.sort();
    m
}

fn images(doc: &Document) -> usize {
    doc.body.iter().filter_map(|b| b.as_para()).flat_map(|p| p.objects.iter()).filter(|o| matches!(o, InlineObject::Image { .. })).count()
}

/// A Word 2003 XML document with one paragraph per picture; each picture's `w:binData` holds the
/// given text as written.
fn wordml_2003(datas: &[&str]) -> String {
    let mut body = String::new();
    for (i, d) in datas.iter().enumerate() {
        body.push_str(&format!(
            r##"<w:p><w:r><w:t>Before {i}</w:t></w:r><w:r><w:pict><w:binData w:name="wordml://0200000{i}.png">{d}</w:binData><v:shape id="_x0000_i10{i}" type="#_x0000_t75" style="width:24pt;height:24pt"><v:imagedata src="wordml://0200000{i}.png" o:title="p{i}"/></v:shape></w:pict></w:r></w:p>"##
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<w:wordDocument xmlns:w="http://schemas.microsoft.com/office/word/2003/wordml" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:wx="http://schemas.microsoft.com/office/word/2003/auxHint">
  <w:body><wx:sect>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></wx:sect></w:body>
</w:wordDocument>"#
    )
}

/// A Flat OPC package of one paragraph with a picture whose `pkg:binaryData` holds `data`.
fn flat_opc(data: &str) -> String {
    format!(
        r#"<pkg:package xmlns:pkg="http://schemas.microsoft.com/office/2006/xmlPackage" xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <pkg:part pkg:name="/_rels/.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml"><pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships></pkg:xmlData></pkg:part>
  <pkg:part pkg:name="/word/_rels/document.xml.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml"><pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/dot.png"/></Relationships></pkg:xmlData></pkg:part>
  <pkg:part pkg:name="/word/document.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"><pkg:xmlData><w:document xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:v="urn:schemas-microsoft-com:vml"><w:body><w:p><w:r><w:t>Seed</w:t></w:r><w:r><w:pict><v:shape style="width:24pt;height:12pt"><v:imagedata r:id="rId6"/></v:shape></w:pict></w:r></w:p></w:body></w:document></pkg:xmlData></pkg:part>
  <pkg:part pkg:name="/word/media/dot.png" pkg:contentType="image/png" pkg:compression="store"><pkg:binaryData>{data}</pkg:binaryData></pkg:part>
</pkg:package>"#
    )
}

/// Two pictures in one Word 2003 XML file, one spelled canonically and one with nonzero unused
/// bits: both open, with the same bytes as their canonical decode (#7357).
#[test]
fn word_2003_xml_pictures_with_nonzero_padding_bits_open() {
    let (a, b) = (png(10), png(200));
    let doc = read_xml(wordml_2003(&[&canonical(&a), &nonzero_bits(&b)]).as_bytes()).unwrap();
    let mut want = vec![a, b];
    want.sort();
    assert_eq!(media(&doc), want);
    assert_eq!(images(&doc), 2);
}

/// The same without the `=` padding, and with line breaks inside the base64 as Word writes it.
#[test]
fn word_2003_xml_unpadded_and_wrapped_base64_with_nonzero_bits_opens() {
    let a = png(77);
    let odd = nonzero_bits(&a);
    let unpadded = odd.trim_end_matches('=').to_string();
    let wrapped = odd.as_bytes().chunks(76).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("\r\n");
    for data in [unpadded, wrapped] {
        let doc = read_xml(wordml_2003(&[&data]).as_bytes()).unwrap();
        assert_eq!(media(&doc), vec![a.clone()], "{data}");
        assert_eq!(images(&doc), 1);
    }
}

/// A Flat OPC binary part with nonzero unused bits opens (it made the whole file fail before).
#[test]
fn flat_opc_binary_part_with_nonzero_padding_bits_opens() {
    let a = png(5);
    let doc = read_xml(flat_opc(&nonzero_bits(&a)).as_bytes()).unwrap();
    assert_eq!(media(&doc), vec![a]);
    assert_eq!(images(&doc), 1);
}

/// Data that is not base64 at all is still refused: a Word 2003 XML picture is skipped (the text
/// stays), a Flat OPC part is an error.
#[test]
fn data_that_is_not_base64_is_still_refused() {
    let doc = read_xml(wordml_2003(&["%%%"]).as_bytes()).unwrap();
    assert!(doc.media.is_empty());
    assert_eq!(doc.body.iter().filter_map(|b| b.as_para()).next().unwrap().plain_text().trim(), "Before 0");
    assert!(read_xml(flat_opc("!!!not base64").as_bytes()).is_err());
    let good = canonical(&png(9));
    let (head, tail) = good.split_at(good.len() / 2);
    assert!(read_xml(flat_opc(&format!("{head}*{tail}")).as_bytes()).is_err());
}
