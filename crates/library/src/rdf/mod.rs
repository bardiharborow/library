//! RDF: the terms the app knows, files in RDF formats, validation and what can be inferred.

pub mod infer;
pub mod io;
pub mod query;
pub mod shacl;
pub mod vocabulary;

use oxrdf::{Literal, NamedNode, NamedOrBlankNode, Term, Triple};

pub const BF: &str = "http://id.loc.gov/ontologies/bibframe/";
pub const BFLC: &str = "http://id.loc.gov/ontologies/bflc/";
pub const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
pub const MADS: &str = "http://www.loc.gov/mads/rdf/v1#";
pub const SKOS: &str = "http://www.w3.org/2004/02/skos/core#";
pub const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
pub const RELATORS: &str = "http://id.loc.gov/vocabulary/relators/";
pub const LANGUAGES: &str = "http://id.loc.gov/vocabulary/languages/";

/// For reading and writing names such as `bf:Work`.
pub const PREFIXES: &[(&str, &str)] = &[
    ("bf", BF),
    ("bflc", BFLC),
    ("rdf", RDF),
    ("rdfs", RDFS),
    ("madsrdf", MADS),
    ("skos", SKOS),
    ("xsd", XSD),
    ("rel", RELATORS),
    ("lang", LANGUAGES),
    ("owl", "http://www.w3.org/2002/07/owl#"),
    ("dcterms", "http://purl.org/dc/terms/"),
    ("prov", "http://www.w3.org/ns/prov#"),
];

/// An address in the BIBFRAME vocabulary.
pub fn bf(name: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{BF}{name}"))
}

pub fn iri(namespace: &str, name: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{namespace}{name}"))
}

pub fn rdf_type() -> NamedNode {
    iri(RDF, "type")
}

pub fn label() -> NamedNode {
    iri(RDFS, "label")
}

pub fn triple(
    subject: impl Into<NamedOrBlankNode>,
    predicate: NamedNode,
    object: impl Into<Term>,
) -> Triple {
    Triple::new(subject, predicate, object)
}

/// Text in a language, if the language is known and its tag is valid.
pub fn text(value: &str, language: &str) -> Literal {
    if language.is_empty() {
        return Literal::new_simple_literal(value);
    }
    Literal::new_language_tagged_literal(value, language)
        .unwrap_or_else(|_| Literal::new_simple_literal(value))
}

/// Shortens an address, such as to `bf:Work`.
pub fn curie(address: &str) -> String {
    for (prefix, namespace) in PREFIXES {
        if let Some(name) = address.strip_prefix(namespace)
            && !name.is_empty()
            && !name.contains(['/', '#'])
        {
            return format!("{prefix}:{name}");
        }
    }
    address.to_owned()
}

/// Reads an address, in full or shortened.
pub fn expand(name: &str) -> Option<NamedNode> {
    let name = name.trim().trim_start_matches('<').trim_end_matches('>');
    if let Some((prefix, rest)) = name.split_once(':')
        && let Some((_, namespace)) = PREFIXES.iter().find(|(known, _)| *known == prefix)
    {
        return NamedNode::new(format!("{namespace}{rest}")).ok();
    }
    // A relative address, or a name such as `title`, isn't an address by itself.
    NamedNode::new(name).ok().filter(|_| name.contains(':'))
}
