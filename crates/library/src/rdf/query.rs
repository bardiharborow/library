//! Questions in SPARQL, <https://www.w3.org/TR/sparql11-query/>. They only read, never leave the
//! database, and stop after a few seconds.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::anyhow;
use diesel_async::AsyncPgConnection;
use oxrdf::{Quad, Term, Triple, Variable};
use sparesults::{QueryResultsFormat, QueryResultsSerializer};
use spareval::{
    CancellationToken, InternalQuad, QueryEvaluationError, QueryEvaluator, QueryResults,
    QueryableDataset,
};
use spargebra::{
    Query,
    algebra::{GraphPattern, QueryDataset},
};
use tokio::runtime::Handle;

use crate::{
    AppError, db,
    graph::{self, ACCEPTED},
    sql::sql,
};

pub const BUDGET: Duration = Duration::from_secs(5);
pub const MAX_ROWS: usize = 1000;
/// How much one part of a question may match
const MAX_MATCHES: i64 = 200_000;
/// After asking about a property this often, all of its statements are read at once.
const LOOKUPS: u32 = 64;

#[derive(Debug)]
pub enum Answer {
    Boolean(bool),
    Table {
        variables: Vec<Variable>,
        rows: Vec<Vec<Option<Term>>>,
        /// Whether there are more
        truncated: bool,
    },
    Graph {
        triples: Vec<Triple>,
        truncated: bool,
    },
}

impl Answer {
    /// Writes a table or a yes or no in a standard format.
    pub fn write(&self, format: QueryResultsFormat) -> anyhow::Result<Vec<u8>> {
        let serializer = QueryResultsSerializer::from_format(format);
        Ok(match self {
            Self::Boolean(value) => serializer.serialize_boolean_to_writer(Vec::new(), *value)?,
            Self::Table {
                variables, rows, ..
            } => {
                let mut writer =
                    serializer.serialize_solutions_to_writer(Vec::new(), variables.clone())?;
                for row in rows {
                    let values = variables.iter().zip(row);
                    writer.serialize(values.filter_map(|(name, term)| {
                        Some((name.as_ref(), term.as_ref()?.as_ref()))
                    }))?;
                }
                writer.finish()?
            }
            Self::Graph { .. } => return Err(anyhow!("a graph isn't a table")),
        })
    }
}

/// Reads a question and refuses what isn't allowed.
pub fn parse(text: &str) -> Result<Query, AppError> {
    let mut parser = spargebra::SparqlParser::new();
    for (prefix, namespace) in super::PREFIXES {
        parser = parser
            .with_prefix(*prefix, *namespace)
            .map_err(anyhow::Error::new)?;
    }
    let query = parser
        .parse_query(text)
        .map_err(|error| AppError::field("query", format!("The query isn’t valid. {error}")))?;
    let (pattern, dataset) = match &query {
        Query::Select {
            pattern, dataset, ..
        }
        | Query::Construct {
            pattern, dataset, ..
        }
        | Query::Ask {
            pattern, dataset, ..
        } => (pattern, dataset),
        Query::Describe { .. } => {
            return Err(AppError::field(
                "query",
                "Use SELECT, ASK or CONSTRUCT instead of DESCRIBE.",
            ));
        }
    };
    if dataset.as_ref().is_some_and(|dataset: &QueryDataset| {
        !dataset.default.is_empty()
            || dataset
                .named
                .as_ref()
                .is_some_and(|named| !named.is_empty())
    }) {
        return Err(AppError::field(
            "query",
            "FROM isn’t allowed. Use GRAPH to choose a graph.",
        ));
    }
    // Expressions can contain patterns as well, and so can property paths. The text of the parsed
    // query has them all.
    if uses_service(pattern) || query.to_sse().contains("(service") {
        return Err(AppError::field(
            "query",
            "SERVICE isn’t allowed, because queries can’t leave the library.",
        ));
    }
    Ok(query)
}

fn uses_service(pattern: &GraphPattern) -> bool {
    match pattern {
        GraphPattern::Service { .. } => true,
        GraphPattern::Join { left, right }
        | GraphPattern::LeftJoin { left, right, .. }
        | GraphPattern::Union { left, right }
        | GraphPattern::Minus { left, right } => uses_service(left) || uses_service(right),
        GraphPattern::Filter { inner, .. }
        | GraphPattern::Graph { inner, .. }
        | GraphPattern::Extend { inner, .. }
        | GraphPattern::OrderBy { inner, .. }
        | GraphPattern::Project { inner, .. }
        | GraphPattern::Distinct { inner }
        | GraphPattern::Reduced { inner }
        | GraphPattern::Slice { inner, .. }
        | GraphPattern::Group { inner, .. } => uses_service(inner),
        _ => false,
    }
}

/// Answers a question from accepted descriptions, or from source graphs with `GRAPH`.
pub async fn run(conn: db::Connection, query: Query) -> Result<Answer, AppError> {
    let handle = Handle::current();
    let task = tokio::task::spawn_blocking(move || evaluate(handle, conn, &query));
    task.await
        .map_err(|error| anyhow!("a query stopped: {error}"))?
}

fn evaluate(handle: Handle, conn: db::Connection, query: &Query) -> Result<Answer, AppError> {
    let token = CancellationToken::new();
    let (timer, done) = (token.clone(), tokio::sync::oneshot::channel::<()>());
    let (finished, waiting) = done;
    handle.spawn(async move {
        if tokio::time::timeout(BUDGET, waiting).await.is_err() {
            timer.cancel();
        }
    });
    let dataset = Dataset(Rc::new(Shared {
        handle,
        conn: RefCell::new(conn),
        terms: RefCell::default(),
        properties: RefCell::default(),
        deadline: Instant::now() + BUDGET,
    }));
    let evaluator = QueryEvaluator::new().with_cancellation_token(token);
    let answer = collect(&evaluator, query, dataset);
    let _ = finished.send(());
    answer.map_err(|error| match error {
        QueryEvaluationError::Cancelled => too_slow(),
        QueryEvaluationError::Dataset(error) => match error.downcast::<Failure>() {
            Ok(failure) => match *failure {
                Failure::TooSlow => too_slow(),
                Failure::TooMuch => AppError::field(
                    "query",
                    "Part of the query matches too much. Say more about what you are looking for.",
                ),
                Failure::Database(error) => error,
            },
            Err(error) => anyhow!(error).into(),
        },
        error => AppError::field("query", format!("The query can’t be answered. {error}")),
    })
}

fn too_slow() -> AppError {
    let seconds = BUDGET.as_secs();
    AppError::field(
        "query",
        format!("The query took longer than {seconds} seconds. Try a narrower one."),
    )
}

fn collect(
    evaluator: &QueryEvaluator,
    query: &Query,
    dataset: Dataset,
) -> Result<Answer, QueryEvaluationError> {
    Ok(match evaluator.prepare(query).execute(dataset)? {
        QueryResults::Boolean(value) => Answer::Boolean(value),
        QueryResults::Solutions(solutions) => {
            let variables = solutions.variables().to_vec();
            let mut rows = Vec::new();
            let mut truncated = false;
            for solution in solutions {
                let solution = solution?;
                if rows.len() == MAX_ROWS {
                    truncated = true;
                    break;
                }
                rows.push(solution.values().to_vec());
            }
            Answer::Table {
                variables,
                rows,
                truncated,
            }
        }
        QueryResults::Graph(graph) => {
            let mut triples = Vec::new();
            let mut truncated = false;
            for triple in graph {
                let triple = triple?;
                if triples.len() == MAX_ROWS {
                    truncated = true;
                    break;
                }
                triples.push(triple);
            }
            Answer::Graph { triples, truncated }
        }
    })
}

#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error("the query took too long")]
    TooSlow,
    #[error("a pattern matches too much")]
    TooMuch,
    #[error(transparent)]
    Database(#[from] AppError),
}

/// A term in the database, or one that a query made up.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Internal {
    Stored(i64),
    Other(Term),
}

/// Subject and object of every current statement with one property
#[derive(Default)]
struct Property {
    lookups: u32,
    loaded: bool,
    /// Whether there are too many to read at once
    too_many: bool,
    by_subject: HashMap<i64, Vec<i64>>,
    by_object: HashMap<i64, Vec<i64>>,
}

struct Shared {
    handle: Handle,
    conn: RefCell<db::Connection>,
    terms: RefCell<(HashMap<i64, Term>, HashMap<Term, Internal>)>,
    properties: RefCell<HashMap<i64, Property>>,
    deadline: Instant,
}

#[derive(Clone)]
struct Dataset(Rc<Shared>);

type Row = (i64, i64, i64, Option<i64>);

impl Dataset {
    fn block<T>(
        &self,
        work: impl AsyncFnOnce(&mut AsyncPgConnection) -> Result<T, AppError>,
    ) -> Result<T, Failure> {
        let left = self.0.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Failure::TooSlow);
        }
        let mut conn = self.0.conn.borrow_mut();
        let result = self
            .0
            .handle
            .block_on(async { tokio::time::timeout(left, work(&mut conn)).await });
        result.map_or(Err(Failure::TooSlow), |result| Ok(result?))
    }

    /// Statements in accepted descriptions, or in source graphs.
    #[expect(clippy::option_option, reason = "the default graph is also a graph")]
    fn rows(
        &self,
        subject: Option<i64>,
        predicate: Option<i64>,
        object: Option<i64>,
        graph: Option<Option<i64>>,
    ) -> Result<Vec<Row>, Failure> {
        if let (Some(predicate), Some(None)) = (predicate, graph)
            && let Some(rows) = self.cached(subject, predicate, object)?
        {
            return Ok(rows);
        }
        let rows: Vec<Row> = self.block(async |conn| {
            let mut query = sql(
                "SELECT jsonb_build_array(subject_id, predicate_id, object_id, CASE WHEN graphs.kind = 'accepted' THEN NULL ELSE name.id END)
                FROM quads JOIN graphs ON graphs.id = graph_id
                LEFT JOIN terms AS name ON name.kind = 1 AND literal_hash(name.value) = literal_hash(graphs.name) AND name.value = graphs.name
                WHERE removed_in IS NULL",
            );
            let fixed = [("subject_id", subject), ("predicate_id", predicate), ("object_id", object)];
            for (column, id) in fixed {
                if let Some(id) = id {
                    let id = query.placeholder(id);
                    query.push(&format!(" AND {column} = {id}"));
                }
            }
            match graph {
                Some(None) => {
                    let name = query.placeholder(ACCEPTED);
                    query.push(&format!(" AND graph_id = (SELECT id FROM graphs WHERE name = {name})"));
                }
                Some(Some(id)) => {
                    let id = query.placeholder(id);
                    query.push(&format!(" AND graphs.kind = 'source' AND name.id = {id}"));
                }
                None => query.push(" AND graphs.kind = 'source' AND name.id IS NOT NULL"),
            }
            let limit = query.placeholder(MAX_MATCHES + 1);
            query.push(&format!(" LIMIT {limit}"));
            query.values(conn).await
        })?;
        if i64::try_from(rows.len()).is_ok_and(|found| found > MAX_MATCHES) {
            return Err(Failure::TooMuch);
        }
        Ok(rows)
    }

    /// Joins ask about one property again and again, for different subjects.
    fn cached(
        &self,
        subject: Option<i64>,
        predicate: i64,
        object: Option<i64>,
    ) -> Result<Option<Vec<Row>>, Failure> {
        let mut properties = self.0.properties.borrow_mut();
        let property = properties.entry(predicate).or_default();
        property.lookups += 1;
        if !property.loaded && !property.too_many && property.lookups > LOOKUPS {
            let pairs: Vec<(i64, i64)> = self.block(async |conn| {
                sql("SELECT jsonb_build_array(subject_id, object_id) FROM quads
                    WHERE removed_in IS NULL AND predicate_id = $1
                        AND graph_id = (SELECT id FROM graphs WHERE name = $2) LIMIT $3")
                .bind(predicate)
                .bind(ACCEPTED)
                .bind(MAX_MATCHES + 1)
                .values(conn)
                .await
            })?;
            if i64::try_from(pairs.len()).is_ok_and(|found| found > MAX_MATCHES) {
                property.too_many = true;
            } else {
                for (s, o) in pairs {
                    property.by_subject.entry(s).or_default().push(o);
                    property.by_object.entry(o).or_default().push(s);
                }
                property.loaded = true;
            }
        }
        if !property.loaded {
            return Ok(None);
        }
        let of = |map: &HashMap<i64, Vec<i64>>, id: i64| map.get(&id).cloned().unwrap_or_default();
        let pairs: Vec<(i64, i64)> = match (subject, object) {
            (Some(s), Some(o)) => of(&property.by_subject, s)
                .into_iter()
                .filter(|other| *other == o)
                .map(|o| (s, o))
                .collect(),
            (Some(s), None) => of(&property.by_subject, s)
                .into_iter()
                .map(|o| (s, o))
                .collect(),
            (None, Some(o)) => of(&property.by_object, o)
                .into_iter()
                .map(|s| (s, o))
                .collect(),
            (None, None) => property
                .by_subject
                .iter()
                .flat_map(|(s, all)| all.iter().map(|o| (*s, *o)))
                .collect(),
        };
        Ok(Some(
            pairs
                .into_iter()
                .map(|(s, o)| (s, predicate, o, None))
                .collect(),
        ))
    }
}

impl QueryableDataset<'static> for Dataset {
    type InternalTerm = Internal;
    type Error = Failure;

    fn internal_quads_for_pattern(
        &self,
        subject: Option<&Internal>,
        predicate: Option<&Internal>,
        object: Option<&Internal>,
        graph_name: Option<Option<&Internal>>,
    ) -> impl Iterator<Item = Result<InternalQuad<Internal>, Failure>> + use<> {
        let id = |term: Option<&Internal>| match term {
            None => Ok(None),
            Some(Internal::Stored(id)) => Ok(Some(*id)),
            // Nothing is stated about a term that isn't stored.
            Some(Internal::Other(_)) => Err(()),
        };
        let graph = match graph_name {
            None => Ok(None),
            Some(None) => Ok(Some(None)),
            Some(name) => id(name).map(Some),
        };
        let rows = match (id(subject), id(predicate), id(object), graph) {
            (Ok(s), Ok(p), Ok(o), Ok(g)) => self.rows(s, p, o, g),
            _ => Ok(Vec::new()),
        };
        let (rows, error) = match rows {
            Ok(rows) => (rows, None),
            Err(error) => (Vec::new(), Some(Err(error))),
        };
        let quads = rows.into_iter().map(|(s, p, o, g)| {
            Ok(InternalQuad {
                subject: Internal::Stored(s),
                predicate: Internal::Stored(p),
                object: Internal::Stored(o),
                graph_name: g.map(Internal::Stored),
            })
        });
        error.into_iter().chain(quads)
    }

    fn internalize_term(&self, term: Term) -> Result<Internal, Failure> {
        if let Some(known) = self.0.terms.borrow().1.get(&term) {
            return Ok(known.clone());
        }
        let id = self.block(async |conn| graph::term_id(conn, &term).await)?;
        let internal = id.map_or_else(|| Internal::Other(term.clone()), Internal::Stored);
        self.0.terms.borrow_mut().1.insert(term, internal.clone());
        Ok(internal)
    }

    fn externalize_term(&self, term: Internal) -> Result<Term, Failure> {
        let id = match term {
            Internal::Other(term) => return Ok(term),
            Internal::Stored(id) => id,
        };
        if let Some(known) = self.0.terms.borrow().0.get(&id) {
            return Ok(known.clone());
        }
        let term = self.block(async |conn| graph::term_by_id(conn, id).await)?;
        self.0.terms.borrow_mut().0.insert(id, term.clone());
        Ok(term)
    }
}

/// For writing a constructed graph in one of the RDF formats.
pub fn quads(triples: &[Triple]) -> Vec<Quad> {
    super::io::quads(triples.iter().cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_reading_is_allowed() {
        assert!(parse("SELECT * { ?w a bf:Work }").is_ok());
        for query in [
            "DELETE WHERE { ?s ?p ?o }",
            "LOAD <http://example.org/>",
            "DESCRIBE <http://example.org/>",
            "SELECT * FROM <http://example.org/> { ?s ?p ?o }",
            "SELECT * { SERVICE <http://example.org/> { ?s ?p ?o } }",
            "SELECT * { ?s ?p ?o FILTER EXISTS { SERVICE <http://example.org/> { ?s ?p ?o } } }",
            "SELECT * { { SELECT * { SERVICE SILENT ?s { ?s ?p ?o } } } }",
            "nonsense",
        ] {
            assert!(
                matches!(parse(query), Err(AppError::Invalid { .. })),
                "{query}"
            );
        }
    }
}
