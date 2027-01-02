//! Every term that the Library of Congress declares in BIBFRAME and its extension, read from the
//! copies that are built into the app.

use std::{collections::BTreeMap, sync::LazyLock};

use bibframe_diesel::terms::LinkProperty;
use oxrdf::{Graph, NamedNodeRef, NamedOrBlankNode, NamedOrBlankNodeRef, Term, TermRef};
use serde::{Deserialize, Serialize};

use super::{BF, RDF, RDFS, curie, io};

const OWL: &str = "http://www.w3.org/2002/07/owl#";
const DCTERMS: &str = "http://purl.org/dc/terms/";
const SKOS: &str = super::SKOS;

/// Where each ontology came from. See `ontology/manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub name: String,
    pub prefix: String,
    pub namespace: String,
    pub file: String,
    pub retrieval_url: String,
    pub version_iri: String,
    pub version_info: String,
    pub retrieved: String,
    pub sha256: String,
    /// Only for terms that the published ontologies no longer have. They are kept as legacy terms.
    #[serde(default)]
    pub legacy_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// The version of the app's own rules, recorded with every revision
    pub profile: String,
    pub ontologies: Vec<Source>,
}

pub const ONTOLOGIES: [&str; 3] = [
    bibframe_diesel::ONTOLOGY,
    include_str!("../../ontology/bflc-3.0.0.rdf"),
    include_str!("../../ontology/bibframe-3.0.1-source.rdf"),
];

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TermInfo {
    pub iri: String,
    pub name: String,
    /// The prefix of its vocabulary
    pub vocabulary: String,
    /// Every declared type, such as `owl:ObjectProperty` and `owl:SymmetricProperty`
    pub kinds: Vec<String>,
    pub label: String,
    pub definition: String,
    pub examples: Vec<String>,
    pub notes: Vec<String>,
    pub domain: Vec<String>,
    pub range: Vec<String>,
    pub parents: Vec<String>,
    pub inverses: Vec<String>,
    pub symmetric: bool,
    pub deprecated: bool,
    /// When the term was added and changed
    pub history: Vec<String>,
}

impl TermInfo {
    pub fn is_class(&self) -> bool {
        self.kinds.iter().any(|kind| kind.ends_with("Class"))
    }

    pub fn is_property(&self) -> bool {
        !self.is_class() && self.kinds.iter().any(|kind| kind.ends_with("Property"))
    }

    /// Whether values are text, not other resources.
    pub fn is_literal(&self) -> bool {
        self.kinds.iter().any(|kind| kind == "owl:DatatypeProperty")
    }
}

pub struct Registry {
    pub manifest: Manifest,
    /// By address
    pub terms: BTreeMap<String, TermInfo>,
}

pub static REGISTRY: LazyLock<Registry> = LazyLock::new(Registry::load);

/// The profile version that is recorded with every revision.
pub fn profile() -> &'static str {
    &REGISTRY.manifest.profile
}

impl Registry {
    #[expect(
        clippy::expect_used,
        reason = "the files are part of the app and are tested"
    )]
    fn load() -> Self {
        let manifest: Manifest = serde_json::from_str(include_str!("../../ontology/manifest.json"))
            .expect("the manifest must be valid");
        let mut terms = BTreeMap::new();
        for (source, text) in manifest.ontologies.iter().zip(ONTOLOGIES) {
            let graph = io::parse_graph(text.as_bytes(), io::Format::RdfXml, &source.namespace)
                .expect("the ontologies must be valid");
            let mut declared = BTreeMap::new();
            read(&graph, source, &mut declared);
            for (address, mut term) in declared {
                if source.legacy_only {
                    term.deprecated = true;
                    term.history.push(format!(
                        "Not in the published ontology, only in {}",
                        source.retrieval_url
                    ));
                }
                terms.entry(address).or_insert(term);
            }
        }
        // The ontology names most inverses without declaring them.
        for property in LinkProperty::ALL {
            if let Some(inverse) = property.inverse_name() {
                relate_inverse(&mut terms, property.as_str(), inverse);
            }
        }
        for property in bibframe_diesel::terms::ResourceProperty::ALL {
            if let Some(inverse) = property.inverse()
                && inverse != *property
            {
                relate_inverse(&mut terms, property.as_str(), inverse.as_str());
            }
        }
        Self { manifest, terms }
    }

    pub fn get(&self, address: &str) -> Option<&TermInfo> {
        self.terms.get(address)
    }

    /// Terms whose name or label has this text, those that start with it first.
    pub fn search(&self, text: &str, accept: impl Fn(&TermInfo) -> bool) -> Vec<&TermInfo> {
        let text = text.trim().to_lowercase();
        let bare = text.rsplit(':').next().unwrap_or_default().to_owned();
        let mut found: Vec<_> = self
            .terms
            .values()
            .filter(|term| accept(term))
            .filter_map(|term| {
                let name = term
                    .name
                    .rsplit(':')
                    .next()
                    .unwrap_or_default()
                    .to_lowercase();
                let rank = if name == bare {
                    0
                } else if name.starts_with(&bare) {
                    1
                } else if name.contains(&bare) || term.label.to_lowercase().contains(&text) {
                    2
                } else {
                    return None;
                };
                Some((rank, term.deprecated, &term.name, term))
            })
            .collect();
        found.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
        found.into_iter().map(|(.., term)| term).collect()
    }

    /// The term and everything above it.
    pub fn ancestors(&self, address: &str) -> Vec<String> {
        let mut found = vec![address.to_owned()];
        let mut next = 0;
        while let Some(current) = found.get(next) {
            let parents = self
                .get(current)
                .map_or_default(|term| term.parents.clone());
            for parent in parents {
                if !found.contains(&parent) {
                    found.push(parent);
                }
            }
            next += 1;
        }
        found
    }

    /// Whether this class is `other` or below it.
    pub fn is_a(&self, class: &str, other: &str) -> bool {
        class == other
            || self
                .ancestors(class)
                .iter()
                .any(|ancestor| ancestor == other)
    }
}

fn relate_inverse(terms: &mut BTreeMap<String, TermInfo>, one: &str, other: &str) {
    for (a, b) in [(one, other), (other, one)] {
        let inverse = format!("{BF}{b}");
        if let Some(term) = terms.get_mut(&format!("{BF}{a}"))
            && !term.inverses.contains(&inverse)
        {
            term.inverses.push(inverse);
        }
    }
}

fn read(graph: &Graph, source: &Source, terms: &mut BTreeMap<String, TermInfo>) {
    let type_ = format!("{RDF}type");
    let type_ = NamedNodeRef::new_unchecked(&type_);
    for declaration in graph.triples_for_predicate(type_) {
        let (NamedOrBlankNodeRef::NamedNode(subject), TermRef::NamedNode(kind)) =
            (declaration.subject, declaration.object)
        else {
            continue;
        };
        if !subject.as_str().starts_with(&source.namespace)
            || subject.as_str() == source.namespace
            || kind.as_str() == format!("{OWL}Ontology")
        {
            continue;
        }
        let node: NamedOrBlankNode = subject.into_owned().into();
        let all = |namespace: &str, name: &str| -> Vec<Term> {
            let predicate = format!("{namespace}{name}");
            graph
                .objects_for_subject_predicate(
                    node.as_ref(),
                    NamedNodeRef::new_unchecked(&predicate),
                )
                .map(TermRef::into_owned)
                .collect()
        };
        let texts = |namespace: &str, name: &str| -> Vec<String> {
            let values = all(namespace, name)
                .into_iter()
                .filter_map(|term| match term {
                    Term::Literal(literal) => Some(literal.value().trim().to_owned()),
                    _ => None,
                });
            values.collect()
        };
        let classes = |namespace: &str, name: &str| -> Vec<String> {
            let mut found: Vec<_> = all(namespace, name)
                .iter()
                .flat_map(|term| expression(graph, term, 0))
                .collect();
            found.sort();
            found
        };
        let term = terms.entry(subject.as_str().to_owned()).or_insert_with(|| {
            let mut history: Vec<_> = texts(DCTERMS, "issued")
                .into_iter()
                .map(|date| format!("Issued {date}"))
                .collect();
            let mut modified = texts(DCTERMS, "modified");
            modified.sort();
            let deprecated = modified.iter().any(|text| text.contains("Deprecated"))
                || !texts(OWL, "deprecated").is_empty();
            history.extend(modified.into_iter().map(|date| format!("Modified {date}")));
            TermInfo {
                iri: subject.as_str().to_owned(),
                name: curie(subject.as_str()),
                vocabulary: source.prefix.clone(),
                label: texts(RDFS, "label").into_iter().next().unwrap_or_default(),
                definition: texts(SKOS, "definition")
                    .into_iter()
                    .chain(texts(RDFS, "comment"))
                    .next()
                    .unwrap_or_default(),
                examples: texts(SKOS, "example"),
                notes: [texts(SKOS, "editorialNote"), texts(RDFS, "comment")].concat(),
                domain: classes(RDFS, "domain"),
                range: classes(RDFS, "range"),
                parents: [classes(RDFS, "subClassOf"), classes(RDFS, "subPropertyOf")].concat(),
                inverses: classes(OWL, "inverseOf"),
                deprecated,
                history,
                ..TermInfo::default()
            }
        });
        term.symmetric |= kind.as_str() == format!("{OWL}SymmetricProperty");
        term.kinds.push(curie(kind.as_str()));
        term.kinds.sort();
    }
}

/// The classes in an expression: one class, or a union of several.
fn expression(graph: &Graph, term: &Term, depth: usize) -> Vec<String> {
    let node: NamedOrBlankNode = match term {
        Term::NamedNode(node) => return vec![node.as_str().to_owned()],
        Term::BlankNode(node) => node.clone().into(),
        Term::Literal(_) => return Vec::new(),
    };
    // Lists in these files are short. The limit stops one that contains itself.
    if depth > 64 {
        return Vec::new();
    }
    graph
        .triples_for_subject(node.as_ref())
        .filter(|triple| {
            let name = triple.predicate.as_str();
            name.starts_with(OWL) || name == format!("{RDF}first") || name == format!("{RDF}rest")
        })
        .flat_map(|triple| expression(graph, &triple.object.into_owned(), depth + 1))
        .filter(|class| class != &format!("{RDF}nil"))
        .collect()
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    #[test]
    fn ontologies_are_the_ones_in_the_manifest() {
        for (source, text) in REGISTRY.manifest.ontologies.iter().zip(ONTOLOGIES) {
            assert_eq!(hex(&Sha256::digest(text)), source.sha256, "{}", source.name);
            assert!(text.contains(&source.version_iri));
        }
    }

    #[expect(clippy::format_collect, reason = "the list is short")]
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Reads declarations from the text itself, without the registry's parser.
    #[test]
    fn every_declared_term_is_registered() {
        const KINDS: [&str; 4] = [
            "Class",
            "ObjectProperty",
            "DatatypeProperty",
            "SymmetricProperty",
        ];
        let declared =
            |text: &'static str, kind: &str| -> std::collections::BTreeSet<&'static str> {
                let parts = text
                    .split(&format!("<owl:{kind} rdf:about=\""))
                    .skip(1)
                    .collect::<Vec<_>>();
                parts
                    .into_iter()
                    .filter_map(|rest| rest.split('"').next())
                    .collect()
            };
        let counts = ONTOLOGIES.map(|text| KINDS.map(|kind| declared(text, kind).len()));
        // The published ontology, and the one that the specification's numbers are from
        assert_eq!(counts[0], [224, 157, 69, 5]);
        assert_eq!(counts[2], [226, 160, 70, 5]);
        for kind in KINDS {
            let all: std::collections::BTreeSet<&str> = ONTOLOGIES
                .into_iter()
                .flat_map(|text| declared(text, kind))
                .collect();
            let registered: std::collections::BTreeSet<&str> = REGISTRY
                .terms
                .values()
                .filter(|term| term.kinds.contains(&format!("owl:{kind}")))
                .map(|term| term.iri.as_str())
                .collect();
            assert_eq!(all, registered, "{kind}");
        }
        let legacy: Vec<_> = REGISTRY
            .terms
            .values()
            .filter(|term| term.deprecated)
            .collect();
        let names: Vec<_> = legacy
            .iter()
            .filter(|t| t.vocabulary == "bf")
            .map(|t| t.name.as_str())
            .collect();
        for name in [
            "bf:InstanceTitle",
            "bf:WorkTitle",
            "bf:barcode",
            "bf:contributor",
            "bf:organization",
            "bf:otherEditionOf",
        ] {
            assert!(names.contains(&name), "{name}");
        }
    }

    #[test]
    fn details_are_read() {
        let term = REGISTRY.get(&format!("{BF}instanceOf")).unwrap();
        assert_eq!(term.domain, [format!("{BF}Instance")]);
        assert_eq!(term.inverses, [format!("{BF}hasInstance")]);
        assert!(!term.definition.is_empty());
        assert!(REGISTRY.is_a(&format!("{BF}Isbn"), &format!("{BF}Identifier")));
        assert!(!REGISTRY.is_a(&format!("{BF}Identifier"), &format!("{BF}Isbn")));
        assert!(REGISTRY.terms.values().any(|term| term.deprecated));
        let found = REGISTRY.search("maintitle", TermInfo::is_property);
        assert_eq!(found[0].name, "bf:mainTitle");
    }
}
