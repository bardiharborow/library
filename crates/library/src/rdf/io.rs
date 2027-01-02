//! Files in RDF formats.

use std::str::FromStr;

use oxrdf::{Dataset, Graph, GraphName, Quad, Triple, dataset::CanonicalizationAlgorithm};
use oxrdfio::{
    JsonLdProfileSet, RdfFormat, RdfParseError, RdfParser, RdfSerializer, RdfSyntaxError,
};
use serde::Serialize;

use super::PREFIXES;

/// More than any description needs. Larger sets are split, or loaded by a job.
pub const MAX_QUADS: usize = 500_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Turtle,
    RdfXml,
    JsonLd,
    TriG,
    NQuads,
}

impl Format {
    pub const ALL: [Self; 5] = [
        Self::Turtle,
        Self::RdfXml,
        Self::JsonLd,
        Self::TriG,
        Self::NQuads,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Turtle => "turtle",
            Self::RdfXml => "rdfxml",
            Self::JsonLd => "jsonld",
            Self::TriG => "trig",
            Self::NQuads => "nquads",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Turtle => "Turtle",
            Self::RdfXml => "RDF/XML",
            Self::JsonLd => "JSON-LD",
            Self::TriG => "TriG",
            Self::NQuads => "N-Quads",
        }
    }

    pub fn media_type(self) -> &'static str {
        match self {
            Self::Turtle => "text/turtle",
            Self::RdfXml => "application/rdf+xml",
            Self::JsonLd => "application/ld+json",
            Self::TriG => "application/trig",
            Self::NQuads => "application/n-quads",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Turtle => "ttl",
            Self::RdfXml => "rdf",
            Self::JsonLd => "jsonld",
            Self::TriG => "trig",
            Self::NQuads => "nq",
        }
    }

    /// Whether a file can hold several graphs.
    pub fn has_graphs(self) -> bool {
        !matches!(self, Self::Turtle | Self::RdfXml)
    }

    fn rdf_format(self) -> RdfFormat {
        match self {
            Self::Turtle => RdfFormat::Turtle,
            Self::RdfXml => RdfFormat::RdfXml,
            Self::JsonLd => RdfFormat::JsonLd {
                profile: JsonLdProfileSet::empty(),
            },
            Self::TriG => RdfFormat::TriG,
            Self::NQuads => RdfFormat::NQuads,
        }
    }
}

impl FromStr for Format {
    type Err = ();

    /// Reads a key, a media type or a file extension.
    fn from_str(text: &str) -> Result<Self, ()> {
        let text = text.split(';').next().unwrap_or_default().trim();
        let known = |format: &Self| {
            [format.key(), format.media_type(), format.extension()]
                .iter()
                .any(|name| text.eq_ignore_ascii_case(name))
        };
        match Self::ALL.into_iter().find(known) {
            Some(format) => Ok(format),
            None if text.eq_ignore_ascii_case("xml") => Ok(Self::RdfXml),
            None if text.eq_ignore_ascii_case("json") => Ok(Self::JsonLd),
            None => Err(()),
        }
    }
}

/// Where a file is wrong, and how.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{}{message}", .line.map_or_default(|line| format!("Line {line}: ")))]
pub struct Diagnostic {
    pub line: Option<u64>,
    pub column: Option<u64>,
    pub message: String,
}

impl Diagnostic {
    fn new(message: impl Into<String>) -> Self {
        Self {
            line: None,
            column: None,
            message: message.into(),
        }
    }

    fn of(error: &RdfSyntaxError) -> Self {
        let start = error.location().map(|location| location.start);
        let mut message = error.to_string();
        // The parser never loads anything, and says so in its own terms.
        if message.to_lowercase().contains("context") && message.contains("http") {
            message = format!(
                "{message}. Contexts on other sites are never loaded, so put it in the file"
            );
        }
        Self {
            line: start.map(|start| start.line + 1),
            column: start.map(|start| start.column + 1),
            message,
        }
    }
}

/// Reads a file without loading anything else. Blank nodes get labels that are unique everywhere.
pub fn parse(content: &[u8], format: Format, base: &str) -> Result<Vec<Quad>, Diagnostic> {
    read(
        content,
        RdfParser::from_format(format.rdf_format()).rename_blank_nodes(),
        format,
        base,
    )
}

/// Like [`parse`], for statements that refer to blank nodes by the labels they have here.
pub fn parse_labels(content: &[u8], format: Format) -> Result<Vec<Quad>, Diagnostic> {
    read(
        content,
        RdfParser::from_format(format.rdf_format()),
        format,
        "",
    )
}

fn read(
    content: &[u8],
    mut parser: RdfParser,
    format: Format,
    base: &str,
) -> Result<Vec<Quad>, Diagnostic> {
    // Postgres can't store this character.
    if content.contains(&0) {
        return Err(Diagnostic::new("The file contains a null character."));
    }
    let head = content.get(..content.len().min(65_536)).unwrap_or_default();
    // Document types can define entities that expand without end.
    if format == Format::RdfXml
        && head
            .windows(9)
            .any(|w| w.eq_ignore_ascii_case(b"<!doctype"))
    {
        return Err(Diagnostic::new(
            "The file has a document type declaration, which isn’t allowed.",
        ));
    }
    if !base.is_empty() {
        parser = parser
            .with_base_iri(base)
            .map_err(|error| Diagnostic::new(format!("The base address isn’t valid: {error}")))?;
    }
    let mut quads = Vec::new();
    for quad in parser.for_slice(content) {
        let quad = quad.map_err(|error| Diagnostic::of(&error))?;
        if quads.len() == MAX_QUADS {
            return Err(Diagnostic::new(format!(
                "The file has more than {MAX_QUADS} statements."
            )));
        }
        let literal = matches!(&quad.object, oxrdf::Term::Literal(l) if l.value().contains('\0'));
        if literal {
            return Err(Diagnostic::new("A value contains a null character."));
        }
        quads.push(quad);
    }
    Ok(quads)
}

/// Like [`parse`], for files with a single graph.
pub fn parse_graph(content: &[u8], format: Format, base: &str) -> Result<Graph, Diagnostic> {
    Ok(parse(content, format, base)?
        .into_iter()
        .map(Triple::from)
        .collect())
}

/// Why something can't be written in a format.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotRepresentable {
    #[error(
        "{} can’t hold {count} statements that are in named graphs. Choose TriG or N-Quads, which \
         keep them apart.", .format.label()
    )]
    Graphs { format: Format, count: usize },
    #[error("This can’t be written as {}: {reason}. Choose N-Quads, which can hold everything.", .format.label())]
    Construct { format: Format, reason: String },
}

/// Writes a file, or explains why it can't be written in this format without losing something.
pub fn serialize(quads: &[Quad], format: Format) -> Result<Vec<u8>, NotRepresentable> {
    let named = quads
        .iter()
        .filter(|quad| !quad.graph_name.is_default_graph());
    let count = named.count();
    if count > 0 && !format.has_graphs() {
        return Err(NotRepresentable::Graphs { format, count });
    }
    let failed = |reason: String| NotRepresentable::Construct { format, reason };
    let mut serializer = RdfSerializer::from_format(format.rdf_format());
    for (prefix, namespace) in PREFIXES {
        serializer = serializer
            .with_prefix(*prefix, *namespace)
            .map_err(|error| failed(error.to_string()))?;
    }
    let mut writer = serializer.for_writer(Vec::new());
    for quad in quads {
        writer
            .serialize_quad(quad)
            .map_err(|error| failed(error.to_string()))?;
    }
    writer.finish().map_err(|error| failed(error.to_string()))
}

/// Puts triples in the default graph.
pub fn quads(triples: impl IntoIterator<Item = Triple>) -> Vec<Quad> {
    triples
        .into_iter()
        .map(|triple| triple.in_graph(GraphName::DefaultGraph))
        .collect()
}

/// A digest that is the same for every way to write the same statements. Canonicalizing takes long
/// for some graphs, so this is only for small ones.
pub fn digest(quads: &[Quad]) -> String {
    use sha2::{Digest, Sha256};
    let mut dataset: Dataset = quads.iter().collect();
    dataset.canonicalize(CanonicalizationAlgorithm::Unstable);
    let mut lines: Vec<_> = dataset.iter().map(|quad| quad.to_string()).collect();
    lines.sort_unstable();
    let digest = Sha256::digest(lines.join("\n"));
    digest.iter().fold(String::new(), |mut text, byte| {
        text.extend(
            [byte >> 4, byte & 15].map(|half| char::from_digit(half.into(), 16).unwrap_or('0')),
        );
        text
    })
}

impl From<RdfParseError> for Diagnostic {
    fn from(error: RdfParseError) -> Self {
        Self::new(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://library.example/";
    /// A Hub, a serial, roles, a medium, a scale, a cycle, a blank node in two graphs and unknown terms.
    const DATASET: &str = r#"
        @prefix bf: <http://id.loc.gov/ontologies/bibframe/> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        @prefix x: <https://example.org/unknown#> .
        <h> a bf:Hub ; bf:hasExpression <w> ; rdfs:label "Война и мир"@ru, "War and Peace"@en .
        <w> a bf:Work, bf:Serial ; bf:expressionOf <h> ; x:odd "1"^^x:type ;
            bf:contribution [ bf:agent _:a ; bf:role <http://id.loc.gov/vocabulary/relators/trl> ] ;
            bf:musicMedium [ a bf:MusicMedium ; rdfs:label "viola"@it ] ;
            bf:scale [ a bf:Scale ; rdfs:label "1:50 000" ] ; x:list ( 1 2 2 ) .
        <g1> { _:a rdfs:label "A" }
        <g2> { _:a rdfs:label "B" ; x:self _:a }
    "#;

    #[test]
    fn datasets_survive_a_round_trip() {
        let quads = parse(DATASET.as_bytes(), Format::TriG, BASE).unwrap();
        for format in [Format::TriG, Format::NQuads, Format::JsonLd] {
            let file = serialize(&quads, format).unwrap();
            let read = parse(&file, format, "").unwrap();
            assert_eq!(read.len(), quads.len(), "{format:?}");
            assert_eq!(digest(&read), digest(&quads), "{format:?}");
        }
        for format in [Format::Turtle, Format::RdfXml] {
            let error = serialize(&quads, format).unwrap_err();
            assert!(matches!(error, NotRepresentable::Graphs { count: 3, .. }));
            let graph: Vec<_> = quads
                .iter()
                .filter(|quad| quad.graph_name.is_default_graph())
                .cloned()
                .collect();
            let file = serialize(&graph, format).unwrap();
            assert_eq!(digest(&parse(&file, format, "").unwrap()), digest(&graph));
        }
    }

    #[test]
    fn formats_are_recognized() {
        assert_eq!("text/turtle; charset=utf-8".parse(), Ok(Format::Turtle));
        assert_eq!("JSONLD".parse(), Ok(Format::JsonLd));
        assert_eq!("xml".parse(), Ok(Format::RdfXml));
        assert_eq!("text/html".parse::<Format>(), Err(()));
    }

    #[test]
    fn unsafe_and_invalid_files_are_refused() {
        let error = parse(b"<a> <b> <c> .\n<a> <b> oops .", Format::Turtle, BASE).unwrap_err();
        assert_eq!(error.line, Some(2));
        let xml = br#"<!DOCTYPE rdf [<!ENTITY a SYSTEM "file:///etc/passwd">]><a/>"#;
        assert!(parse(xml, Format::RdfXml, BASE).is_err());
        let json = br#"{"@context": "https://example.org/context", "@id": "a", "name": "b"}"#;
        assert!(parse(json, Format::JsonLd, BASE).is_err());
        assert!(parse(b"<a> <b> \"\0\" .", Format::Turtle, BASE).is_err());
        assert!(parse(br#"<a> <b> "\u0000" ."#, Format::Turtle, BASE).is_err());
    }
}
