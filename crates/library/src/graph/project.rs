//! Copies accepted statements into the tables of `bibframe_diesel`, which pages, search and OPDS read.
//!
//! What those tables can't hold, such as terms from other vocabularies, stays in the dataset only. The
//! tables insist on the domains and ranges that BIBFRAME declares, so classes that follow from a
//! statement are added here, but not to the dataset.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use anyhow::Context;
use bibframe_diesel::{
    models::{NewLiteral, ResourceClass},
    schema::{literal, resource, resource_class, resource_link, resource_relationship_both},
    terms::{Class, LinkProperty, LiteralProperty, ResourceProperty},
};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use serde::Deserialize;

use crate::{
    AppError,
    rdf::{BF, RDF, RDFS},
    sql::sql,
};

#[derive(Debug, Deserialize)]
struct Statement {
    s: i64,
    p: String,
    o: i64,
    o_kind: i16,
    value: String,
    datatype: Option<String>,
    language: Option<String>,
}

enum Meaning {
    Class(Class),
    Literal(LiteralProperty),
    Link(LinkProperty),
    /// Read backwards, as `titleOf` is
    Backwards(LinkProperty),
    Relationship(ResourceProperty),
}

/// What a statement says in BIBFRAME, if anything.
fn meaning(statement: &Statement) -> Option<Meaning> {
    let is_literal = statement.o_kind == 3;
    if statement.p == format!("{RDF}type") {
        return statement
            .value
            .strip_prefix(BF)?
            .parse()
            .ok()
            .map(Meaning::Class);
    }
    if statement.p == format!("{RDFS}label") {
        return is_literal.then_some(Meaning::Literal(LiteralProperty::Label));
    }
    if statement.p == format!("{RDF}value") {
        return is_literal.then_some(Meaning::Literal(LiteralProperty::Value));
    }
    let name = statement.p.strip_prefix(BF)?;
    if is_literal {
        return name.parse().ok().map(Meaning::Literal);
    }
    if let Ok(property) = name.parse() {
        return Some(Meaning::Link(property));
    }
    if let Ok(property) = name.parse() {
        return Some(Meaning::Relationship(property));
    }
    let mut links = LinkProperty::ALL.iter();
    links
        .find(|link| link.inverse_name() == Some(name))
        .map(|link| Meaning::Backwards(*link))
}

/// Properties whose statements also say something about their object.
fn two_way() -> Vec<String> {
    let inverses = LinkProperty::ALL
        .iter()
        .filter_map(|link| link.inverse_name());
    let relationships = ResourceProperty::ALL
        .iter()
        .map(|property| property.as_str());
    inverses
        .chain(relationships)
        .map(|name| format!("{BF}{name}"))
        .collect()
}

#[derive(Default)]
struct Wanted {
    classes: BTreeMap<i64, BTreeSet<Class>>,
    literals: Vec<(i64, LiteralProperty, Statement)>,
    links: HashSet<(i64, LinkProperty, i64)>,
    relationships: HashSet<(i64, ResourceProperty, i64)>,
}

impl Wanted {
    fn require(&mut self, node: i64, class: Option<Class>) {
        if let Some(class) = class {
            self.classes.entry(node).or_default().insert(class);
        }
    }
}

/// Makes the tables match the dataset for these nodes, which are IDs in `terms`.
pub async fn project(conn: &mut AsyncPgConnection, nodes: &BTreeSet<i64>) -> Result<(), AppError> {
    if nodes.is_empty() {
        return Ok(());
    }
    let all: Vec<i64> = nodes.iter().copied().collect();
    for chunk in all.chunks(2000) {
        project_some(conn, chunk).await?;
    }
    Ok(())
}

async fn project_some(conn: &mut AsyncPgConnection, nodes: &[i64]) -> Result<(), AppError> {
    // Anything that is the object of many statements, such as a language, is only read as a subject.
    let statements: Vec<Statement> = sql(
        "SELECT subject_id AS s, p.value AS p, object_id AS o, o.kind AS o_kind, o.value,
            o.datatype, o.language
        FROM (
            SELECT id, subject_id, predicate_id, object_id FROM quads
            WHERE subject_id = ANY ($1) AND removed_in IS NULL AND graph_id = (SELECT id FROM graphs WHERE kind = 'accepted')
            UNION
            SELECT id, subject_id, predicate_id, object_id FROM quads
            WHERE object_id = ANY ($1) AND removed_in IS NULL AND graph_id = (SELECT id FROM graphs WHERE kind = 'accepted')
                AND predicate_id IN (SELECT id FROM terms WHERE kind = 1 AND literal_hash(value) IN
                    (SELECT literal_hash(name) FROM unnest($2::text[]) AS name))
        ) AS quads JOIN terms AS p ON p.id = predicate_id JOIN terms AS o ON o.id = object_id
        ORDER BY quads.id",
    )
    .bind(nodes.to_vec())
    .bind(two_way())
    .all(conn)
    .await?;

    let mut wanted = Wanted::default();
    for statement in statements {
        let (s, o) = (statement.s, statement.o);
        match meaning(&statement) {
            Some(Meaning::Class(class)) => wanted.require(s, Some(class)),
            Some(Meaning::Literal(property)) => {
                wanted.require(s, property.domain());
                wanted.literals.push((s, property, statement));
            }
            Some(Meaning::Link(property)) => link(&mut wanted, s, property, o),
            Some(Meaning::Backwards(property)) => link(&mut wanted, o, property, s),
            Some(Meaning::Relationship(property)) => {
                wanted.require(s, property.domain());
                wanted.require(o, property.range());
                wanted.relationships.insert((s, property, o));
                if let Some(inverse) = property.inverse() {
                    wanted.relationships.insert((o, inverse, s));
                }
            }
            None => {}
        }
    }

    let mut used: BTreeSet<i64> = wanted.classes.keys().copied().collect();
    used.extend(wanted.literals.iter().map(|(node, ..)| *node));
    used.extend(wanted.links.iter().flat_map(|(s, _, o)| [*s, *o]));
    used.extend(wanted.relationships.iter().flat_map(|(s, _, o)| [*s, *o]));
    let rows = rows(conn, nodes, &used).await?;
    let row = |node: i64| rows.get(&node).copied().context("a node has no row");
    let touched: Vec<i64> = nodes
        .iter()
        .filter_map(|node| rows.get(node).copied())
        .collect();

    let mut classes = BTreeSet::new();
    for (node, stated) in &wanted.classes {
        for class in stated {
            // The order that triggers need, so that sessions can't deadlock.
            classes.insert((class.class_table(), *class, row(*node)?));
        }
    }
    write_classes(conn, &touched, &classes).await?;
    write_literals(conn, &touched, &wanted.literals, &rows).await?;

    let mut links = HashSet::new();
    for (s, property, o) in &wanted.links {
        links.insert((row(*s)?, *property, row(*o)?));
    }
    write_links(conn, &touched, links).await?;
    let mut relationships = HashSet::new();
    for (s, property, o) in &wanted.relationships {
        relationships.insert((row(*s)?, *property, row(*o)?));
    }
    write_relationships(conn, &touched, relationships).await?;

    // Blank nodes that nothing mentions any more.
    sql("DELETE FROM resource WHERE id IN (
            SELECT resource_id FROM blank_resources WHERE term_id = ANY ($1) AND NOT EXISTS (
                SELECT FROM quads WHERE removed_in IS NULL AND (subject_id = term_id OR object_id = term_id)))")
        .bind(nodes.to_vec())
        .run(conn)
        .await?;
    Ok(())
}

fn link(wanted: &mut Wanted, subject: i64, property: LinkProperty, object: i64) {
    wanted.require(subject, property.domain());
    wanted.require(object, property.range());
    wanted.links.insert((subject, property, object));
}

/// The rows in `resource` for terms, adding those that are used and missing.
async fn rows(
    conn: &mut AsyncPgConnection,
    nodes: &[i64],
    used: &BTreeSet<i64>,
) -> Result<HashMap<i64, i64>, AppError> {
    let used: Vec<i64> = used.iter().copied().collect();
    let iris: Vec<String> =
        sql("SELECT value FROM terms WHERE id = ANY ($1) AND kind = 1 ORDER BY value")
            .bind(used.clone())
            .values(conn)
            .await?;
    for iri in iris.chunks(1000) {
        let new: Vec<_> = iri.iter().map(|iri| resource::iri.eq(iri)).collect();
        diesel::insert_into(resource::table)
            .values(new)
            .on_conflict_do_nothing()
            .execute(conn)
            .await?;
    }
    let blank: Vec<i64> = sql("SELECT id FROM terms WHERE id = ANY ($1) AND kind = 2
            AND NOT EXISTS (SELECT FROM blank_resources WHERE term_id = terms.id) ORDER BY id")
    .bind(used.clone())
    .values(conn)
    .await?;
    if !blank.is_empty() {
        let new: Vec<_> = blank
            .iter()
            .map(|_| resource::iri.eq(None::<&str>))
            .collect();
        let ids: Vec<i64> = diesel::insert_into(resource::table)
            .values(new)
            .returning(resource::id)
            .get_results(conn)
            .await?;
        sql("INSERT INTO blank_resources (term_id, resource_id) SELECT * FROM unnest($1, $2)")
            .bind(blank)
            .bind(ids)
            .run(conn)
            .await?;
    }
    let mut wanted = used;
    wanted.extend(nodes);
    let found: Vec<(i64, i64)> = sql(
        "SELECT jsonb_build_array(term_id, resource_id) FROM blank_resources WHERE term_id = ANY ($1)
        UNION ALL
        SELECT jsonb_build_array(terms.id, resource.id) FROM terms
            JOIN resource ON resource.iri = terms.value WHERE terms.id = ANY ($1) AND terms.kind = 1",
    )
    .bind(wanted)
    .values(conn)
    .await?;
    Ok(found.into_iter().collect())
}

async fn write_classes(
    conn: &mut AsyncPgConnection,
    touched: &[i64],
    classes: &BTreeSet<(&'static str, Class, i64)>,
) -> Result<(), AppError> {
    let rows: Vec<ResourceClass> = classes
        .iter()
        .map(|(_, class, resource_id)| ResourceClass {
            resource_id: *resource_id,
            class: *class,
        })
        .collect();
    for rows in rows.chunks(5000) {
        diesel::insert_into(resource_class::table)
            .values(rows)
            .on_conflict_do_nothing()
            .execute(conn)
            .await?;
    }
    let stated: HashSet<(i64, Class)> =
        classes.iter().map(|(_, class, id)| (*id, *class)).collect();
    let existing: Vec<(i64, Class)> = resource_class::table
        .filter(resource_class::resource_id.eq_any(touched))
        .select((resource_class::resource_id, resource_class::class))
        .load(conn)
        .await?;
    for (id, class) in existing {
        if stated.contains(&(id, class)) {
            continue;
        }
        // Something else may need this class because it links here.
        let needing: Vec<LinkProperty> = LinkProperty::ALL
            .iter()
            .copied()
            .filter(|link| link.range().is_some_and(|range| class.is_a(range)))
            .collect();
        let needed = !needing.is_empty()
            && diesel::select(diesel::dsl::exists(
                resource_link::table
                    .filter(resource_link::object_id.eq(id))
                    .filter(resource_link::property.eq_any(needing)),
            ))
            .get_result::<bool>(conn)
            .await?;
        if !needed {
            diesel::delete(resource_class::table.find((id, class)))
                .execute(conn)
                .await?;
        }
    }
    Ok(())
}

async fn write_literals(
    conn: &mut AsyncPgConnection,
    touched: &[i64],
    literals: &[(i64, LiteralProperty, Statement)],
    rows: &HashMap<i64, i64>,
) -> Result<(), AppError> {
    diesel::delete(literal::table.filter(literal::resource_id.eq_any(touched)))
        .execute(conn)
        .await?;
    let mut positions: HashMap<(i64, LiteralProperty), i32> = HashMap::new();
    let mut new = Vec::new();
    for (node, property, statement) in literals {
        let Some(resource_id) = rows.get(node).copied() else {
            continue;
        };
        let position = positions.entry((resource_id, *property)).or_default();
        new.push(NewLiteral {
            position: *position,
            language: statement.language.as_deref(),
            datatype: statement.datatype.as_deref(),
            ..NewLiteral::new(resource_id, *property, &statement.value)
        });
        *position += 1;
    }
    for new in new.chunks(2000) {
        diesel::insert_into(literal::table)
            .values(new)
            .on_conflict_do_nothing()
            .execute(conn)
            .await?;
    }
    Ok(())
}

/// Pairs by table, in an order that is the same for every session
type Pairs = BTreeMap<&'static str, Vec<(i64, i64)>>;

async fn change_links(
    conn: &mut AsyncPgConnection,
    add: bool,
    pairs: Pairs,
) -> Result<(), AppError> {
    for (table, mut pairs) in pairs {
        pairs.sort_unstable();
        // The name of the table comes from the crate, never from input.
        let text = if add {
            format!(
                "INSERT INTO \"{table}\" (subject_id, object_id) SELECT * FROM unnest($1, $2)
                ON CONFLICT DO NOTHING"
            )
        } else {
            format!(
                "DELETE FROM \"{table}\" WHERE (subject_id, object_id) IN (SELECT * FROM unnest($1, $2))"
            )
        };
        let (subjects, objects): (Vec<i64>, Vec<i64>) = pairs.into_iter().unzip();
        sql(text).bind(subjects).bind(objects).run(conn).await?;
    }
    Ok(())
}

async fn write_links(
    conn: &mut AsyncPgConnection,
    touched: &[i64],
    wanted: HashSet<(i64, LinkProperty, i64)>,
) -> Result<(), AppError> {
    let existing: HashSet<(i64, LinkProperty, i64)> = resource_link::table
        .filter(resource_link::subject_id.eq_any(touched))
        .select((
            resource_link::subject_id,
            resource_link::property,
            resource_link::object_id,
        ))
        .load(conn)
        .await?
        .into_iter()
        .collect();
    let by_table = |links: Vec<&(i64, LinkProperty, i64)>| {
        let mut pairs = Pairs::new();
        for (s, property, o) in links {
            pairs.entry(property.table()).or_default().push((*s, *o));
        }
        pairs
    };
    change_links(
        conn,
        false,
        by_table(existing.difference(&wanted).collect()),
    )
    .await?;
    change_links(conn, true, by_table(wanted.difference(&existing).collect())).await
}

async fn write_relationships(
    conn: &mut AsyncPgConnection,
    touched: &[i64],
    wanted: HashSet<(i64, ResourceProperty, i64)>,
) -> Result<(), AppError> {
    type Row = (i64, ResourceProperty, i64);
    let existing: HashSet<Row> = resource_relationship_both::table
        .filter(resource_relationship_both::subject_id.eq_any(touched))
        .select((
            resource_relationship_both::subject_id,
            resource_relationship_both::property,
            resource_relationship_both::object_id,
        ))
        .load(conn)
        .await?
        .into_iter()
        .collect();
    for (add, rows) in [
        (
            false,
            existing.difference(&wanted).copied().collect::<Vec<_>>(),
        ),
        (true, wanted.difference(&existing).copied().collect()),
    ] {
        let mut pairs = Pairs::new();
        let mut others = BTreeSet::new();
        for (s, property, o) in rows {
            let inverse = property.inverse();
            // A statement and its inverse are one row, in the direction of the property that comes first.
            let (s, property, o) = match inverse {
                Some(inverse) if inverse < property => (o, inverse, s),
                Some(inverse)
                    if inverse == property && o < s && property.link_table().is_none() =>
                {
                    (o, property, s)
                }
                _ => (s, property, o),
            };
            if let Some(table) = property.link_table() {
                pairs.entry(table).or_default().push((s, o));
                // The database turns a symmetric one around if only the other end fits.
                if !add && inverse == Some(property) {
                    pairs.entry(table).or_default().push((o, s));
                }
            } else {
                others.insert((property.as_str(), s, o));
            }
        }
        change_links(conn, add, pairs).await?;
        for (property, s, o) in others {
            let text = if add {
                "INSERT INTO resource_relationship (subject_id, property, object_id)
                VALUES ($1, $2::resource_property, $3) ON CONFLICT DO NOTHING"
            } else {
                "DELETE FROM resource_relationship
                WHERE subject_id = $1 AND property = $2::resource_property AND object_id = $3"
            };
            sql(text).bind(s).bind(property).bind(o).run(conn).await?;
        }
    }
    Ok(())
}
