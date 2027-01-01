//! Reads the BIBFRAME RDF/XML into the shape the generator needs.

use roxmltree::{Document, Node};
use std::collections::HashMap;

const BF: &str = "http://id.loc.gov/ontologies/bibframe/";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const OWL: &str = "http://www.w3.org/2002/07/owl#";
const SKOS: &str = "http://www.w3.org/2004/02/skos/core#";

/// Object properties that only read another property backwards. The ontology
/// declares `owl:inverseOf` for `identifies` alone; the rest follow from their
/// names and definitions.
pub const PURE_INVERSES: [(&str, &str); 11] = [
    ("identifies", "identifiedBy"),
    ("adminMetadataFor", "adminMetadata"),
    ("noteFor", "note"),
    ("agentOf", "agent"),
    ("titleOf", "title"),
    ("collectionArrangementOf", "collectionArrangement"),
    ("subjectOf", "subject"),
    ("materialOf", "material"),
    ("baseMaterialOf", "baseMaterial"),
    ("appliedMaterialOf", "appliedMaterial"),
    ("contributionOf", "contribution"),
];

/// Class names misspelled in BIBFRAME 3.0.1, with the class that was meant.
const TYPOS: [(&str, &str); 1] = [("MediumComponentQualifer", "MediumComponentQualifier")];

pub struct Class {
    pub name: String,
    pub label: String,
    pub definition: String,
    pub parent: Option<String>,
    /// The top-level ancestor, which is the class itself for top-level classes.
    pub root: String,
}

pub struct Property {
    pub name: String,
    pub definition: String,
    pub parent: Option<String>,
    pub domain: Option<String>,
    pub range: Option<String>,
    /// For a symmetric property, this is the property itself.
    pub inverse: Option<String>,
}

pub struct Ontology {
    pub classes: Vec<Class>,
    /// Object properties with a link table of their own.
    pub links: Vec<Property>,
    /// `relatedTo` and everything below it. Those with a domain or range have link
    /// tables too, which a property shares with its inverse.
    pub relationships: Vec<Property>,
    pub literals: Vec<Property>,
}

fn local(iri: &str) -> Option<String> {
    let name = iri.strip_prefix(BF)?;
    let fixed = TYPOS.iter().find(|(typo, _)| *typo == name);
    Some(fixed.map_or(name, |(_, right)| right).to_owned())
}

/// The BIBFRAME term an element points to. Terms from other vocabularies are
/// ignored; more than one BIBFRAME term would need a design decision, so panic.
fn target(node: Node, namespace: &str, tag: &str) -> Option<String> {
    let found: Vec<String> = node
        .children()
        .filter(|child| child.has_tag_name((namespace, tag)))
        .filter_map(|child| {
            let iri = child
                .attribute((RDF, "resource"))
                .unwrap_or_else(|| panic!("{tag} without rdf:resource"));
            local(iri)
        })
        .collect();
    assert!(found.len() <= 1, "several values for {tag}: {found:?}");
    found.into_iter().next()
}

fn text(node: Node, namespace: &str, tag: &str) -> String {
    node.children()
        .find(|child| child.has_tag_name((namespace, tag)))
        .and_then(|child| child.text())
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

fn property(node: Node) -> Property {
    let name = local(node.attribute((RDF, "about")).expect("property IRI")).expect("bf property");
    let symmetric = node.has_tag_name((OWL, "SymmetricProperty"));
    Property {
        definition: text(node, SKOS, "definition"),
        parent: target(node, RDFS, "subPropertyOf"),
        domain: target(node, RDFS, "domain"),
        range: target(node, RDFS, "range"),
        inverse: if symmetric {
            Some(name.clone())
        } else {
            target(node, OWL, "inverseOf")
        },
        name,
    }
}

impl Property {
    /// Whether the ontology says what either end must be.
    pub fn is_typed(&self) -> bool {
        self.domain.is_some() || self.range.is_some()
    }
}

impl Ontology {
    /// The property that statements using this one are saved with: whichever of it
    /// and its inverse the ontology lists first.
    pub fn stored<'a>(&'a self, property: &'a Property) -> &'a Property {
        let either =
            |p: &&Property| p.name == property.name || property.inverse.as_ref() == Some(&p.name);
        self.relationships.iter().find(either).unwrap_or(property)
    }

    /// The top-level ancestor of a class.
    pub fn root(&self, class: &str) -> &str {
        let found = self.classes.iter().find(|c| c.name == class);
        &found.expect("a known class").root
    }
}

pub fn parse(rdf: &str) -> Ontology {
    let document = Document::parse(rdf).expect("well-formed RDF/XML");
    let (mut classes, mut objects, mut literals) = (Vec::new(), Vec::new(), Vec::new());

    for node in document.root_element().children().filter(Node::is_element) {
        match node.tag_name().name() {
            "Ontology" => {}
            "Class" => {
                let iri = node.attribute((RDF, "about")).expect("class IRI");
                let name = local(iri).expect("bf class");
                classes.push(Class {
                    label: text(node, RDFS, "label"),
                    definition: text(node, SKOS, "definition"),
                    parent: target(node, RDFS, "subClassOf"),
                    root: name.clone(),
                    name,
                });
            }
            "ObjectProperty" | "SymmetricProperty" => objects.push(property(node)),
            "DatatypeProperty" => literals.push(property(node)),
            other => panic!("unexpected element {other}"),
        }
    }

    let parents: HashMap<String, Option<String>> = classes
        .iter()
        .map(|class| (class.name.clone(), class.parent.clone()))
        .collect();
    for class in &mut classes {
        while let Some(parent) = &parents[&class.root] {
            class.root = parent.clone();
        }
    }

    let parents: HashMap<String, Option<String>> = objects
        .iter()
        .map(|property| (property.name.clone(), property.parent.clone()))
        .collect();
    let is_relationship = |name: &str| {
        let mut current = name;
        while let Some(parent) = &parents[current] {
            current = parent;
        }
        current == "relatedTo"
    };
    let (relationships, mut links): (Vec<_>, Vec<_>) = objects
        .into_iter()
        .partition(|property| is_relationship(&property.name));

    for (inverse, forward) in PURE_INVERSES {
        assert!(links.iter().any(|p| p.name == inverse), "no {inverse}");
        assert!(links.iter().any(|p| p.name == forward), "no {forward}");
    }
    links.retain(|p| PURE_INVERSES.iter().all(|(inverse, _)| p.name != *inverse));

    for p in &relationships {
        if let Some(inverse) = &p.inverse {
            let back = relationships.iter().find(|q| q.name == *inverse);
            let back = back.and_then(|q| q.inverse.as_ref());
            assert_eq!(back, Some(&p.name), "{} has a one-way inverse", p.name);
        }
        // Otherwise a link table could not serve both directions.
        if let Some(q) =
            (relationships.iter()).find(|q| q.name != p.name && p.inverse.as_ref() == Some(&q.name))
        {
            let same = p.domain == q.range && p.range == q.domain;
            assert!(same, "{} and {} disagree on classes", p.name, q.name);
        }
    }
    for p in links.iter().chain(&relationships).chain(&literals) {
        for name in p.domain.iter().chain(&p.range) {
            let known = classes.iter().any(|class| class.name == *name);
            assert!(known, "{} uses unknown class {name}", p.name);
        }
    }

    Ontology {
        classes,
        links,
        relationships,
        literals,
    }
}
