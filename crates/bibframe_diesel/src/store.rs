//! Saving and loading descriptions.

use crate::models::{
    Hub, Instance, Item, Literal, NewLiteral, Resource, ResourceClass, ResourceRelationship, Work,
};
use crate::schema::{
    literal, resource, resource_class, resource_link, resource_relationship,
    resource_relationship_both,
};
use crate::terms::{Class, LinkProperty, LiteralProperty, ResourceProperty};
use diesel::connection::{AnsiTransactionManager, TransactionManager};
use diesel::prelude::*;
use diesel::result::{DatabaseErrorKind, Error};
use diesel::sql_types::{BigInt, Text};
use std::collections::BTreeSet;

/// Everything stated about one resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub resource: Resource,
    pub classes: Vec<Class>,
    /// Ordered by property, then position.
    pub literals: Vec<Literal>,
    /// Linked resources, by property.
    pub links: Vec<(LinkProperty, i64)>,
    /// Related resources, by property as read from this resource.
    pub relationships: Vec<(ResourceProperty, i64)>,
}

/// Saves a new resource. Fails with a `UniqueViolation` if the IRI is already in use.
pub fn create(
    conn: &mut PgConnection,
    iri: Option<&str>,
    classes: &[Class],
) -> QueryResult<Resource> {
    conn.transaction(|conn| {
        // A plain insert could deadlock with another session saving the same IRI.
        let created: Option<Resource> = diesel::insert_into(resource::table)
            .values(resource::iri.eq(iri))
            .on_conflict_do_nothing()
            .returning(Resource::as_returning())
            .get_result(conn)
            .optional()?;
        let created = created.ok_or_else(|| {
            let message = format!("a resource with IRI {:?} already exists", iri.unwrap_or(""));
            Error::DatabaseError(DatabaseErrorKind::UniqueViolation, Box::new(message))
        })?;
        add_classes(conn, created.id, classes)?;
        Ok(created)
    })
}

/// Finds the resource with this IRI or creates it, and states the classes either way.
pub fn find_or_create(
    conn: &mut PgConnection,
    iri: &str,
    classes: &[Class],
) -> QueryResult<Resource> {
    conn.transaction(|conn| {
        let found = loop {
            diesel::insert_into(resource::table)
                .values(resource::iri.eq(iri))
                .on_conflict_do_nothing()
                .execute(conn)?;
            // The lock stops other sessions deleting the resource before we finish.
            let found: Option<Resource> = resource::table
                .filter(resource::iri.eq(iri))
                .select(Resource::as_select())
                .for_key_share()
                .first(conn)
                .optional()?;
            // None means it was deleted between the two statements, so try again.
            if let Some(found) = found {
                break found;
            }
        };
        add_classes(conn, found.id, classes)?;
        Ok(found)
    })
}

pub fn find_by_iri(conn: &mut PgConnection, iri: &str) -> QueryResult<Option<Resource>> {
    resource::table
        .filter(resource::iri.eq(iri))
        .select(Resource::as_select())
        .first(conn)
        .optional()
}

/// States classes for a resource. The database adds it to their class tables.
pub fn add_classes(
    conn: &mut PgConnection,
    resource_id: i64,
    classes: &[Class],
) -> QueryResult<usize> {
    // One order for every session, so that two of them cannot deadlock. The trigger
    // also adds rows to the class tables, so those must come in one order too.
    let classes: BTreeSet<_> = classes
        .iter()
        .map(|&class| (class.class_table(), class))
        .collect();
    let rows: Vec<_> = classes
        .into_iter()
        .map(|(_, class)| ResourceClass { resource_id, class })
        .collect();
    diesel::insert_into(resource_class::table)
        .values(rows)
        .on_conflict_do_nothing()
        .execute(conn)
}

/// Saves a literal. Returns `false` if the same statement was already saved.
///
/// Fails with a foreign key error if the resource lacks the class that the property
/// calls for, so state classes first; see [`LiteralProperty::domain`]. That includes
/// a statement already saved, if the class has since been removed.
pub fn add_literal(conn: &mut PgConnection, new: NewLiteral<'_>) -> QueryResult<bool> {
    diesel::insert_into(literal::table)
        .values(new)
        .on_conflict_do_nothing()
        .execute(conn)
        .map(|rows| rows == 1)
}

/// Resources with exactly this literal value, in any language.
pub fn find_by_literal(
    conn: &mut PgConnection,
    property: LiteralProperty,
    value: &str,
) -> QueryResult<Vec<Resource>> {
    diesel::define_sql_function! {
        fn left(value: Text, length: diesel::sql_types::Integer) -> Text;
    }
    let matching = literal::table
        .filter(literal::property.eq(property))
        // The index covers only the start of each value.
        .filter(left(literal::value, 255).eq(left(value, 255)))
        .filter(literal::value.eq(value))
        .select(literal::resource_id);
    resource::table
        .filter(resource::id.eq_any(matching))
        .order(resource::id)
        .select(Resource::as_select())
        .load(conn)
}

/// Links two resources. Returns `false` if the link was already saved.
///
/// Fails with a foreign key error if either resource lacks the class that the
/// property calls for; see [`LinkProperty::domain`] and [`LinkProperty::range`].
/// A class that was stated and later removed still counts, except for the object of
/// `shelfMark`, because removing a class leaves its class table row in place.
pub fn link(
    conn: &mut PgConnection,
    subject_id: i64,
    property: LinkProperty,
    object_id: i64,
) -> QueryResult<bool> {
    insert_link(conn, property.table(), subject_id, object_id)
}

fn insert_link(
    conn: &mut PgConnection,
    table: &'static str,
    subject_id: i64,
    object_id: i64,
) -> QueryResult<bool> {
    // The table name comes from a fixed list, never from input.
    diesel::sql_query(format!(
        "INSERT INTO \"{table}\" (subject_id, object_id) VALUES ($1, $2) ON CONFLICT DO NOTHING"
    ))
    .bind::<BigInt, _>(subject_id)
    .bind::<BigInt, _>(object_id)
    .execute(conn)
    .map(|rows| rows == 1)
}

/// Relates two resources. Returns `false` if this was already saved, including
/// when it was stated from the other end with the inverse property.
///
/// Fails with a foreign key error if either resource lacks the class that the
/// property calls for; see [`ResourceProperty::domain`] and
/// [`ResourceProperty::range`]. Most properties accept any resource.
pub fn relate(
    conn: &mut PgConnection,
    subject_id: i64,
    property: ResourceProperty,
    object_id: i64,
) -> QueryResult<bool> {
    if let Some(table) = property.link_table() {
        // The table's rows read in the direction of the property that comes first.
        return match property.inverse() {
            Some(inverse) if inverse < property => insert_link(conn, table, object_id, subject_id),
            _ => insert_link(conn, table, subject_id, object_id),
        };
    }
    diesel::insert_into(resource_relationship::table)
        .values(ResourceRelationship {
            subject_id,
            property,
            object_id,
        })
        .on_conflict_do_nothing()
        .execute(conn)
        .map(|rows| rows == 1)
}

/// Resources related by exactly this property, whichever end it was stated from.
pub fn related(
    conn: &mut PgConnection,
    subject_id: i64,
    property: ResourceProperty,
) -> QueryResult<Vec<Resource>> {
    let objects = resource_relationship_both::table
        .filter(resource_relationship_both::subject_id.eq(subject_id))
        .filter(resource_relationship_both::property.eq(property))
        .select(resource_relationship_both::object_id);
    resource::table
        .filter(resource::id.eq_any(objects))
        .order(resource::id)
        .select(Resource::as_select())
        .load(conn)
}

/// Deletes resources that nothing links to, and returns how many there were.
///
/// Deleting a resource leaves behind the titles, contributions and so on that it
/// linked to. This removes those with no IRI that nothing else links to, then any
/// that were only reachable through them. Works, instances, items and hubs always
/// stay, and so does anything in a relationship. Resources that link to themselves or
/// to each other in a circle stay too, even if nothing else links to them. To see what
/// would go first, read the `orphaned_resource` view.
///
/// This covers the whole database, including a resource that another session has
/// committed but not linked yet. Save such a resource and its link in one transaction.
/// A transaction that links to an existing orphan and then changes it may deadlock with
/// this. PostgreSQL then cancels one of the two, which can be run again.
///
/// Fails if the transaction's isolation level is above read committed.
pub fn delete_orphans(conn: &mut PgConnection) -> QueryResult<i64> {
    diesel::define_sql_function! {
        fn delete_orphaned_resources() -> BigInt;
    }
    diesel::select(delete_orphaned_resources()).get_result(conn)
}

/// Loads everything stated about a resource, or `None` if it does not exist.
///
/// The result is a consistent snapshot. Inside a transaction of your own, that
/// holds only if its isolation level is repeatable read or serializable.
pub fn describe(conn: &mut PgConnection, id: i64) -> QueryResult<Option<Description>> {
    let status = AnsiTransactionManager::transaction_manager_status_mut(conn);
    if status.transaction_depth()?.is_some() {
        return read_description(conn, id);
    }
    conn.build_transaction()
        .read_only()
        .repeatable_read()
        .run(|conn| read_description(conn, id))
}

fn read_description(conn: &mut PgConnection, id: i64) -> QueryResult<Option<Description>> {
    let Some(found) = resource::table
        .find(id)
        .select(Resource::as_select())
        .first(conn)
        .optional()?
    else {
        return Ok(None);
    };
    Ok(Some(Description {
        resource: found,
        classes: resource_class::table
            .filter(resource_class::resource_id.eq(id))
            .order(resource_class::class)
            .select(resource_class::class)
            .load(conn)?,
        literals: literal::table
            .filter(literal::resource_id.eq(id))
            .order((literal::property, literal::position, literal::id))
            .select(Literal::as_select())
            .load(conn)?,
        links: resource_link::table
            .filter(resource_link::subject_id.eq(id))
            .order((resource_link::property, resource_link::object_id))
            .select((resource_link::property, resource_link::object_id))
            .load(conn)?,
        relationships: resource_relationship_both::table
            .filter(resource_relationship_both::subject_id.eq(id))
            .order((
                resource_relationship_both::property,
                resource_relationship_both::object_id,
            ))
            .select((
                resource_relationship_both::property,
                resource_relationship_both::object_id,
            ))
            .load(conn)?,
    }))
}

macro_rules! core_class {
    ($name:ident, $table:ident) => {
        impl $name {
            /// Saves a new one. `more` lists any further classes, such as subclasses.
            pub fn create(
                conn: &mut PgConnection,
                iri: Option<&str>,
                more: &[Class],
            ) -> QueryResult<Self> {
                let classes = [&[Class::$name], more].concat();
                create(conn, iri, &classes).map(|created| Self { id: created.id })
            }

            /// Finds the resource with this IRI, if this or a subclass is stated for it.
            pub fn find_by_iri(conn: &mut PgConnection, iri: &str) -> QueryResult<Option<Self>> {
                use crate::schema::$table;
                // The class table alone may still list it after its class is removed.
                let stated = resource_class::table
                    .filter(resource_class::class.eq_any(Class::$name.with_descendants()))
                    .select(resource_class::resource_id);
                $table::table
                    .inner_join(resource::table)
                    .filter(resource::iri.eq(iri))
                    .filter(resource::id.eq_any(stated))
                    .select(Self::as_select())
                    .first(conn)
                    .optional()
            }

            /// Loads everything stated about it, or `None` if it no longer exists.
            pub fn describe(self, conn: &mut PgConnection) -> QueryResult<Option<Description>> {
                describe(conn, self.id)
            }
        }
    };
}
core_class!(Work, work);
core_class!(Instance, instance);
core_class!(Item, item);
core_class!(Hub, hub);

impl Work {
    pub fn instances(self, conn: &mut PgConnection) -> QueryResult<Vec<Resource>> {
        related(conn, self.id, ResourceProperty::HasInstance)
    }
}

impl Instance {
    pub fn works(self, conn: &mut PgConnection) -> QueryResult<Vec<Resource>> {
        related(conn, self.id, ResourceProperty::InstanceOf)
    }

    pub fn items(self, conn: &mut PgConnection) -> QueryResult<Vec<Resource>> {
        related(conn, self.id, ResourceProperty::HasItem)
    }
}

impl Item {
    pub fn instances(self, conn: &mut PgConnection) -> QueryResult<Vec<Resource>> {
        related(conn, self.id, ResourceProperty::ItemOf)
    }
}

impl Hub {
    pub fn expressions(self, conn: &mut PgConnection) -> QueryResult<Vec<Resource>> {
        related(conn, self.id, ResourceProperty::HasExpression)
    }
}
