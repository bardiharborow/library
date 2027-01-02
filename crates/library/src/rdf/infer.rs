//! What follows from a description and the Library of Congress's ontologies. Inferred statements are
//! computed when needed and never stored with what people stated, so they can't outlive their reasons.

use std::collections::{BTreeMap, HashSet, VecDeque};

use oxrdf::{Graph, NamedNode, NamedOrBlankNode, Term, Triple};
use serde::Serialize;

use super::{curie, rdf_type, vocabulary::REGISTRY};

/// Enough for any description. Inference stops there, so that it always ends.
const MAX_INFERRED: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reason {
    /// Such as `subclass` or `inverse`
    pub rule: &'static str,
    /// The statement in the ontology
    pub because: String,
    /// The statement in the description, or another inferred one
    pub from: String,
}

/// Inferred statements that aren't stated already, each with its reason.
#[expect(
    clippy::similar_names,
    reason = "these are the words that the catalogue uses"
)]
pub fn infer(graph: &Graph) -> Vec<(Triple, Reason)> {
    let type_ = rdf_type();
    let mut known: HashSet<Triple> = graph.iter().map(oxrdf::TripleRef::into_owned).collect();
    // In a fixed order, so that the same description always gets the same reasons.
    let mut stated: Vec<Triple> = known.iter().cloned().collect();
    stated.sort_by_cached_key(ToString::to_string);
    let mut queue = VecDeque::from(stated);
    let mut found: BTreeMap<String, (Triple, Reason)> = BTreeMap::new();
    while let Some(triple) = queue.pop_front() {
        let mut add = |inferred: Triple, rule: &'static str, because: String| {
            if found.len() < MAX_INFERRED && known.insert(inferred.clone()) {
                let from = describe(&triple);
                let reason = Reason {
                    rule,
                    because,
                    from,
                };
                found.insert(inferred.to_string(), (inferred.clone(), reason));
                queue.push_back(inferred);
            }
        };
        let typed = |node: NamedOrBlankNode, class: &str| {
            Triple::new(node, type_.clone(), NamedNode::new_unchecked(class))
        };
        if triple.predicate == type_ {
            let Term::NamedNode(class) = &triple.object else {
                continue;
            };
            for parent in parents(class.as_str()) {
                let because = format!(
                    "{} rdfs:subClassOf {}",
                    curie(class.as_str()),
                    curie(parent)
                );
                add(typed(triple.subject.clone(), parent), "subclass", because);
            }
            continue;
        }
        let Some(term) = REGISTRY.get(triple.predicate.as_str()) else {
            continue;
        };
        for parent in parents(&term.iri) {
            let predicate = NamedNode::new_unchecked(parent);
            let inferred = Triple::new(triple.subject.clone(), predicate, triple.object.clone());
            let because = format!("{} rdfs:subPropertyOf {}", term.name, curie(parent));
            add(inferred, "subproperty", because);
        }
        // With several classes, the ontology means one of them, without saying which.
        if let [class] = term.domain.as_slice() {
            let because = format!("{} rdfs:domain {}", term.name, curie(class));
            add(typed(triple.subject.clone(), class), "domain", because);
        }
        let object: NamedOrBlankNode = match &triple.object {
            Term::NamedNode(node) => node.clone().into(),
            Term::BlankNode(node) => node.clone().into(),
            Term::Literal(_) => continue,
        };
        if let [class] = term.range.as_slice()
            && !class.ends_with("#Literal")
        {
            let because = format!("{} rdfs:range {}", term.name, curie(class));
            add(typed(object.clone(), class), "range", because);
        }
        for inverse in &term.inverses {
            let predicate = NamedNode::new_unchecked(inverse);
            let because = format!("{} owl:inverseOf {}", term.name, curie(inverse));
            let inferred = Triple::new(object.clone(), predicate, triple.subject.clone());
            add(inferred, "inverse", because);
        }
        if term.symmetric {
            let because = format!("{} is symmetric", term.name);
            let predicate = triple.predicate.clone();
            add(
                Triple::new(object, predicate, triple.subject.clone()),
                "symmetric",
                because,
            );
        }
    }
    found.into_values().collect()
}

fn parents(term: &str) -> impl Iterator<Item = &'static str> {
    let parents = REGISTRY.get(term).map_or(&[][..], |term| &term.parents);
    parents.iter().map(String::as_str)
}

fn describe(triple: &Triple) -> String {
    let object = match &triple.object {
        Term::NamedNode(node) => curie(node.as_str()),
        other => other.to_string(),
    };
    let subject = match &triple.subject {
        NamedOrBlankNode::NamedNode(node) => node.as_str().to_owned(),
        NamedOrBlankNode::BlankNode(node) => node.to_string(),
    };
    format!("{subject} {} {object}", curie(triple.predicate.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rdf::{bf, io};

    #[test]
    fn inference_covers_each_rule_and_ends() {
        let turtle = "@prefix bf: <http://id.loc.gov/ontologies/bibframe/> .
            <i> bf:instanceOf <w> ; bf:title [ bf:mainTitle 'A' ] .
            <w> bf:hasPart <p> . <p> bf:hasPart <w> . <w> bf:relatedTo <w> .
            <w> bf:hasEquivalent <v> .";
        let graph =
            io::parse_graph(turtle.as_bytes(), io::Format::Turtle, "http://l.test/").unwrap();
        let inferred = infer(&graph);
        let node = |name: &str| NamedNode::new_unchecked(format!("http://l.test/{name}"));
        let reason = |s: &str, p: NamedNode, o: NamedNode| {
            let triple = Triple::new(node(s), p, o);
            assert!(!graph.contains(&triple));
            let found = inferred.iter().find(|(t, _)| *t == triple);
            found.unwrap_or_else(|| panic!("missing {triple}")).1.rule
        };
        assert_eq!(reason("i", rdf_type(), bf("Instance")), "domain");
        assert_eq!(reason("w", rdf_type(), bf("Work")), "range");
        assert_eq!(reason("w", bf("hasInstance"), node("i")), "inverse");
        assert_eq!(reason("i", bf("relatedTo"), node("w")), "subproperty");
        assert_eq!(reason("v", bf("hasEquivalent"), node("w")), "symmetric");
        assert!(inferred.len() < 60);
    }
}
