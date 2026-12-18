//! Pembungkus tipis atas quick-xml: kejadian sederhana dengan nama lokal (tanpa prefiks).
//!
//! Dengan ini modul docx/pptx/xlsx tidak bergantung pada detail API quick-xml
//! (entitas datang sebagai kejadian terpisah, atribut perlu dinormalisasi).

use kit_core::error::KitError;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

pub struct Tag {
    /// Nama lokal tanpa prefiks namespace (`w:p` -> `p`).
    pub name: String,
    /// (nama kualifikasi, nilai), mis. `("r:id", "rId2")`
    attrs: Vec<(String, String)>,
}

impl Tag {
    /// Nilai atribut menurut nama lokal (`w:val` -> `val`).
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.rsplit(':').next() == Some(key))
            .map(|(_, v)| v.as_str())
    }

    /// Nilai atribut menurut nama kualifikasi penuh (`r:id`), untuk nama lokal yang bentrok.
    pub fn attr_q(&self, qname: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == qname)
            .map(|(_, v)| v.as_str())
    }
}

pub enum Ev {
    Start(Tag),
    Empty(Tag),
    End(String),
    Text(String),
}

pub struct Events<'a> {
    reader: Reader<&'a [u8]>,
    what: &'a str,
}

impl<'a> Events<'a> {
    pub fn new(bytes: &'a [u8], what: &'a str) -> Self {
        Self {
            reader: Reader::from_reader(bytes),
            what,
        }
    }

    pub fn next_event(&mut self) -> Result<Option<Ev>, KitError> {
        loop {
            let ev = self
                .reader
                .read_event()
                .map_err(|e| KitError::input(format!("bad xml in {}: {e}", self.what)))?;
            return Ok(Some(match ev {
                Event::Start(e) => Ev::Start(tag(&e)),
                Event::Empty(e) => Ev::Empty(tag(&e)),
                Event::End(e) => Ev::End(e.local_name().as_ref().to_string()),
                Event::Text(t) => Ev::Text(t.xml10_content().into_owned()),
                Event::CData(c) => Ev::Text(c.xml10_content().into_owned()),
                Event::GeneralRef(r) => match resolve_ref(&r) {
                    Some(c) => Ev::Text(c.to_string()),
                    None => continue,
                },
                Event::Eof => return Ok(None),
                _ => continue,
            }));
        }
    }
}

fn tag(e: &BytesStart) -> Tag {
    let attrs = e
        .attributes()
        .filter_map(Result::ok)
        .map(|a| {
            let key = a.key.as_ref().to_string();
            let val = a
                .normalized_value(XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| a.value.to_string());
            (key, val)
        })
        .collect();
    Tag {
        name: e.local_name().as_ref().to_string(),
        attrs,
    }
}

fn resolve_ref(r: &quick_xml::events::BytesRef) -> Option<char> {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return Some(c);
    }
    match &**r {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(xml: &str) -> String {
        let mut ev = Events::new(xml.as_bytes(), "t");
        let mut out = String::new();
        while let Some(e) = ev.next_event().unwrap() {
            match e {
                Ev::Start(t) => out.push_str(&format!("<{}", t.name)),
                Ev::Empty(t) => out.push_str(&format!("<{}/{:?}", t.name, t.attr("val"))),
                Ev::End(n) => out.push_str(&format!(">{n}")),
                Ev::Text(s) => out.push_str(&s),
            }
        }
        out
    }

    #[test]
    fn strips_prefixes_and_resolves_entities() {
        let s = collect(r#"<w:p><w:t>a &amp; b &lt; c &#65;</w:t><w:x w:val="1&amp;2"/></w:p>"#);
        assert_eq!(s, "<p<ta & b < c A>t<x/Some(\"1&2\")>p");
    }

    #[test]
    fn malformed_xml_is_input_error() {
        let mut ev = Events::new(b"<a><b></a>", "word/document.xml");
        let err = loop {
            match ev.next_event() {
                Err(e) => break e,
                Ok(None) => panic!("expected error"),
                Ok(Some(_)) => {}
            }
        };
        assert_eq!(err.code, 2);
        assert!(err.msg.contains("word/document.xml"));
    }
}
