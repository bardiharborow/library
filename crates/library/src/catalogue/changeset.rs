//! Changes to any statement, for what forms don't show. Every class and property can be used.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use diesel_async::{AsyncConnection, AsyncPgConnection};
use oxrdf::{BlankNode, GraphName, NamedNode, NamedOrBlankNode, Quad, Term, Triple};
use serde::{Deserialize, Serialize};
use url::Url;

use super::record::clean;
use crate::{
    AppError,
    error::FieldError,
    graph::{
        self, Author, ChangeSet, Evidence, Kind, State, Stored, entity_iri, local_id, validate,
    },
    inventory::{copies, take_turns},
    rdf::{
        io::{self, Format},
        shacl::Violation,
    },
};

/// What stands for a new resource until it has an address
const NEW: &str = "urn:new:";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Request {
    /// The resources that are changed, with the revisions that the change is based on
    pub resources: BTreeMap<String, i64>,
    /// Resources to add. Statements refer to them as `urn:new:` and the name given here.
    pub create: BTreeMap<String, New>,
    /// Statements in N-Triples. Blank nodes that the descriptions already have keep their labels.
    pub add: String,
    pub remove: String,
    pub explanation: String,
    pub evidence: Option<Evidence>,
    /// Only say what would happen.
    pub validate_only: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct New {
    pub kind: Kind,
    /// The work of a new edition
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub publish: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    /// Missing if the change was only checked
    pub revision: Option<i64>,
    pub created: BTreeMap<String, String>,
    pub works: Vec<String>,
    /// What keeps drafts from being published
    pub problems: Vec<Violation>,
}

/// Applies a change, or only checks it.
pub async fn apply(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    request: &Request,
) -> Result<Applied, AppError> {
    let result = conn
        .transaction(async |conn| {
            let applied = commit(conn, origin, author, request)
                .await
                .map_err(Ended::Error)?;
            if request.validate_only {
                Err(Ended::Checked(applied))
            } else {
                Ok(applied)
            }
        })
        .await;
    match result {
        Ok(applied) => Ok(applied),
        Err(Ended::Checked(applied)) => Ok(Applied {
            revision: None,
            ..applied
        }),
        Err(Ended::Error(error)) => Err(error),
    }
}

/// Why a transaction was rolled back.
enum Ended {
    Checked(Applied),
    Error(AppError),
}

impl From<diesel::result::Error> for Ended {
    fn from(error: diesel::result::Error) -> Self {
        Self::Error(error.into())
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one step after another, in one transaction"
)]
async fn commit(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    request: &Request,
) -> Result<Applied, AppError> {
    take_turns(conn).await?;
    let mut change = ChangeSet::new("edit the graph");
    change.explanation = clean(&request.explanation, false);
    change.evidence.clone_from(&request.evidence);
    change.expected = request
        .resources
        .iter()
        .map(|(id, revision)| (local(id).to_owned(), *revision))
        .collect();
    let mut created: BTreeMap<String, String> = BTreeMap::new();
    // Editions come last, because their work can be new too.
    let (editions, others): (Vec<_>, Vec<_>) = request
        .create
        .iter()
        .partition(|(_, new)| new.kind == Kind::Instance);
    for (name, new) in others.into_iter().chain(editions) {
        if matches!(new.kind, Kind::Item | Kind::Location) {
            return Err(AppError::field(
                "create",
                "Copies and locations are added on the inventory pages.",
            ));
        }
        let parent = match (new.kind, new.parent.as_deref()) {
            (Kind::Instance, None) => {
                return Err(AppError::field(
                    "create",
                    "Say which work the new edition belongs to.",
                ));
            }
            (Kind::Instance, Some(parent)) => {
                match parent.strip_prefix(NEW).and_then(|name| created.get(name)) {
                    Some(id) => Some(id.clone()),
                    None => Some(graph::get_active(conn, local(parent), Kind::Work).await?.id),
                }
            }
            _ => None,
        };
        let state = if new.publish {
            State::Published
        } else {
            State::Draft
        };
        created.insert(
            name.clone(),
            change.entity(new.kind, state, parent.as_deref()),
        );
    }

    let owners: Vec<String> = change.expected.keys().cloned().collect();
    let known = graph::load(conn, &owners).await?;
    let mut errors = Vec::new();
    for quad in read(&request.remove, "remove")? {
        match known
            .iter()
            .find(|stored| stored.triple() == Triple::from(quad.clone()))
        {
            Some(stored) => {
                change.remove.insert(stored.id);
            }
            None => errors.push(FieldError::new(
                "remove",
                format!("There is no such statement: {quad}"),
            )),
        }
    }
    let labels: BTreeSet<&str> = known.iter().flat_map(blank_labels).collect();
    let mut fresh: HashMap<String, BlankNode> = HashMap::new();
    let mut add: Vec<Triple> = Vec::new();
    for quad in read(&request.add, "add")? {
        if quad.graph_name != GraphName::DefaultGraph {
            errors.push(FieldError::new(
                "add",
                "Only the accepted description can be changed, which has no graph name.",
            ));
            break;
        }
        let mut triple = replace(quad.into(), origin, &created);
        // Other labels could belong to something that the description doesn't show.
        let mut own = |node: BlankNode| {
            if labels.contains(node.as_str()) {
                node
            } else {
                fresh.entry(node.as_str().to_owned()).or_default().clone()
            }
        };
        if let NamedOrBlankNode::BlankNode(node) = triple.subject {
            triple.subject = own(node).into();
        }
        if let Term::BlankNode(node) = triple.object {
            triple.object = own(node).into();
        }
        add.push(triple);
    }
    let owners = owners_of(&add, &known, origin, &change);
    for (triple, owner) in add.into_iter().zip(owners) {
        match owner {
            Some(owner) => change.state(&owner, [triple]),
            None => errors.push(FieldError::new(
                "add",
                format!("This statement is about nothing that you are changing. Add its subject and revision to the resources: {triple}"),
            )),
        }
    }
    if !errors.is_empty() {
        return Err(AppError::Invalid {
            message: "The change can’t be made.".to_owned(),
            fields: errors,
        });
    }
    if change.is_empty() {
        return Err(AppError::Validation(
            "There is nothing to change.".to_owned(),
        ));
    }
    let committed = graph::commit(conn, origin, author, &change).await?;
    let touched: Vec<String> = change
        .expected
        .keys()
        .chain(created.values())
        .cloned()
        .collect();
    copies::unchanged(conn, origin, &touched).await?;
    let problems = validate::check(conn, origin, &touched.into_iter().collect()).await?;
    Ok(Applied {
        revision: Some(committed.revision),
        created,
        works: committed.works,
        problems,
    })
}

fn blank_labels(stored: &Stored) -> Vec<&str> {
    let subject = match &stored.quad.subject {
        NamedOrBlankNode::BlankNode(node) => Some(node.as_str()),
        NamedOrBlankNode::NamedNode(_) => None,
    };
    let object = match &stored.quad.object {
        Term::BlankNode(node) => Some(node.as_str()),
        _ => None,
    };
    subject.into_iter().chain(object).collect()
}

fn local(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

fn read(text: &str, field: &str) -> Result<Vec<Quad>, AppError> {
    io::parse_labels(text.as_bytes(), Format::NQuads)
        .map_err(|problem| AppError::field(field, problem.to_string()))
}

/// Gives new resources their addresses.
fn replace(triple: Triple, origin: &Url, created: &BTreeMap<String, String>) -> Triple {
    let address = |node: NamedNode| {
        let id = node
            .as_str()
            .strip_prefix(NEW)
            .and_then(|name| created.get(name));
        id.map_or(node.clone(), |id| {
            NamedNode::new_unchecked(entity_iri(origin, id))
        })
    };
    Triple {
        subject: match triple.subject {
            NamedOrBlankNode::NamedNode(node) => address(node).into(),
            NamedOrBlankNode::BlankNode(node) => node.into(),
        },
        predicate: triple.predicate,
        object: match triple.object {
            Term::NamedNode(node) => address(node).into(),
            other => other,
        },
    }
}

/// Finds whose description each new statement belongs to. Blank nodes belong to whatever leads to
/// them.
fn owners_of(
    add: &[Triple],
    known: &[Stored],
    origin: &Url,
    change: &ChangeSet,
) -> Vec<Option<String>> {
    let editable: BTreeSet<&str> = change
        .expected
        .keys()
        .map(String::as_str)
        .chain(change.create.iter().map(|new| new.id.as_str()))
        .collect();
    let mut blank: HashMap<Term, String> = HashMap::new();
    for stored in known {
        if let (NamedOrBlankNode::BlankNode(node), Some(owner)) =
            (&stored.quad.subject, &stored.owner)
        {
            blank.insert(node.clone().into(), owner.clone());
        }
        if let (Term::BlankNode(_), Some(owner)) = (&stored.quad.object, &stored.owner) {
            blank.insert(stored.quad.object.clone(), owner.clone());
        }
    }
    let owner = |subject: &NamedOrBlankNode, blank: &HashMap<Term, String>| match subject {
        NamedOrBlankNode::BlankNode(node) => blank.get(&Term::from(node.clone())).cloned(),
        NamedOrBlankNode::NamedNode(node) => match local_id(origin, node.as_str()) {
            Some(id) => editable.get(id).map(|id| (*id).to_owned()),
            // What is said about something elsewhere is part of the one description that is edited.
            None if editable.len() == 1 => editable.first().map(|id| (*id).to_owned()),
            None => None,
        },
    };
    loop {
        let before = blank.len();
        for triple in add {
            if matches!(triple.object, Term::BlankNode(_))
                && !blank.contains_key(&triple.object)
                && let Some(owner) = owner(&triple.subject, &blank)
            {
                blank.insert(triple.object.clone(), owner);
            }
        }
        if blank.len() == before {
            break;
        }
    }
    add.iter()
        .map(|triple| owner(&triple.subject, &blank))
        .collect()
}
