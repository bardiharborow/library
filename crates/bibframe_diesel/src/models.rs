//! Row types for every table. Those for class and link tables are generated.

use crate::schema::{
    contribution_detail, identifier_detail, literal, provision_activity_detail, resource,
    resource_class, resource_relationship, resource_relationship_both, title_detail,
};
use crate::terms::{Class, LiteralProperty, ResourceProperty};
use diesel::prelude::*;

#[path = "generated/models.rs"]
mod generated;
pub use generated::*;

/// Anything described. Without an IRI it is an RDF blank node.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable)]
#[diesel(table_name = resource)]
pub struct Resource {
    pub id: i64,
    pub iri: Option<String>,
}

/// A class stated for a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_class, primary_key(resource_id, class), belongs_to(Resource))]
pub struct ResourceClass {
    pub resource_id: i64,
    pub class: Class,
}

/// A literal value stated for a resource.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations)]
#[diesel(table_name = literal, belongs_to(Resource))]
pub struct Literal {
    pub id: i64,
    pub resource_id: i64,
    pub property: LiteralProperty,
    pub position: i32,
    pub value: String,
    pub language: Option<String>,
    pub datatype: Option<String>,
}

/// A literal to save. Build one with [`NewLiteral::new`] and set what else applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Insertable)]
#[diesel(table_name = literal)]
pub struct NewLiteral<'a> {
    pub resource_id: i64,
    pub property: LiteralProperty,
    /// Order among values of the same property.
    pub position: i32,
    pub value: &'a str,
    /// BCP 47 tag. Cannot be combined with `datatype`.
    pub language: Option<&'a str>,
    /// Datatype IRI.
    pub datatype: Option<&'a str>,
}

impl<'a> NewLiteral<'a> {
    pub fn new(resource_id: i64, property: LiteralProperty, value: &'a str) -> Self {
        Self {
            resource_id,
            property,
            position: 0,
            value,
            language: None,
            datatype: None,
        }
    }
}

/// A `relatedTo` statement, or one using a property below it, as stored. Properties
/// with a [`link_table`](ResourceProperty::link_table) are refused here.
///
/// The database may swap the ends and use the inverse property when saving. To read
/// a resource's relationships, use [`ResourceRelationshipBoth`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Insertable,
)]
#[diesel(table_name = resource_relationship, primary_key(subject_id, property, object_id))]
pub struct ResourceRelationship {
    pub subject_id: i64,
    pub property: ResourceProperty,
    pub object_id: i64,
}

/// A relationship as read from either end, whichever way it was stated.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = resource_relationship_both, primary_key(subject_id, property, object_id))]
#[diesel(belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceRelationshipBoth {
    pub subject_id: i64,
    pub property: ResourceProperty,
    pub object_id: i64,
}

/// A title, as columns. Where a property has several values, this has the first;
/// [`Literal`] has them all.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Queryable, Selectable)]
#[diesel(table_name = title_detail)]
pub struct TitleDetail {
    /// The resource with this title.
    pub resource_id: i64,
    pub title_id: i64,
    pub classes: Vec<Class>,
    pub main_title: Option<String>,
    pub subtitle: Option<String>,
    pub part_number: Option<String>,
    pub part_name: Option<String>,
    pub label: Option<String>,
}

/// An identifier, as columns. Check `statuses`: cancelled ones are listed too.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Queryable, Selectable)]
#[diesel(table_name = identifier_detail)]
pub struct IdentifierDetail {
    /// The resource with this identifier.
    pub resource_id: i64,
    pub identifier_id: i64,
    pub classes: Vec<Class>,
    pub value: Option<String>,
    pub qualifier: Option<String>,
    pub sources: Vec<String>,
    pub statuses: Vec<String>,
}

/// An agent's contribution, as columns. One with several agents has several rows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Queryable, Selectable)]
#[diesel(table_name = contribution_detail)]
pub struct ContributionDetail {
    /// The resource contributed to.
    pub resource_id: i64,
    pub contribution_id: i64,
    pub classes: Vec<Class>,
    pub agent_id: Option<i64>,
    pub agent_name: Option<String>,
    pub roles: Vec<String>,
}

/// A publication, printing, distribution or similar, as columns.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Queryable, Selectable)]
#[diesel(table_name = provision_activity_detail)]
pub struct ProvisionActivityDetail {
    /// The instance that was published, printed and so on.
    pub resource_id: i64,
    pub provision_activity_id: i64,
    pub classes: Vec<Class>,
    pub date: Option<String>,
    pub places: Vec<String>,
    pub agents: Vec<String>,
}
