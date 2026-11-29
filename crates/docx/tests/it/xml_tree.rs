//! A small XML element tree for tests that read a saved part, edit it and write it back. Names,
//! attribute values and text are kept as written (escaped, with their prefixes), so a part
//! written back reads the same.
use quick_xml::events::Event;

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    El(El),
    /// Text or a CDATA section, as written.
    Raw(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct El {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl El {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// The child elements, in order.
    pub fn elements(&self) -> impl Iterator<Item = &El> {
        self.children.iter().filter_map(|n| match n {
            Node::El(e) => Some(e),
            Node::Raw(_) => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut El> {
        self.children.iter_mut().filter_map(|n| match n {
            Node::El(e) => Some(e),
            Node::Raw(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&El> {
        self.elements().find(|e| e.name == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut El> {
        self.elements_mut().find(|e| e.name == name)
    }

    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a El> + 'a {
        self.elements().filter(move |e| e.name == name)
    }

    /// The first descendant named `name`, depth first.
    pub fn find(&self, name: &str) -> Option<&El> {
        self.elements().find_map(|e| if e.name == name { Some(e) } else { e.find(name) })
    }

    /// Every descendant named `name`, depth first (not inside a match).
    pub fn find_all<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a El> {
        let mut out = Vec::new();
        for e in self.elements() {
            if e.name == name {
                out.push(e);
            } else {
                out.extend(e.find_all(name));
            }
        }
        out.into_iter()
    }

    pub fn push(&mut self, child: El) {
        self.children.push(Node::El(child));
    }

    /// The element as a standalone part.
    pub fn to_xml(&self) -> String {
        let mut out = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (k, v) in &self.attrs {
            out.push_str(&format!(r#" {k}="{v}""#));
        }
        if self.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for n in &self.children {
            match n {
                Node::El(e) => e.write(out),
                Node::Raw(t) => out.push_str(t),
            }
        }
        out.push_str(&format!("</{}>", self.name));
    }
}

fn start(e: &quick_xml::events::BytesStart) -> El {
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let attrs = e.attributes().with_checks(false).flatten().map(|a| (text(a.key.as_ref()), text(&a.value))).collect();
    El { name: text(e.name().as_ref()), attrs, children: Vec::new() }
}

/// The root element of `bytes`.
pub fn parse(bytes: &[u8]) -> Result<El, String> {
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let mut stack: Vec<El> = Vec::new();
    let mut buf = Vec::new();
    let add = |stack: &mut Vec<El>, node: Node| -> Option<El> {
        match stack.last_mut() {
            Some(parent) => {
                parent.children.push(node);
                None
            }
            None => match node {
                Node::El(e) => Some(e),
                Node::Raw(_) => None,
            },
        }
    };
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf).map_err(|e| e.to_string())? {
            Event::Start(e) => stack.push(start(&e)),
            Event::Empty(e) => {
                if let Some(root) = add(&mut stack, Node::El(start(&e))) {
                    return Ok(root);
                }
            }
            Event::End(_) => {
                let el = stack.pop().ok_or("an end tag without a start")?;
                if let Some(root) = add(&mut stack, Node::El(el)) {
                    return Ok(root);
                }
            }
            Event::Text(t) => {
                add(&mut stack, Node::Raw(String::from_utf8_lossy(t.as_ref()).into_owned()));
            }
            Event::GeneralRef(r) => {
                add(&mut stack, Node::Raw(format!("&{};", String::from_utf8_lossy(r.as_ref()))));
            }
            Event::CData(c) => {
                add(&mut stack, Node::Raw(format!("<![CDATA[{}]]>", String::from_utf8_lossy(c.as_ref()))));
            }
            Event::Eof => return Err("no root element".into()),
            _ => {}
        }
    }
}
