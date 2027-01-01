//! Turns the BIBFRAME ontology into a migration, `schema.rs`, models and enums.

pub mod ontology;

use ontology::{Ontology, PURE_INVERSES, Property};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MIGRATION: &str = "migrations/2027-01-02-000002_bibframe_3_0_1";
const RUST_HEADER: &str =
    "// @generated from ontology/bibframe-3.0.1.rdf by `cargo run -p bibframe_diesel_codegen`.\n\n";
const SQL_HEADER: &str =
    "-- Generated from ontology/bibframe-3.0.1.rdf by `cargo run -p bibframe_diesel_codegen`.\n\n";

/// Literal properties that BIBFRAME data relies on but borrows from RDF.
const BORROWED_LITERALS: [(&str, &str, &str); 2] = [
    (
        "Label",
        "rdfs:label",
        "Human-readable name of the resource (RDF Schema)",
    ),
    (
        "Value",
        "rdf:value",
        "Main value of the resource, such as the digits of an ISBN (RDF)",
    ),
];

/// Handwritten views that show common details as columns.
const DETAIL_VIEWS: [&str; 4] = [
    "title_detail",
    "identifier_detail",
    "contribution_detail",
    "provision_activity_detail",
];

/// Every generated file, with its absolute path.
pub fn render() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let rdf = std::fs::read_to_string(root.join("ontology/bibframe-3.0.1.rdf"))
        .expect("the ontology file is readable");
    let ontology = ontology::parse(&rdf);
    let tables = Tables::new(&ontology);
    vec![
        (
            root.join(MIGRATION).join("up.sql"),
            up_sql(&ontology, &tables),
        ),
        (root.join(MIGRATION).join("down.sql"), down_sql(&tables)),
        (root.join("src/schema.rs"), rustfmt(&schema_rs(&tables))),
        (
            root.join("src/generated/models.rs"),
            rustfmt(&models_rs(&tables)),
        ),
        (
            root.join("src/generated/terms.rs"),
            rustfmt(&terms_rs(&ontology)),
        ),
    ]
}

struct ClassTable {
    name: String,
    class: String,
    definition: String,
}

struct LinkTable {
    name: String,
    property: String,
    definition: String,
    /// Table that each end refers to.
    subject: String,
    object: String,
    /// Class to check objects for, when it is too specific to have a table.
    object_subclass: Option<String>,
    symmetric: bool,
}

struct Tables {
    classes: Vec<ClassTable>,
    links: Vec<LinkTable>,
    /// Link tables for the properties below `relatedTo` that have a domain or range.
    relationships: Vec<LinkTable>,
}

impl Tables {
    fn new(ontology: &Ontology) -> Self {
        let classes: Vec<_> = ontology
            .classes
            .iter()
            .filter(|class| class.parent.is_none())
            .map(|class| ClassTable {
                name: snake(&class.name),
                class: class.name.clone(),
                definition: class.definition.clone(),
            })
            .collect();
        let table = |property: &Property| LinkTable {
            name: link_table(ontology, property),
            property: property.name.clone(),
            definition: property.definition.clone(),
            subject: end_table(ontology, &property.domain),
            object: end_table(ontology, &property.range),
            object_subclass: property
                .range
                .clone()
                .filter(|class| ontology.root(class) != class),
            symmetric: property.inverse.as_ref() == Some(&property.name),
        };
        let links: Vec<_> = ontology.links.iter().map(table).collect();
        let relationships: Vec<_> = ontology
            .relationships
            .iter()
            .filter(|p| p.is_typed() && ontology.stored(p).name == p.name)
            .map(table)
            .collect();
        for property in ontology.links.iter().chain(&ontology.relationships) {
            if let Some(class) = &property.domain {
                let root = ontology.root(class);
                assert_eq!(root, class, "{} needs a subject check", property.name);
            }
        }

        let core = [
            "resource",
            "class",
            "resource_class",
            "literal",
            "resource_relationship",
            "resource_relationship_both",
            "resource_link",
            "typed_relationship",
            "orphaned_resource",
        ];
        let mut seen: BTreeSet<&str> = core.into_iter().chain(DETAIL_VIEWS).collect();
        for name in classes
            .iter()
            .map(|t| &t.name)
            .chain(links.iter().chain(&relationships).map(|t| &t.name))
        {
            assert!(seen.insert(name), "two tables named {name}");
            assert!(name.len() <= 45, "{name} leaves no room for index suffixes");
        }
        Self {
            classes,
            links,
            relationships,
        }
    }

    fn all_links(&self) -> impl Iterator<Item = &LinkTable> {
        self.links.iter().chain(&self.relationships)
    }
}

/// The table an end of a link refers to. Only top-level classes have tables, so
/// `shelfMark`, whose range is a kind of `Identifier`, refers to `identifier`.
fn end_table(ontology: &Ontology, class: &Option<String>) -> String {
    class
        .as_deref()
        .map_or("resource".to_owned(), |c| snake(ontology.root(c)))
}

fn link_table(ontology: &Ontology, property: &Property) -> String {
    format!(
        "{}_{}",
        end_table(ontology, &property.domain),
        snake(&property.name)
    )
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.char_indices() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn pascal(name: &str) -> String {
    name.split('_')
        .map(|word| word[..1].to_ascii_uppercase() + &word[1..])
        .collect()
}

fn sql(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn doc(text: &str) -> String {
    let text = text
        .replace('[', "\\[")
        .replace(']', "\\]")
        .replace('<', "\\<");
    format!(
        "/// {}\n",
        if text.is_empty() {
            "No definition given."
        } else {
            &text
        }
    )
}

fn literal_terms(ontology: &Ontology) -> Vec<(String, String, String)> {
    let borrowed = BORROWED_LITERALS
        .iter()
        .map(|(variant, name, text)| (variant.to_string(), name.to_string(), text.to_string()));
    let own = ontology
        .literals
        .iter()
        .map(|p| (pascal(&p.name), p.name.clone(), p.definition.clone()));
    borrowed.chain(own).collect()
}

fn property_terms(properties: &[Property]) -> Vec<(String, String, String)> {
    properties
        .iter()
        .map(|p| (pascal(&p.name), p.name.clone(), p.definition.clone()))
        .collect()
}

fn up_sql(ontology: &Ontology, tables: &Tables) -> String {
    let mut out = SQL_HEADER.to_owned();

    for (name, terms) in [
        ("literal_property", literal_terms(ontology)),
        ("resource_property", property_terms(&ontology.relationships)),
    ] {
        let values: Vec<_> = terms
            .iter()
            .map(|(_, name, _)| format!("    {}", sql(name)))
            .collect();
        writeln!(
            out,
            "CREATE TYPE {name} AS ENUM (\n{}\n);\n",
            values.join(",\n")
        )
        .unwrap();
    }

    out += "-- The property that reads the same statement backwards; NULL if there is none.\n\
            -- A symmetric property is its own inverse.\n\
            CREATE FUNCTION resource_property_inverse(property resource_property)\n\
            RETURNS resource_property LANGUAGE sql IMMUTABLE PARALLEL SAFE\n    RETURN CASE property\n";
    for p in &ontology.relationships {
        if let Some(inverse) = &p.inverse {
            writeln!(
                out,
                "        WHEN {} THEN {}::resource_property",
                sql(&p.name),
                sql(inverse)
            )
            .unwrap();
        }
    }
    out += "    END;\n\n";

    let typed: Vec<_> = (ontology.relationships.iter())
        .filter(|p| p.is_typed())
        .map(|p| format!("        {}", sql(&p.name)))
        .collect();
    writeln!(
        out,
        "-- Whether statements using the property belong in a link table of their own, not\n\
         -- in resource_relationship. A property shares its table with its inverse.\n\
         CREATE FUNCTION resource_property_has_link_table(property resource_property)\n\
         RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE\n    RETURN property IN (\n{}\n    );\n",
        typed.join(",\n")
    )
    .unwrap();

    out += "-- The class that a literal property's subjects must have; NULL if any will do.\n\
            CREATE FUNCTION literal_property_domain(property literal_property)\n\
            RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE\n    RETURN CASE property\n";
    for p in &ontology.literals {
        if let Some(class) = &p.domain {
            writeln!(out, "        WHEN {} THEN {}", sql(&p.name), sql(class)).unwrap();
        }
    }
    out += "    END;\n\n";

    let rows: Vec<_> = ontology
        .classes
        .iter()
        .map(|class| {
            format!(
                "    ({}, {}, {}, {}, {})",
                sql(&class.name),
                class.parent.as_deref().map_or("NULL".to_owned(), sql),
                sql(&snake(&class.root)),
                sql(&class.label),
                sql(&class.definition),
            )
        })
        .collect();
    writeln!(
        out,
        "INSERT INTO class (name, parent, class_table, label, definition) VALUES\n{};\n",
        rows.join(",\n")
    )
    .unwrap();

    out += "-- One table per top-level class.\n\n";
    for table in &tables.classes {
        writeln!(
            out,
            "CREATE TABLE \"{name}\" (\n    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE\n);\n\
             CREATE TRIGGER {name}_keep_while_class_is_stated\n    \
                 BEFORE DELETE OR UPDATE OF id ON \"{name}\"\n    \
                 FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();\n\
             CREATE TRIGGER {name}_keep_on_truncate\n    \
                 AFTER TRUNCATE ON \"{name}\"\n    \
                 FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();\n\
             COMMENT ON TABLE \"{name}\" IS {};\n",
            sql(&format!("bf:{}. {}", table.class, table.definition)),
            name = table.name,
        )
        .unwrap();
    }

    out += "-- One table per object property outside the relatedTo hierarchy, then one for each\n\
            -- property in it that has a domain or range, which also serves its inverse.\n\n";
    for table in tables.all_links() {
        writeln!(
            out,
            "CREATE TABLE \"{name}\" (\n    \
                 subject_id bigint NOT NULL REFERENCES \"{}\" (id) ON DELETE CASCADE,\n    \
                 object_id bigint NOT NULL REFERENCES \"{}\" (id) ON DELETE CASCADE,\n    \
                 PRIMARY KEY (subject_id, object_id)\n);\n\
             CREATE INDEX {name}_object_id_idx ON \"{name}\" (object_id);\n\
             COMMENT ON TABLE \"{name}\" IS {};\n",
            table.subject,
            table.object,
            sql(&format!("bf:{}. {}", table.property, table.definition)),
            name = table.name,
        )
        .unwrap();
    }

    for table in tables.all_links() {
        if let Some(class) = &table.object_subclass {
            writeln!(
                out,
                "-- The foreign key admits any \"{}\", which is wider than bf:{}.\n\
                 CREATE TRIGGER {name}_require_class\n    \
                     BEFORE INSERT OR UPDATE ON \"{name}\"\n    \
                     FOR EACH ROW EXECUTE FUNCTION require_object_class({});\n",
                table.object,
                class,
                sql(class),
                name = table.name,
            )
            .unwrap();
        }
        if table.symmetric {
            writeln!(
                out,
                "-- Saying bf:{} from either end is one statement.\n\
                 CREATE UNIQUE INDEX {name}_ends_key\n    \
                     ON \"{name}\" (LEAST(subject_id, object_id), GREATEST(subject_id, object_id));\n\
                 CREATE TRIGGER {name}_orient\n    \
                     BEFORE INSERT OR UPDATE ON \"{name}\"\n    \
                     FOR EACH ROW EXECUTE FUNCTION orient_symmetric_link({});\n",
                table.property,
                sql(&table.object),
                name = table.name,
            )
            .unwrap();
        }
    }

    let selects = |tables: &[LinkTable], property_type: &str| {
        let selects: Vec<_> = tables
            .iter()
            .map(|t| {
                format!(
                    "SELECT {}::{property_type} AS property, subject_id, object_id FROM \"{}\"",
                    sql(&t.property),
                    t.name
                )
            })
            .collect();
        selects.join("\nUNION ALL\n")
    };
    writeln!(
        out,
        "-- Every link table outside the relatedTo hierarchy, for reading a whole description.\n\
         CREATE VIEW resource_link AS\n{};\n\n\
         -- The link tables within it, each read in the direction it is saved.\n\
         CREATE VIEW typed_relationship AS\n{};",
        selects(&tables.links, "text"),
        selects(&tables.relationships, "resource_property"),
    )
    .unwrap();
    out
}

fn down_sql(tables: &Tables) -> String {
    let mut out = SQL_HEADER.to_owned();
    out += "DROP VIEW typed_relationship;\nDROP VIEW resource_link;\n";
    for table in tables.all_links() {
        writeln!(out, "DROP TABLE \"{}\";", table.name).unwrap();
    }
    for table in &tables.classes {
        writeln!(out, "DROP TABLE \"{}\";", table.name).unwrap();
    }
    out += "TRUNCATE class CASCADE;\n\
            DROP FUNCTION literal_property_domain(literal_property);\n\
            DROP FUNCTION resource_property_has_link_table(resource_property);\n\
            DROP FUNCTION resource_property_inverse(resource_property);\n\
            DROP TYPE resource_property;\n\
            DROP TYPE literal_property;\n";
    out
}

const CORE_SCHEMA: &str = r#"
pub mod sql_types {
    #[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
    #[diesel(postgres_type(name = "literal_property"))]
    pub struct LiteralProperty;

    #[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
    #[diesel(postgres_type(name = "resource_property"))]
    pub struct ResourceProperty;
}

diesel::table! {
    resource (id) {
        id -> Int8,
        iri -> Nullable<Text>,
    }
}

diesel::table! {
    class (name) {
        name -> Text,
        parent -> Nullable<Text>,
        class_table -> Text,
        label -> Text,
        definition -> Text,
    }
}

diesel::table! {
    resource_class (resource_id, class) {
        resource_id -> Int8,
        class -> Text,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::LiteralProperty;

    literal (id) {
        id -> Int8,
        resource_id -> Int8,
        property -> LiteralProperty,
        position -> Int4,
        value -> Text,
        language -> Nullable<Text>,
        datatype -> Nullable<Text>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::ResourceProperty;

    resource_relationship (subject_id, property, object_id) {
        subject_id -> Int8,
        property -> ResourceProperty,
        object_id -> Int8,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::ResourceProperty;

    /// View of `resource_relationship` and `typed_relationship` together, showing
    /// each statement from both ends.
    resource_relationship_both (subject_id, property, object_id) {
        subject_id -> Int8,
        property -> ResourceProperty,
        object_id -> Int8,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::ResourceProperty;

    /// View of the link tables for properties below `relatedTo`, as stored.
    typed_relationship (subject_id, property, object_id) {
        property -> ResourceProperty,
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// View of resources that `store::delete_orphans` would delete first.
    orphaned_resource (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// View of titles as columns.
    title_detail (resource_id, title_id) {
        resource_id -> Int8,
        title_id -> Int8,
        classes -> Array<Text>,
        main_title -> Nullable<Text>,
        subtitle -> Nullable<Text>,
        part_number -> Nullable<Text>,
        part_name -> Nullable<Text>,
        label -> Nullable<Text>,
    }
}

diesel::table! {
    /// View of identifiers as columns.
    identifier_detail (resource_id, identifier_id) {
        resource_id -> Int8,
        identifier_id -> Int8,
        classes -> Array<Text>,
        value -> Nullable<Text>,
        qualifier -> Nullable<Text>,
        sources -> Array<Text>,
        statuses -> Array<Text>,
    }
}

diesel::table! {
    /// View of contributions as columns, with a row for each agent.
    contribution_detail (resource_id, contribution_id) {
        resource_id -> Int8,
        contribution_id -> Int8,
        classes -> Array<Text>,
        agent_id -> Nullable<Int8>,
        agent_name -> Nullable<Text>,
        roles -> Array<Text>,
    }
}

diesel::table! {
    /// View of publication, printing, distribution and so on as columns.
    provision_activity_detail (resource_id, provision_activity_id) {
        resource_id -> Int8,
        provision_activity_id -> Int8,
        classes -> Array<Text>,
        date -> Nullable<Text>,
        places -> Array<Text>,
        agents -> Array<Text>,
    }
}

diesel::table! {
    /// View of every link table outside the `relatedTo` hierarchy together.
    resource_link (subject_id, property, object_id) {
        property -> Text,
        subject_id -> Int8,
        object_id -> Int8,
    }
}
"#;

fn schema_rs(tables: &Tables) -> String {
    let mut out = RUST_HEADER.to_owned() + CORE_SCHEMA.trim_start();
    for t in &tables.classes {
        writeln!(
            out,
            "\ndiesel::table! {{\n    /// `bf:{}`\n    {} (id) {{\n        id -> Int8,\n    }}\n}}",
            t.class, t.name
        )
        .unwrap();
    }
    for t in tables.all_links() {
        writeln!(
            out,
            "\ndiesel::table! {{\n    /// `bf:{}`\n    {} (subject_id, object_id) {{\n        \
             subject_id -> Int8,\n        object_id -> Int8,\n    }}\n}}",
            t.property, t.name
        )
        .unwrap();
    }

    out += "\ndiesel::joinable!(resource_class -> resource (resource_id));\n\
            diesel::joinable!(resource_class -> class (class));\n\
            diesel::joinable!(literal -> resource (resource_id));\n\
            diesel::joinable!(orphaned_resource -> resource (id));\n";
    for t in &tables.classes {
        writeln!(out, "diesel::joinable!({} -> resource (id));", t.name).unwrap();
    }
    for view in DETAIL_VIEWS {
        writeln!(out, "diesel::joinable!({view} -> resource (resource_id));").unwrap();
    }
    for t in tables.all_links() {
        writeln!(
            out,
            "diesel::joinable!({} -> {} (subject_id));",
            t.name, t.subject
        )
        .unwrap();
        if t.object != t.subject {
            writeln!(
                out,
                "diesel::joinable!({} -> {} (object_id));",
                t.name, t.object
            )
            .unwrap();
        }
    }

    out += "\n// Each pair is listed once: Diesel's all-tables form grows with the square of the\n\
            // table count.\n";
    for (a, b) in joined_pairs(tables) {
        writeln!(
            out,
            "diesel::allow_tables_to_appear_in_same_query!({a}, {b});"
        )
        .unwrap();
    }
    out
}

/// Pairs of tables that one query may combine: the joins the ontology declares,
/// plus common entry points for links whose ends it leaves open. Allowing every
/// pair makes every compile much slower.
fn joined_pairs(tables: &Tables) -> BTreeSet<(&str, &str)> {
    const WITH_EVERY_TABLE: [&str; 5] = [
        "resource",
        "resource_class",
        "literal",
        "resource_link",
        "resource_relationship_both",
    ];
    const OTHER_CORE: [&str; 4] = [
        "class",
        "resource_relationship",
        "typed_relationship",
        "orphaned_resource",
    ];
    const WITH_OPEN_LINKS: [&str; 4] = ["work", "instance", "item", "hub"];
    /// Open links commonly read from a contribution, provision activity and so on.
    const DETAIL_LINKS: [&str; 6] = [
        "resource_agent",
        "resource_assigner",
        "resource_note",
        "resource_place",
        "resource_source",
        "resource_status",
    ];

    let mut pairs = BTreeSet::new();
    fn add<'a>(pairs: &mut BTreeSet<(&'a str, &'a str)>, a: &'a str, b: &'a str) {
        if a != b {
            pairs.insert((a.min(b), a.max(b)));
        }
    }

    let classes = tables.classes.iter().map(|t| t.name.as_str());
    let links = tables.all_links().map(|t| t.name.as_str());
    let core = WITH_EVERY_TABLE
        .into_iter()
        .chain(OTHER_CORE)
        .chain(DETAIL_VIEWS);
    for table in core.chain(classes).chain(links) {
        for every in WITH_EVERY_TABLE {
            add(&mut pairs, table, every);
        }
    }
    for view in DETAIL_VIEWS {
        for other in WITH_OPEN_LINKS.into_iter().chain(DETAIL_VIEWS) {
            add(&mut pairs, view, other);
        }
        for link in &tables.relationships {
            add(&mut pairs, view, &link.name);
        }
    }
    // So that one query can go from a work to its items.
    for link in &tables.relationships {
        for next in &tables.relationships {
            add(&mut pairs, &link.name, &next.name);
        }
    }
    for link in tables.all_links() {
        add(&mut pairs, &link.name, &link.subject);
        add(&mut pairs, &link.name, &link.object);
        add(&mut pairs, &link.subject, &link.object);
        if link.subject == "resource" || link.object == "resource" {
            for class in WITH_OPEN_LINKS {
                add(&mut pairs, &link.name, class);
            }
        }
        for next in tables.all_links() {
            let declared = next.subject != "resource"
                && (link.object == next.subject || link.subject == next.subject);
            let detail = link.object != "resource" && DETAIL_LINKS.contains(&next.name.as_str());
            if declared || detail {
                add(&mut pairs, &link.name, &next.name);
            }
        }
    }
    pairs
}

fn models_rs(tables: &Tables) -> String {
    let mut out = RUST_HEADER.to_owned();
    out += "use crate::models::Resource;\nuse crate::schema::*;\nuse diesel::prelude::*;\n";
    for t in &tables.classes {
        write!(
            out,
            "\n{}#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations)]\n\
             #[diesel(table_name = {}, belongs_to(Resource, foreign_key = id))]\n\
             pub struct {} {{\n    pub id: i64,\n}}\n",
            doc(&t.definition),
            t.name,
            t.class
        )
        .unwrap();
    }
    for t in tables.all_links() {
        let mut owners = format!(
            "belongs_to({}, foreign_key = subject_id)",
            pascal(&t.subject)
        );
        if t.object != t.subject {
            write!(
                owners,
                ", belongs_to({}, foreign_key = object_id)",
                pascal(&t.object)
            )
            .unwrap();
        }
        write!(
            out,
            "\n{}#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Insertable, Associations)]\n\
             #[diesel(table_name = {}, primary_key(subject_id, object_id), {owners})]\n\
             pub struct {} {{\n    pub subject_id: i64,\n    pub object_id: i64,\n}}\n",
            doc(&t.definition),
            t.name,
            pascal(&t.name)
        )
        .unwrap();
    }
    out
}

fn terms_rs(ontology: &Ontology) -> String {
    let mut out = RUST_HEADER.to_owned();
    out += "use crate::schema::sql_types;\nuse diesel::sql_types::Text;\n";

    let classes: Vec<_> = ontology
        .classes
        .iter()
        .map(|c| (c.name.clone(), c.name.clone(), c.definition.clone()))
        .collect();
    let enums = [
        ("Class", "Text", "A BIBFRAME class.", classes),
        (
            "LinkProperty",
            "Text",
            "An object property with a link table of its own.",
            property_terms(&ontology.links),
        ),
        (
            "ResourceProperty",
            "sql_types::ResourceProperty",
            "`relatedTo` or one of the properties below it.",
            property_terms(&ontology.relationships),
        ),
        (
            "LiteralProperty",
            "sql_types::LiteralProperty",
            "A property with a literal value, stored in `literal`.",
            literal_terms(ontology),
        ),
    ];
    for (name, sql_type, about, terms) in enums {
        write!(
            out,
            "\nterm_enum! {{\n    /// {about}\n    pub enum {name}: {sql_type} {{\n"
        )
        .unwrap();
        for (variant, term, definition) in terms {
            writeln!(
                out,
                "        {}        {variant} = {term:?},",
                doc(&definition)
            )
            .unwrap();
        }
        out += "    }\n}\n";
    }

    let option = |class: &Option<String>| match class {
        Some(name) => format!("Some(Class::{name})"),
        None => "None".to_owned(),
    };
    let arms = |rows: Vec<(String, String)>, fallback: bool| {
        let mut body = String::from("match self {\n");
        for (variant, value) in rows {
            if !fallback || value != "None" {
                writeln!(body, "Self::{variant} => {value},").unwrap();
            }
        }
        if fallback {
            body += "_ => None,\n";
        }
        body + "}"
    };
    let property_option = |value: &Option<String>| match value {
        Some(name) => format!("Some(Self::{})", pascal(name)),
        None => "None".to_owned(),
    };

    let class_rows = |f: &dyn Fn(&ontology::Class) -> String| {
        ontology
            .classes
            .iter()
            .map(|c| (c.name.clone(), f(c)))
            .collect::<Vec<_>>()
    };
    write!(
        out,
        "\nimpl Class {{\n\
         /// The class directly above this one, if any.\n\
         pub const fn parent(self) -> Option<Self> {{\n{}\n}}\n\n\
         /// The table holding members of this class: that of its top-level ancestor.\n\
         pub const fn class_table(self) -> &'static str {{\n{}\n}}\n}}\n",
        arms(class_rows(&|c| property_option(&c.parent)), true),
        arms(class_rows(&|c| format!("{:?}", snake(&c.root))), false),
    )
    .unwrap();

    let rows = |properties: &[Property], f: &dyn Fn(&Property) -> String| {
        properties
            .iter()
            .map(|p| (pascal(&p.name), f(p)))
            .collect::<Vec<_>>()
    };
    let inverse_name = |p: &Property| {
        let found = PURE_INVERSES.iter().find(|(_, forward)| *forward == p.name);
        found.map_or("None".to_owned(), |(inverse, _)| {
            format!("Some({inverse:?})")
        })
    };
    write!(
        out,
        "\nimpl LinkProperty {{\n\
         /// The property's link table.\n\
         pub const fn table(self) -> &'static str {{\n{}\n}}\n\n\
         /// The class that subjects must belong to, if the ontology declares one.\n\
         pub const fn domain(self) -> Option<Class> {{\n{}\n}}\n\n\
         /// The class that objects must belong to, if the ontology declares one.\n\
         pub const fn range(self) -> Option<Class> {{\n{}\n}}\n\n\
         /// The property directly above this one, if any. Each has its own table.\n\
         pub const fn parent(self) -> Option<Self> {{\n{}\n}}\n\n\
         /// Name of the BIBFRAME property that reads this link backwards. It has no\n\
         /// table: query this property's table by `object_id` instead.\n\
         pub const fn inverse_name(self) -> Option<&'static str> {{\n{}\n}}\n}}\n",
        arms(
            rows(&ontology.links, &|p| format!(
                "{:?}",
                link_table(ontology, p)
            )),
            false
        ),
        arms(rows(&ontology.links, &|p| option(&p.domain)), true),
        arms(rows(&ontology.links, &|p| option(&p.range)), true),
        arms(rows(&ontology.links, &|p| property_option(&p.parent)), true),
        arms(rows(&ontology.links, &inverse_name), true),
    )
    .unwrap();

    write!(
        out,
        "\nimpl LiteralProperty {{\n\
         /// The property directly above this one, if any.\n\
         pub const fn parent(self) -> Option<Self> {{\n{}\n}}\n\n\
         /// The class that subjects must belong to, if the ontology declares one.\n\
         pub const fn domain(self) -> Option<Class> {{\n{}\n}}\n}}\n",
        arms(
            rows(&ontology.literals, &|p| property_option(&p.parent)),
            true
        ),
        arms(rows(&ontology.literals, &|p| option(&p.domain)), true),
    )
    .unwrap();

    write!(
        out,
        "\nimpl ResourceProperty {{\n\
         /// The property directly above this one. Only `relatedTo` has none.\n\
         pub const fn parent(self) -> Option<Self> {{\n{}\n}}\n\n\
         /// The property that reads the same statement backwards. A symmetric\n\
         /// property is its own inverse.\n\
         pub const fn inverse(self) -> Option<Self> {{\n{}\n}}\n\n\
         /// The link table, for a property with a domain or range. A property and its\n\
         /// inverse share one, whose rows read in the direction of whichever comes\n\
         /// first in this enum. The rest are stored in `resource_relationship`.\n\
         pub const fn link_table(self) -> Option<&'static str> {{\n{}\n}}\n\n\
         /// The class that subjects must belong to, if the ontology declares one.\n\
         pub const fn domain(self) -> Option<Class> {{\n{}\n}}\n\n\
         /// The class that objects must belong to, if the ontology declares one. For a\n\
         /// symmetric property, either end may be the one that does.\n\
         pub const fn range(self) -> Option<Class> {{\n{}\n}}\n}}\n",
        arms(
            rows(&ontology.relationships, &|p| property_option(&p.parent)),
            true
        ),
        arms(
            rows(&ontology.relationships, &|p| property_option(&p.inverse)),
            true
        ),
        arms(
            rows(&ontology.relationships, &|p| if p.is_typed() {
                format!("Some({:?})", link_table(ontology, ontology.stored(p)))
            } else {
                "None".to_owned()
            }),
            true
        ),
        arms(rows(&ontology.relationships, &|p| option(&p.domain)), true),
        arms(rows(&ontology.relationships, &|p| option(&p.range)), true),
    )
    .unwrap();
    out
}

fn rustfmt(source: &str) -> String {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("rustfmt is installed");
    let mut stdin = child.stdin.take().unwrap();
    let input = source.to_owned();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().expect("rustfmt runs");
    writer.join().unwrap().expect("rustfmt reads its input");
    assert!(
        output.status.success(),
        "rustfmt rejected the generated code"
    );
    String::from_utf8(output.stdout).expect("rustfmt writes UTF-8")
}

#[cfg(test)]
mod tests {
    #[test]
    fn committed_output_is_current() {
        for (path, expected) in super::render() {
            let actual = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                actual == expected,
                "{} is stale; run `cargo run -p bibframe_diesel_codegen`",
                path.display()
            );
        }
    }
}
