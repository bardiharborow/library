//! A small XML tree, for records that easily fit in memory.

use std::ops::Range;

use anyhow::{Context, bail, ensure};
use quick_xml::{Reader, events::Event};

/// Deeper than any real record, but shallow enough that dropping the tree can't overflow the stack.
const MAX_DEPTH: usize = 64;

/// Names have no namespace prefix.
#[derive(Debug, Default)]
pub struct Element {
    pub name: String,
    attributes: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// The text directly inside this element
    pub text: String,
    /// Where the element is in the document
    pub span: Range<usize>,
}

impl Element {
    pub fn parse(xml: &str) -> anyhow::Result<Self> {
        let xml = xml.trim_start_matches('\u{feff}');
        let mut reader = Reader::from_str(xml);
        // The first is the document itself.
        let mut open = vec![Self::default()];
        loop {
            let start = position(&reader)?;
            let event = reader.read_event().context("invalid XML")?;
            let end = position(&reader)?;
            match event {
                Event::Start(tag) => {
                    ensure!(open.len() < MAX_DEPTH, "XML is nested too deeply");
                    open.push(Self::from_tag(&tag, start..end)?);
                }
                Event::Empty(tag) => {
                    let element = Self::from_tag(&tag, start..end)?;
                    innermost(&mut open)?.children.push(element);
                }
                Event::End(_) => {
                    let mut element = open.pop().context("unexpected end tag")?;
                    element.span.end = end;
                    innermost(&mut open)?.children.push(element);
                }
                Event::Text(text) => innermost(&mut open)?.text.push_str(&text.xml10_content()),
                Event::CData(text) => innermost(&mut open)?.text.push_str(&text.xml10_content()),
                Event::GeneralRef(reference) => {
                    let text = &mut innermost(&mut open)?.text;
                    if let Some(c) = reference.resolve_char_ref().context("invalid XML")? {
                        text.push(c);
                    } else {
                        // Other entities need a DTD, which is never loaded.
                        text.push(match reference.xml10_content().as_ref() {
                            "amp" => '&',
                            "lt" => '<',
                            "gt" => '>',
                            "quot" => '"',
                            "apos" => '\'',
                            _ => bail!("unknown XML entity"),
                        });
                    }
                }
                Event::Eof => break,
                Event::Decl(_) | Event::PI(_) | Event::Comment(_) | Event::DocType(_) => {}
            }
        }
        let mut document = open.pop().context("missing root element")?;
        ensure!(open.is_empty(), "XML ends too early");
        document.children.pop().context("missing root element")
    }

    fn from_tag(tag: &quick_xml::events::BytesStart, span: Range<usize>) -> anyhow::Result<Self> {
        let mut element = Self {
            name: tag.local_name().as_ref().to_owned(),
            span,
            ..Self::default()
        };
        for attribute in tag.attributes() {
            let attribute = attribute.context("invalid XML attribute")?;
            element.attributes.push((
                attribute.key.local_name().as_ref().to_owned(),
                attribute
                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .context("invalid XML attribute")?
                    .into_owned(),
            ));
        }
        Ok(element)
    }

    /// An attribute's value, or nothing if it is missing.
    pub fn attribute(&self, name: &str) -> &str {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map_or("", |(_, value)| value)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// Every element with this name, including nested ones and possibly this one.
    pub fn find_all<'a>(&'a self, name: &str) -> Vec<&'a Self> {
        let mut found = Vec::new();
        self.collect(name, &mut found);
        found
    }

    fn collect<'a>(&'a self, name: &str, found: &mut Vec<&'a Self>) {
        if self.name == name {
            found.push(self);
        }
        for child in &self.children {
            child.collect(name, found);
        }
    }
}

fn innermost(open: &mut [Element]) -> anyhow::Result<&mut Element> {
    open.last_mut().context("unexpected end tag")
}

fn position(reader: &Reader<&[u8]>) -> anyhow::Result<usize> {
    usize::try_from(reader.buffer_position()).context("XML is too long")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_have_text_attributes_and_a_position() {
        let xml = r#"<?xml version="1.0"?><a:r xmlns:a="x"><b c="1 &amp; 2">x &lt; <![CDATA[&]]>&#65;</b><b/></a:r>"#;
        let root = Element::parse(xml).unwrap();
        assert_eq!(root.name, "r");
        assert_eq!(root.find_all("b").len(), 2);
        let b = &root.children[0];
        assert_eq!(b.text, "x < &A");
        assert_eq!(b.attribute("c"), "1 & 2");
        assert_eq!(b.attribute("missing"), "");
        let original = xml.get(b.span.clone()).unwrap();
        assert!(original.starts_with("<b c="));
        assert!(original.ends_with("&#65;</b>"));
    }

    #[test]
    fn bad_documents_are_errors() {
        for xml in [
            "",
            "<a>",
            "<a></b>",
            "</a>",
            "<a>&custom;</a>",
            &"<a>".repeat(100_000),
        ] {
            assert!(Element::parse(xml).is_err());
        }
        let nested = |depth| format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
        assert!(Element::parse(&nested(MAX_DEPTH - 1)).is_ok());
        assert!(Element::parse(&nested(MAX_DEPTH)).is_err());
    }
}
