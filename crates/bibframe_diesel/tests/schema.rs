//! The migrations, `schema.rs` and the ontology agree with each other.

mod common;

use bibframe_diesel::MIGRATIONS;
use bibframe_diesel::terms::{Class, LinkProperty, LiteralProperty, ResourceProperty};
use common::Database;
use diesel::prelude::*;
use diesel::sql_types::Text;
use diesel_migrations::MigrationHarness;
use std::collections::{BTreeMap, BTreeSet};

#[derive(QueryableByName)]
struct Name {
    #[diesel(sql_type = Text)]
    name: String,
}

fn names(conn: &mut PgConnection, query: &str) -> Vec<String> {
    let rows: Vec<Name> = diesel::sql_query(query).load(conn).unwrap();
    rows.into_iter().map(|row| row.name).collect()
}

const OBJECTS: &str = "
    SELECT relname::text AS name FROM pg_class
    WHERE relnamespace = 'public'::regnamespace AND relname NOT LIKE '\\_\\_diesel%'
    UNION ALL SELECT typname::text FROM pg_type
    WHERE typnamespace = 'public'::regnamespace AND typname NOT LIKE '%\\_\\_diesel%'
    UNION ALL SELECT proname::text FROM pg_proc WHERE pronamespace = 'public'::regnamespace
    ORDER BY name";

#[test]
fn migrations_run_up_down_and_up() {
    let database = Database::create();
    let conn = &mut database.connect();
    let first = names(conn, OBJECTS);
    assert!(first.len() > 190);

    conn.revert_all_migrations(MIGRATIONS).unwrap();
    assert_eq!(names(conn, OBJECTS), Vec::<String>::new());

    conn.run_pending_migrations(MIGRATIONS).unwrap();
    assert_eq!(names(conn, OBJECTS), first);
}

/// Reads `table.column type` lines out of `schema.rs`.
fn declared_columns() -> BTreeSet<String> {
    let mut columns = BTreeSet::new();
    let mut table = None;
    for line in include_str!("../src/schema.rs").lines().map(str::trim) {
        if let Some((name, _)) = line.split_once(" (").filter(|_| line.ends_with(") {")) {
            table = Some(name);
        } else if line == "}" {
            table = None;
        } else if let (Some(table), Some((column, kind))) = (table, line.split_once(" -> ")) {
            let kind = kind.trim_end_matches(',');
            columns.insert(format!("{table}.{column} {kind}"));
        }
    }
    columns
}

#[test]
fn schema_rs_matches_the_database() {
    let database = Database::create();
    let conn = &mut database.connect();
    // PostgreSQL reports every view column as nullable, so skip that for views.
    let actual = names(
        conn,
        "SELECT format(
            CASE WHEN is_nullable = 'YES' AND table_type = 'BASE TABLE'
                THEN '%s.%s Nullable<%s>' ELSE '%s.%s %s' END,
            table_name, column_name,
            CASE udt_name
                WHEN 'int8' THEN 'Int8' WHEN 'int4' THEN 'Int4' WHEN 'text' THEN 'Text'
                WHEN '_text' THEN 'Array<Text>'
                WHEN 'literal_property' THEN 'LiteralProperty'
                WHEN 'resource_property' THEN 'ResourceProperty'
                ELSE udt_name END) AS name
        FROM information_schema.columns JOIN information_schema.tables
            USING (table_schema, table_name)
        WHERE table_schema = 'public' AND table_name NOT LIKE '\\_\\_diesel%'",
    );
    let views = names(
        conn,
        "SELECT table_name::text AS name FROM information_schema.views
        WHERE table_schema = 'public'",
    );
    let declared = declared_columns().into_iter().map(|column| {
        let view = views.iter().any(|v| column.starts_with(&format!("{v}.")));
        match column.split_once(" Nullable<") {
            Some((name, kind)) if view => format!("{name} {}", kind.trim_end_matches('>')),
            _ => column,
        }
    });
    assert_eq!(
        declared.collect::<BTreeSet<_>>(),
        actual.into_iter().collect()
    );
}

/// Every term in the ontology file, by kind, read separately from the generator.
fn ontology_terms() -> BTreeMap<String, BTreeSet<String>> {
    const ABOUT: (&str, &str) = ("http://www.w3.org/1999/02/22-rdf-syntax-ns#", "about");
    let rdf = include_str!("../ontology/bibframe-3.0.1.rdf");
    let document = roxmltree::Document::parse(rdf).unwrap();
    let mut terms: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for node in document.root_element().children() {
        let Some(name) = node
            .attribute(ABOUT)
            .and_then(|iri| iri.strip_prefix(Class::NAMESPACE))
        else {
            continue;
        };
        let kind = match node.tag_name().name() {
            "SymmetricProperty" => "ObjectProperty",
            kind => kind,
        };
        terms.entry(kind.into()).or_default().insert(name.into());
    }
    terms
}

fn set<T: ToString>(terms: impl IntoIterator<Item = T>) -> BTreeSet<String> {
    terms.into_iter().map(|term| term.to_string()).collect()
}

#[test]
fn every_term_has_a_place() {
    let database = Database::create();
    let conn = &mut database.connect();
    let terms = ontology_terms();
    assert_eq!(terms["Class"].len(), 224);
    assert_eq!(terms["ObjectProperty"].len(), 162);
    assert_eq!(terms["DatatypeProperty"].len(), 69);

    assert_eq!(set(Class::ALL), terms["Class"]);
    assert_eq!(set(names(conn, "SELECT name FROM class")), terms["Class"]);
    let tables = set(names(
        conn,
        "SELECT table_name::text AS name FROM information_schema.tables
        WHERE table_schema = 'public' AND table_type = 'BASE TABLE'",
    ));
    for class in Class::ALL {
        assert!(tables.contains(class.class_table()), "no table for {class}");
    }

    let literals = names(
        conn,
        "SELECT unnest(enum_range(NULL::literal_property))::text AS name",
    );
    assert_eq!(set(&literals), set(LiteralProperty::ALL));
    let mut expected = terms["DatatypeProperty"].clone();
    expected.extend(["rdfs:label".into(), "rdf:value".into()]);
    assert_eq!(set(&literals), expected);

    let relationships = names(
        conn,
        "SELECT unnest(enum_range(NULL::resource_property))::text AS name",
    );
    assert_eq!(set(&relationships), set(ResourceProperty::ALL));
    for link in LinkProperty::ALL {
        assert!(tables.contains(link.table()), "no table for {link}");
    }
    for property in ResourceProperty::ALL {
        let typed = property.domain().is_some() || property.range().is_some();
        assert_eq!(property.link_table().is_some(), typed, "{property}");
        if let Some(table) = property.link_table() {
            assert!(tables.contains(table), "no table for {property}");
        }
    }
    let inverses = LinkProperty::ALL
        .iter()
        .filter_map(|link| link.inverse_name());
    let mut covered = set(&relationships);
    covered.extend(set(LinkProperty::ALL));
    covered.extend(set(inverses));
    assert_eq!(covered, terms["ObjectProperty"]);
    assert_eq!(LinkProperty::ALL.len() + relationships.len() + 11, 162);
}

#[test]
fn rust_and_sql_agree_on_terms() {
    let database = Database::create();
    let conn = &mut database.connect();
    for (sql, rust) in [
        (
            "SELECT concat_ws(' ', name, class_table, parent) AS name FROM class",
            set(Class::ALL.iter().map(|class| {
                let parent = class.parent().map(|p| format!(" {p}")).unwrap_or_default();
                format!("{class} {}{parent}", class.class_table())
            })),
        ),
        (
            "SELECT concat_ws(' ', p, resource_property_inverse(p)) AS name
            FROM unnest(enum_range(NULL::resource_property)) AS p",
            set(ResourceProperty::ALL.iter().map(|property| {
                let inverse = property
                    .inverse()
                    .map(|p| format!(" {p}"))
                    .unwrap_or_default();
                format!("{property}{inverse}")
            })),
        ),
        (
            "SELECT concat_ws(' ', p, resource_property_has_link_table(p)) AS name
            FROM unnest(enum_range(NULL::resource_property)) AS p",
            set(ResourceProperty::ALL.iter().map(|property| {
                let flag = if property.link_table().is_some() {
                    "t"
                } else {
                    "f"
                };
                format!("{property} {flag}")
            })),
        ),
        (
            "SELECT concat_ws(' ', p, literal_property_domain(p)) AS name
            FROM unnest(enum_range(NULL::literal_property)) AS p",
            set(LiteralProperty::ALL.iter().map(|property| {
                let domain = property
                    .domain()
                    .map(|c| format!(" {c}"))
                    .unwrap_or_default();
                format!("{property}{domain}")
            })),
        ),
    ] {
        assert_eq!(set(names(conn, sql)), rust);
    }
}

#[test]
fn every_foreign_key_is_indexed() {
    let database = Database::create();
    let conn = &mut database.connect();
    let missing = names(
        conn,
        "SELECT conrelid::regclass::text || '.' || conname AS name FROM pg_constraint c
        WHERE contype = 'f' AND NOT EXISTS (
            SELECT FROM pg_index i WHERE i.indrelid = c.conrelid AND i.indkey[0] = c.conkey[1])",
    );
    assert_eq!(missing, Vec::<String>::new());
}
