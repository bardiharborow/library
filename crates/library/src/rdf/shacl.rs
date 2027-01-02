//! Validation with the part of SHACL that `shapes.ttl` uses,
//! <https://www.w3.org/TR/shacl/>. An unknown constraint is an error, never skipped.

use std::{collections::BTreeSet, sync::LazyLock};

use anyhow::{Context, bail};
use oxrdf::{Graph, NamedNode, NamedNodeRef, NamedOrBlankNode, NamedOrBlankNodeRef, Term, TermRef};
use serde::Serialize;

use super::{curie, io, iri, rdf_type, vocabulary::REGISTRY};

const SH: &str = "http://www.w3.org/ns/shacl#";
/// Types that only exist while validating
pub const PROFILE: &str = "urn:library:profile:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Violation {
    pub shape: String,
    pub focus_node: String,
    pub path: String,
    pub severity: String,
    /// What is wrong, and how to put it right
    pub message: String,
}

pub struct Shapes(Vec<Shape>);

struct Shape {
    name: String,
    target: NamedNode,
    constraints: Constraints,
}

#[derive(Default)]
struct Constraints {
    class: Option<NamedNode>,
    node_kind: Option<NamedNode>,
    min_length: Option<usize>,
    properties: Vec<Property>,
}

struct Property {
    path: Path,
    min_count: usize,
    max_count: usize,
    qualified: Option<(Box<Constraints>, usize, usize)>,
    values: Constraints,
    message: String,
    severity: String,
}

enum Path {
    Predicate(NamedNode),
    Inverse(Box<Path>),
    Alternative(Vec<Path>),
    Sequence(Vec<Path>),
}

pub static LOCAL: LazyLock<Shapes> = LazyLock::new(|| {
    #[expect(
        clippy::expect_used,
        reason = "the file is part of the app and is tested"
    )]
    Shapes::parse(include_str!("shapes.ttl")).expect("the shapes must be valid")
});

fn sh(name: &str) -> NamedNode {
    iri(SH, name)
}

fn object(graph: &Graph, subject: NamedOrBlankNodeRef, predicate: &NamedNode) -> Option<Term> {
    graph
        .object_for_subject_predicate(subject, predicate)
        .map(TermRef::into_owned)
}

fn node(term: &Term) -> Option<NamedOrBlankNode> {
    match term {
        Term::NamedNode(node) => Some(node.clone().into()),
        Term::BlankNode(node) => Some(node.clone().into()),
        Term::Literal(_) => None,
    }
}

fn list(graph: &Graph, head: &Term) -> anyhow::Result<Vec<Term>> {
    let (first, rest) = (iri(super::RDF, "first"), iri(super::RDF, "rest"));
    let mut items = Vec::new();
    let mut current = head.clone();
    while current != Term::from(iri(super::RDF, "nil")) {
        let cell = node(&current).context("a list ends badly")?;
        items.push(object(graph, cell.as_ref(), &first).context("a list has a gap")?);
        current = object(graph, cell.as_ref(), &rest).context("a list doesn't end")?;
        anyhow::ensure!(items.len() < 1000, "a list is too long");
    }
    Ok(items)
}

impl Path {
    fn read(graph: &Graph, term: &Term) -> anyhow::Result<Self> {
        let cell = match term {
            Term::NamedNode(node) => return Ok(Self::Predicate(node.clone())),
            Term::BlankNode(node) => NamedOrBlankNode::from(node.clone()),
            Term::Literal(_) => bail!("a path can't be a literal"),
        };
        let all = |terms: Vec<Term>| -> anyhow::Result<Vec<Self>> {
            terms.iter().map(|term| Self::read(graph, term)).collect()
        };
        if let Some(inverse) = object(graph, cell.as_ref(), &sh("inversePath")) {
            return Ok(Self::Inverse(Box::new(Self::read(graph, &inverse)?)));
        }
        if let Some(paths) = object(graph, cell.as_ref(), &sh("alternativePath")) {
            return Ok(Self::Alternative(all(list(graph, &paths)?)?));
        }
        Ok(Self::Sequence(all(list(graph, term)?)?))
    }

    fn values(&self, graph: &Graph, from: &Term) -> BTreeSet<String> {
        self.follow(graph, from, false)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn follow(&self, graph: &Graph, from: &Term, inverse: bool) -> Vec<Term> {
        let mut found: Vec<Term> = match self {
            Self::Predicate(predicate) if inverse => graph
                .subjects_for_predicate_object(predicate, from)
                .map(|subject| subject.into_owned().into())
                .collect(),
            Self::Predicate(predicate) => node(from).map_or_default(|subject| {
                graph
                    .objects_for_subject_predicate(subject.as_ref(), predicate)
                    .map(TermRef::into_owned)
                    .collect()
            }),
            Self::Inverse(path) => path.follow(graph, from, !inverse),
            Self::Alternative(paths) => paths
                .iter()
                .flat_map(|path| path.follow(graph, from, inverse))
                .collect(),
            Self::Sequence(paths) => {
                let mut current = vec![from.clone()];
                let steps: Vec<_> = if inverse {
                    paths.iter().rev().collect()
                } else {
                    paths.iter().collect()
                };
                for path in steps {
                    current = current
                        .iter()
                        .flat_map(|term| path.follow(graph, term, inverse))
                        .collect();
                }
                current
            }
        };
        // Both directions of a link can be stated, but they lead to one value.
        found.sort_by_cached_key(ToString::to_string);
        found.dedup();
        found
    }

    fn describe(&self) -> String {
        let join = |paths: &[Self], separator: &str| {
            let names: Vec<_> = paths.iter().map(Self::describe).collect();
            names.join(separator)
        };
        match self {
            Self::Predicate(predicate) => curie(predicate.as_str()),
            Self::Inverse(path) => format!("^{}", path.describe()),
            Self::Alternative(paths) => format!("({})", join(paths, " | ")),
            Self::Sequence(paths) => join(paths, " / "),
        }
    }
}

impl Constraints {
    fn read(graph: &Graph, shape: NamedOrBlankNodeRef) -> anyhow::Result<Self> {
        let mut constraints = Self::default();
        for triple in graph.triples_for_subject(shape) {
            let Some(name) = triple.predicate.as_str().strip_prefix(SH) else {
                continue;
            };
            let value = triple.object.into_owned();
            match name {
                "class" => constraints.class = named(&value),
                "nodeKind" => constraints.node_kind = named(&value),
                "minLength" => constraints.min_length = Some(number(&value)?),
                "property" => {
                    let property = node(&value).context("a property shape can't be a literal")?;
                    let property = Property::read(graph, property.as_ref())?;
                    constraints.properties.push(property);
                }
                // Read elsewhere.
                "targetClass"
                | "path"
                | "minCount"
                | "maxCount"
                | "message"
                | "severity"
                | "qualifiedValueShape"
                | "qualifiedMinCount"
                | "qualifiedMaxCount" => {}
                _ => bail!("sh:{name} isn't supported"),
            }
        }
        Ok(constraints)
    }

    /// The first thing that is wrong with a value itself.
    fn problem(&self, graph: &Graph, value: &Term) -> Option<String> {
        if let Some(class) = &self.class
            && !has_class(graph, value, class)
        {
            return Some(format!("{value} must be a {}", curie(class.as_str())));
        }
        if let Some(kind) = &self.node_kind {
            let literal = matches!(value, Term::Literal(_));
            if (kind.as_str() == format!("{SH}Literal")) != literal {
                return Some(format!("{value} must be a {}", curie(kind.as_str())));
            }
        }
        if let Some(length) = self.min_length {
            let text = match value {
                Term::Literal(literal) => literal.value().trim(),
                Term::NamedNode(node) => node.as_str(),
                Term::BlankNode(_) => "",
            };
            if text.chars().count() < length {
                return Some("The value is empty".to_owned());
            }
        }
        None
    }

    fn conforms(&self, graph: &Graph, value: &Term) -> bool {
        self.problem(graph, value).is_none()
            && self
                .properties
                .iter()
                .all(|property| property.problem(graph, value).is_none())
    }
}

impl Property {
    fn read(graph: &Graph, shape: NamedOrBlankNodeRef) -> anyhow::Result<Self> {
        let get = |name: &str| object(graph, shape, &sh(name));
        let count = |name: &str, default: usize| get(name).as_ref().map_or(Ok(default), number);
        let path = get("path").context("a property shape has no path")?;
        let qualified = match get("qualifiedValueShape").as_ref().and_then(node) {
            Some(shape) => Some((
                Box::new(Constraints::read(graph, shape.as_ref())?),
                count("qualifiedMinCount", 0)?,
                count("qualifiedMaxCount", usize::MAX)?,
            )),
            None => None,
        };
        Ok(Self {
            path: Path::read(graph, &path)?,
            min_count: count("minCount", 0)?,
            max_count: count("maxCount", usize::MAX)?,
            qualified,
            values: Constraints::read(graph, shape)?,
            message: match get("message") {
                Some(Term::Literal(text)) => text.value().to_owned(),
                _ => String::new(),
            },
            severity: get("severity")
                .as_ref()
                .and_then(named)
                .map_or_else(|| "sh:Violation".to_owned(), |iri| curie(iri.as_str())),
        })
    }

    fn problem(&self, graph: &Graph, focus: &Term) -> Option<String> {
        let values = self.path.follow(graph, focus, false);
        let count = self.path.values(graph, focus).len();
        if count < self.min_count {
            return Some(format!(
                "{count} values, but at least {} needed",
                self.min_count
            ));
        }
        if count > self.max_count {
            return Some(format!(
                "{count} values, but at most {} allowed",
                self.max_count
            ));
        }
        if let Some(problem) = values.iter().find_map(|v| self.values.problem(graph, v)) {
            return Some(problem);
        }
        let (shape, min, max) = self.qualified.as_ref()?;
        let count = values.iter().filter(|v| shape.conforms(graph, v)).count();
        (count < *min || count > *max).then(|| format!("{count} values fit the shape"))
    }
}

fn named(term: &Term) -> Option<NamedNode> {
    match term {
        Term::NamedNode(node) => Some(node.clone()),
        _ => None,
    }
}

fn number(term: &Term) -> anyhow::Result<usize> {
    match term {
        Term::Literal(literal) => Ok(literal.value().parse()?),
        _ => bail!("expected a number"),
    }
}

/// Counts subclasses too, as RDF Schema defines them.
fn has_class(graph: &Graph, value: &Term, class: &NamedNode) -> bool {
    let type_ = rdf_type();
    node(value).is_some_and(|subject| {
        graph
            .objects_for_subject_predicate(subject.as_ref(), &type_)
            .any(|stated| {
                matches!(stated, TermRef::NamedNode(stated) if REGISTRY.is_a(stated.as_str(), class.as_str()))
            })
    })
}

impl Shapes {
    pub fn parse(turtle: &str) -> anyhow::Result<Self> {
        let graph = io::parse_graph(turtle.as_bytes(), io::Format::Turtle, PROFILE)?;
        let target = sh("targetClass");
        let mut shapes = Vec::new();
        for triple in graph.triples_for_predicate(&target) {
            let NamedOrBlankNodeRef::NamedNode(name) = triple.subject else {
                bail!("shapes need names");
            };
            shapes.push(Shape {
                name: name.as_str().to_owned(),
                target: named(&triple.object.into_owned()).context("a target must be a class")?,
                constraints: Constraints::read(&graph, triple.subject)?,
            });
        }
        shapes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Self(shapes))
    }

    pub fn validate(&self, graph: &Graph) -> Vec<Violation> {
        let type_ = rdf_type();
        let mut violations = Vec::new();
        for shape in &self.0 {
            let target: NamedNodeRef = shape.target.as_ref();
            for focus in graph.subjects_for_predicate_object(&type_, target) {
                let focus: Term = focus.into_owned().into();
                let mut report = |path: String, severity: &str, message: String| {
                    violations.push(Violation {
                        shape: shape.name.clone(),
                        focus_node: focus.to_string().trim_matches(['<', '>']).to_owned(),
                        path,
                        severity: severity.to_owned(),
                        message,
                    });
                };
                if let Some(problem) = shape.constraints.problem(graph, &focus) {
                    report(String::new(), "sh:Violation", problem);
                }
                for property in &shape.constraints.properties {
                    if let Some(problem) = property.problem(graph, &focus) {
                        let message = if property.message.is_empty() {
                            problem
                        } else {
                            property.message.clone()
                        };
                        report(property.path.describe(), &property.severity, message);
                    }
                }
            }
        }
        violations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(body: &str) -> Vec<String> {
        let text = format!(
            "@prefix bf: <http://id.loc.gov/ontologies/bibframe/> .
            @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
            @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
            @prefix app: <urn:library:profile:> . {body}"
        );
        let graph = io::parse_graph(text.as_bytes(), io::Format::Turtle, "http://l.test/").unwrap();
        let found = LOCAL.validate(&graph);
        found.into_iter().map(|violation| violation.path).collect()
    }

    const ITEM: &str = "<c> a bf:Item, app:ManagedItem, app:ManagedPhysicalItem ; bf:heldBy <o> ;
        bf:sublocation <s> . <i> a bf:Instance .";

    #[test]
    fn works_need_a_title() {
        assert!(check("<w> a app:ManagedWork ; bf:title [ bf:mainTitle 'A' ] .").is_empty());
        assert!(check("<w> a app:ManagedWork ; bf:title [ rdfs:label 'A' ] .").is_empty());
        let path = ["bf:title / (bf:mainTitle | rdfs:label)"];
        assert_eq!(check("<w> a app:ManagedWork ."), path);
        assert_eq!(
            check("<w> a app:ManagedWork ; bf:title [ bf:mainTitle ' ' ] ."),
            path
        );
    }

    #[test]
    fn copies_belong_to_one_edition_in_either_direction() {
        let barcode = "<c> bf:identifiedBy [ a bf:Barcode ; rdf:value '1' ], [ a bf:Local ] .";
        assert!(check(&format!("{ITEM} {barcode} <c> bf:itemOf <i> .")).is_empty());
        assert!(check(&format!("{ITEM} {barcode} <i> bf:hasItem <c> .")).is_empty());
        let both = format!("{ITEM} {barcode} <i> bf:hasItem <c> . <c> bf:itemOf <i> .");
        assert!(check(&both).is_empty());
        let path = ["(bf:itemOf | ^bf:hasItem)"];
        assert_eq!(check(&format!("{ITEM} {barcode}")), path);
        let two = format!("{ITEM} {barcode} <c> bf:itemOf <i>, <j> . <j> a bf:Instance .");
        assert_eq!(check(&two), path);
        // Not an instance.
        assert_eq!(
            check(&format!("{ITEM} {barcode} <c> bf:itemOf <x> .")),
            path
        );
    }

    #[test]
    fn copies_need_one_barcode() {
        let item = format!("{ITEM} <c> bf:itemOf <i> .");
        assert_eq!(check(&item), ["bf:identifiedBy"]);
        for barcodes in [
            "[ a bf:Barcode ]",
            "[ a bf:Barcode ; rdf:value '' ]",
            "[ a bf:Barcode ; rdf:value '1' ], [ a bf:Barcode ; rdf:value '2' ]",
        ] {
            let text = format!("{item} <c> bf:identifiedBy {barcodes} .");
            assert_eq!(check(&text), ["bf:identifiedBy"], "{barcodes}");
        }
    }

    #[test]
    fn unknown_constraints_are_errors() {
        let shape = "<s> <http://www.w3.org/ns/shacl#targetClass> <c> ;
            <http://www.w3.org/ns/shacl#closed> true .";
        assert!(Shapes::parse(shape).is_err());
    }
}
