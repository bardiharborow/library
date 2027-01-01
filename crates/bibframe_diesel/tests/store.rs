//! Saving and loading real-looking descriptions.

mod common;

use bibframe_diesel::MIGRATIONS;
use bibframe_diesel::models::*;
use bibframe_diesel::schema::*;
use bibframe_diesel::store;
use bibframe_diesel::terms::{Class, LinkProperty, LiteralProperty, ResourceProperty};
use common::Database;
use diesel::prelude::*;
use diesel::result::{DatabaseErrorKind, Error};
use diesel_migrations::MigrationHarness;
use std::collections::BTreeSet;
use std::process::Command;
use std::sync::Barrier;
use std::time::{Duration, Instant};

fn add(conn: &mut PgConnection, id: i64, property: LiteralProperty, value: &str) {
    assert!(store::add_literal(conn, NewLiteral::new(id, property, value)).unwrap());
}

/// A linked blank node with one literal.
fn part(
    conn: &mut PgConnection,
    owner: i64,
    link: LinkProperty,
    classes: &[Class],
    literal: (LiteralProperty, &str),
) -> i64 {
    let id = store::create(conn, None, classes).unwrap().id;
    add(conn, id, literal.0, literal.1);
    assert!(store::link(conn, owner, link, id).unwrap());
    id
}

#[test]
fn work_instance_and_item_round_trip() {
    let database = Database::create();
    let conn = &mut database.connect();
    let iri = "http://example.org/works/1";

    let work = Work::create(conn, Some(iri), &[Class::Text, Class::Monograph]).unwrap();
    let title = part(
        conn,
        work.id,
        LinkProperty::Title,
        &[Class::Title],
        (LiteralProperty::MainTitle, "Война и мир"),
    );
    let romanized = NewLiteral {
        position: 1,
        language: Some("ru-Latn"),
        ..NewLiteral::new(title, LiteralProperty::MainTitle, "Voĭna i mir")
    };
    assert!(store::add_literal(conn, romanized).unwrap());
    assert!(!store::add_literal(conn, romanized).unwrap(), "duplicate");

    let contribution = store::create(conn, None, &[Class::PrimaryContribution])
        .unwrap()
        .id;
    store::link(conn, work.id, LinkProperty::Contribution, contribution).unwrap();
    let agent = part(
        conn,
        contribution,
        LinkProperty::Agent,
        &[Class::Person],
        (LiteralProperty::Label, "Tolstoy, Leo"),
    );
    part(
        conn,
        contribution,
        LinkProperty::Role,
        &[Class::Role],
        (LiteralProperty::Code, "aut"),
    );

    let instance = Instance::create(conn, None, &[Class::Print]).unwrap();
    store::relate(conn, instance.id, ResourceProperty::InstanceOf, work.id).unwrap();
    let isbn = part(
        conn,
        instance.id,
        LinkProperty::IdentifiedBy,
        &[Class::Isbn],
        (LiteralProperty::Value, "9780140447934"),
    );
    let item = Item::create(conn, None, &[]).unwrap();
    store::relate(conn, instance.id, ResourceProperty::HasItem, item.id).unwrap();
    let shelf_mark = part(
        conn,
        item.id,
        LinkProperty::ShelfMark,
        &[Class::ShelfMarkLcc],
        (LiteralProperty::Label, "PG3366 .V6"),
    );

    assert_eq!(Work::find_by_iri(conn, iri).unwrap(), Some(work));
    assert_eq!(Item::find_by_iri(conn, iri).unwrap(), None);

    let loaded = work.describe(conn).unwrap().unwrap();
    assert_eq!(loaded.resource.iri.as_deref(), Some(iri));
    assert_eq!(loaded.classes, [Class::Monograph, Class::Text, Class::Work]);
    assert_eq!(
        loaded.links,
        [
            (LinkProperty::Contribution, contribution),
            (LinkProperty::Title, title)
        ]
    );
    assert_eq!(
        loaded.relationships,
        [(ResourceProperty::HasInstance, instance.id)]
    );

    let titles = store::describe(conn, title).unwrap().unwrap().literals;
    let titles: Vec<_> = titles
        .iter()
        .map(|t| (t.position, t.value.as_str(), t.language.as_deref()))
        .collect();
    assert_eq!(
        titles,
        [
            (0, "Война и мир", None),
            (1, "Voĭna i mir", Some("ru-Latn"))
        ]
    );

    let loaded = instance.describe(conn).unwrap().unwrap();
    assert_eq!(loaded.links, [(LinkProperty::IdentifiedBy, isbn)]);
    assert_eq!(
        loaded.relationships,
        [
            (ResourceProperty::InstanceOf, work.id),
            (ResourceProperty::HasItem, item.id)
        ]
    );
    let loaded = item.describe(conn).unwrap().unwrap();
    assert_eq!(loaded.links, [(LinkProperty::ShelfMark, shelf_mark)]);
    assert_eq!(work.instances(conn).unwrap()[0].id, instance.id);
    assert_eq!(instance.works(conn).unwrap()[0].id, work.id);
    assert_eq!(instance.items(conn).unwrap()[0].id, item.id);
    assert_eq!(item.instances(conn).unwrap()[0].id, instance.id);

    let found = store::find_by_literal(conn, LiteralProperty::Value, "9780140447934").unwrap();
    assert_eq!(found[0].id, isbn);

    // Typed joins work too: the names of everyone who contributed to the work.
    let names: Vec<String> = resource_contribution::table
        .inner_join(
            resource_agent::table
                .on(resource_agent::subject_id.eq(resource_contribution::object_id)),
        )
        .inner_join(literal::table.on(literal::resource_id.eq(resource_agent::object_id)))
        .filter(resource_contribution::subject_id.eq(work.id))
        .filter(literal::property.eq(LiteralProperty::Label))
        .select(literal::value)
        .load(conn)
        .unwrap();
    assert_eq!(names, ["Tolstoy, Leo"]);
    let people = Agent::belonging_to(&Resource {
        id: agent,
        iri: None,
    })
    .select(Agent::as_select())
    .load(conn)
    .unwrap();
    assert_eq!(people, [Agent { id: agent }]);

    // Deleting a resource takes its own statements with it and nothing else.
    diesel::delete(resource::table.find(work.id))
        .execute(conn)
        .unwrap();
    assert_eq!(work.describe(conn).unwrap(), None);
    assert_eq!(instance.works(conn).unwrap(), []);
    assert!(store::describe(conn, title).unwrap().is_some());
}

#[test]
fn a_relationship_and_its_inverse_are_one_row() {
    let database = Database::create();
    let conn = &mut database.connect();
    // Between them, these allow every property in both directions.
    let classes = [Class::Work, Class::Instance, Class::Item, Class::Event];
    let mut next = || store::create(conn, None, &classes).unwrap().id;
    let (a, b) = (next(), next());

    for &property in ResourceProperty::ALL {
        assert!(store::relate(conn, b, property, a).unwrap());
        let untyped: i64 = resource_relationship::table
            .count()
            .get_result(conn)
            .unwrap();
        let typed: i64 = typed_relationship::table.count().get_result(conn).unwrap();
        let has_table = i64::from(property.link_table().is_some());
        assert_eq!((untyped, typed), (1 - has_table, has_table), "{property}");
        assert_eq!(store::related(conn, b, property).unwrap()[0].id, a);
        assert!(!store::relate(conn, b, property, a).unwrap());
        if let Some(inverse) = property.inverse() {
            assert!(!store::relate(conn, a, inverse, b).unwrap(), "{property}");
            assert_eq!(store::related(conn, a, inverse).unwrap()[0].id, b);
        }
        let table = property.link_table().unwrap_or("resource_relationship");
        diesel::sql_query(format!("DELETE FROM {table}"))
            .execute(conn)
            .unwrap();
    }

    // A resource equivalent to itself is listed once.
    store::relate(conn, a, ResourceProperty::HasEquivalent, a).unwrap();
    let same = resource_relationship_both::table.count().get_result(conn);
    assert_eq!(same, Ok(1_i64));
    store::relate(conn, a, ResourceProperty::OtherPhysicalFormat, a).unwrap();
    let same = resource_relationship_both::table.count().get_result(conn);
    assert_eq!(same, Ok(2_i64));
}

#[test]
fn relationships_check_domain_and_range() {
    let database = Database::create();
    let conn = &mut database.connect();
    for &property in ResourceProperty::ALL {
        let class = |end: Option<Class>| end.unwrap_or(Class::Topic);
        let right = [class(property.domain()), class(property.range())]
            .map(|class| store::create(conn, None, &[class]).unwrap().id);
        // Nothing requires a Topic, so it is wrong wherever a class is required.
        let other = store::create(conn, None, &[Class::Topic]).unwrap().id;
        if property.domain().is_some() {
            let result = store::relate(conn, other, property, right[1]);
            assert!(is_foreign_key_error(result), "{property} domain");
        }
        if property.range().is_some() {
            let subject = if property.inverse() == Some(property) {
                store::create(conn, None, &[Class::Topic]).unwrap().id
            } else {
                right[0]
            };
            let result = store::relate(conn, subject, property, other);
            assert!(is_foreign_key_error(result), "{property} range");
        }
        assert!(store::relate(conn, right[0], property, right[1]).unwrap());
        assert_eq!(
            store::related(conn, right[0], property).unwrap()[0].id,
            right[1]
        );
    }

    // A property with a link table must not also end up in the untyped one.
    let [work, instance] =
        [Class::Work, Class::Instance].map(|class| store::create(conn, None, &[class]).unwrap().id);
    for property in [ResourceProperty::HasInstance, ResourceProperty::InstanceOf] {
        let row = ResourceRelationship {
            subject_id: work,
            property,
            object_id: instance,
        };
        let result = diesel::insert_into(resource_relationship::table)
            .values(row)
            .execute(conn);
        let Err(Error::DatabaseError(DatabaseErrorKind::CheckViolation, _)) = result else {
            panic!("{property}: {result:?}");
        };
    }
}

#[test]
fn a_symmetric_link_needs_its_class_at_one_end() {
    let database = Database::create();
    let conn = &mut database.connect();
    let property = ResourceProperty::OtherPhysicalFormat;
    for work_first in [true, false] {
        let work = Work::create(conn, None, &[]).unwrap().id;
        let instance = Instance::create(conn, None, &[]).unwrap().id;
        let (a, b) = if work_first {
            (work, instance)
        } else {
            (instance, work)
        };
        assert!(store::relate(conn, a, property, b).unwrap());
        assert!(!store::relate(conn, b, property, a).unwrap());
        // Still one statement once either end could be the object.
        store::add_classes(conn, work, &[Class::Instance]).unwrap();
        assert!(!store::relate(conn, a, property, b).unwrap());
        assert!(!store::relate(conn, b, property, a).unwrap());
        for (from, to) in [(a, b), (b, a)] {
            let related = store::related(conn, from, property).unwrap();
            assert_eq!(related.iter().map(|r| r.id).collect::<Vec<_>>(), [to]);
        }
    }
}

#[test]
fn literals_check_their_domain() {
    let database = Database::create();
    let conn = &mut database.connect();
    for &property in LiteralProperty::ALL {
        let Some(class) = property.domain() else {
            continue;
        };
        let wrong = store::create(conn, None, &[Class::Topic]).unwrap().id;
        let result = store::add_literal(conn, NewLiteral::new(wrong, property, "x"));
        assert!(is_foreign_key_error(result), "{property}");
        for class in class.with_descendants() {
            let right = store::create(conn, None, &[class]).unwrap().id;
            add(conn, right, property, "x");
        }
    }
    // variantType is for VariantTitle, so a plain Title is not enough.
    let title = store::create(conn, None, &[Class::Title]).unwrap().id;
    let variant = NewLiteral::new(title, LiteralProperty::VariantType, "spine");
    assert!(is_foreign_key_error(store::add_literal(conn, variant)));

    // Correcting a value works even after the class is removed; moving it does not.
    add(conn, title, LiteralProperty::MainTitle, "Ema");
    diesel::delete(resource_class::table.find((title, Class::Title)))
        .execute(conn)
        .unwrap();
    let saved = literal::table.filter(literal::resource_id.eq(title));
    diesel::update(saved)
        .set(literal::value.eq("Emma"))
        .execute(conn)
        .unwrap();
    let other = store::create(conn, None, &[]).unwrap().id;
    let moved = diesel::update(saved)
        .set(literal::resource_id.eq(other))
        .execute(conn);
    assert!(is_foreign_key_error(moved));
}

#[test]
fn detail_views_show_columns() {
    use LiteralProperty as L;
    let database = Database::create();
    let conn = &mut database.connect();
    let work = Work::create(conn, None, &[]).unwrap().id;
    let instance = Instance::create(conn, None, &[]).unwrap().id;
    store::relate(conn, instance, ResourceProperty::InstanceOf, work).unwrap();

    let main = (L::MainTitle, "second");
    let title = part(conn, work, LinkProperty::Title, &[Class::Title], main);
    let first = NewLiteral {
        position: -1,
        ..NewLiteral::new(title, L::MainTitle, "first")
    };
    store::add_literal(conn, first).unwrap();
    add(conn, title, L::PartNumber, "2");
    // Starting from the instance shows that the views join like any other table.
    let titles: Vec<TitleDetail> = work_has_instance::table
        .inner_join(
            title_detail::table.on(title_detail::resource_id.eq(work_has_instance::subject_id)),
        )
        .filter(work_has_instance::object_id.eq(instance))
        .select(TitleDetail::as_select())
        .load(conn)
        .unwrap();
    assert_eq!(
        titles,
        [TitleDetail {
            resource_id: work,
            title_id: title,
            classes: vec![Class::Title],
            main_title: Some("first".into()),
            subtitle: None,
            part_number: Some("2".into()),
            part_name: None,
            label: None,
        }]
    );

    let value = (L::Value, "123");
    let isbn = part(
        conn,
        instance,
        LinkProperty::IdentifiedBy,
        &[Class::Isbn],
        value,
    );
    let cancelled = (L::Label, "cancelled");
    part(
        conn,
        isbn,
        LinkProperty::Status,
        &[Class::Status],
        cancelled,
    );
    // A blank node with no name must not put a NULL in the array.
    let nameless = store::create(conn, None, &[Class::Status]).unwrap().id;
    store::link(conn, isbn, LinkProperty::Status, nameless).unwrap();
    let identifiers: Vec<IdentifierDetail> = identifier_detail::table
        .select(IdentifierDetail::as_select())
        .load(conn)
        .unwrap();
    assert_eq!(
        identifiers,
        [IdentifierDetail {
            resource_id: instance,
            identifier_id: isbn,
            classes: vec![Class::Isbn],
            value: Some("123".into()),
            qualifier: None,
            sources: vec![],
            statuses: vec!["cancelled".into()],
        }]
    );

    let contribution = store::create(conn, None, &[Class::Contribution])
        .unwrap()
        .id;
    store::link(conn, work, LinkProperty::Contribution, contribution).unwrap();
    let load = |conn: &mut PgConnection| -> Vec<(Option<String>, Vec<String>)> {
        contribution_detail::table
            .order(contribution_detail::agent_id)
            .select(ContributionDetail::as_select())
            .load(conn)
            .unwrap()
            .into_iter()
            .map(|c| (c.agent_name, c.roles))
            .collect()
    };
    assert_eq!(load(conn), [(None, vec![])], "listed without an agent");
    for name in ["Austen, Jane", "Anonymous"] {
        let label = (L::Label, name);
        part(
            conn,
            contribution,
            LinkProperty::Agent,
            &[Class::Person],
            label,
        );
    }
    let relator = "http://id.loc.gov/vocabulary/relators/edt";
    let editor = store::find_or_create(conn, relator, &[Class::Role]).unwrap();
    store::link(conn, contribution, LinkProperty::Role, editor.id).unwrap();
    let author = (L::Code, "aut");
    part(
        conn,
        contribution,
        LinkProperty::Role,
        &[Class::Role],
        author,
    );
    let roles = vec!["aut".to_owned(), relator.to_owned()];
    assert_eq!(
        load(conn),
        [
            (Some("Austen, Jane".into()), roles.clone()),
            (Some("Anonymous".into()), roles)
        ]
    );

    let date = (L::Date, "1815");
    let activity = part(
        conn,
        instance,
        LinkProperty::ProvisionActivity,
        &[Class::Publication],
        date,
    );
    let london = (L::Label, "London");
    part(conn, activity, LinkProperty::Place, &[Class::Place], london);
    let murray = (L::Label, "John Murray");
    part(
        conn,
        activity,
        LinkProperty::Agent,
        &[Class::Organization],
        murray,
    );
    let activities: Vec<ProvisionActivityDetail> = provision_activity_detail::table
        .select(ProvisionActivityDetail::as_select())
        .load(conn)
        .unwrap();
    assert_eq!(
        activities,
        [ProvisionActivityDetail {
            resource_id: instance,
            provision_activity_id: activity,
            classes: vec![Class::Publication],
            date: Some("1815".into()),
            places: vec!["London".into()],
            agents: vec!["John Murray".into()],
        }]
    );
}

#[test]
fn every_link_property_saves_and_loads() {
    let database = Database::create();
    let conn = &mut database.connect();
    for &property in LinkProperty::ALL {
        let class = |end: Option<Class>| end.unwrap_or(Class::Work);
        let subject = store::create(conn, None, &[class(property.domain())])
            .unwrap()
            .id;
        let object = store::create(conn, None, &[class(property.range())])
            .unwrap()
            .id;
        assert!(store::link(conn, subject, property, object).unwrap());
        assert!(!store::link(conn, subject, property, object).unwrap());
        let loaded = store::describe(conn, subject).unwrap().unwrap();
        assert_eq!(loaded.links, [(property, object)]);

        if property.range().is_some() {
            let untyped = store::create(conn, None, &[]).unwrap().id;
            let error = store::link(conn, subject, property, untyped).unwrap_err();
            let Error::DatabaseError(DatabaseErrorKind::ForeignKeyViolation, _) = error else {
                panic!("{property}: {error}");
            };
        }
    }
}

#[test]
fn iris_classes_and_long_values() {
    let database = Database::create();
    let conn = &mut database.connect();
    let iri = "http://example.org/agents/1";

    let first = store::find_or_create(conn, iri, &[Class::Person]).unwrap();
    let again = store::find_or_create(conn, iri, &[Class::Agent]).unwrap();
    assert_eq!(first, again);
    assert_eq!(store::find_by_iri(conn, iri).unwrap(), Some(first.clone()));
    assert!(store::create(conn, Some(iri), &[]).is_err());
    let loaded = store::describe(conn, first.id).unwrap().unwrap();
    assert_eq!(loaded.classes, [Class::Agent, Class::Person]);
    assert!(Class::Person.is_a(Class::Agent) && !Class::Agent.is_a(Class::Person));
    assert!(ResourceProperty::TranslationOf.is_a(ResourceProperty::DerivativeOf));

    // Longer than an index row may be, and incompressible enough to matter.
    let long: String = (0..4000_u32)
        .map(|i| char::from_u32(0x4e00 + i.wrapping_mul(2_654_435_761) % 20_000).unwrap())
        .collect();
    add(conn, first.id, LiteralProperty::Credits, &long);
    let found = store::find_by_literal(conn, LiteralProperty::Credits, &long).unwrap();
    assert_eq!(found, std::slice::from_ref(&first));
    let start: String = long.chars().take(300).collect();
    assert_eq!(
        store::find_by_literal(conn, LiteralProperty::Credits, &start).unwrap(),
        []
    );

    let both = NewLiteral {
        language: Some("en"),
        datatype: Some("http://www.w3.org/2001/XMLSchema#string"),
        ..NewLiteral::new(first.id, LiteralProperty::Label, "x")
    };
    assert!(store::add_literal(conn, both).is_err());
}

fn is_foreign_key_error<T>(result: QueryResult<T>) -> bool {
    matches!(
        result,
        Err(Error::DatabaseError(
            DatabaseErrorKind::ForeignKeyViolation,
            _
        ))
    )
}

#[test]
fn shelf_marks_must_be_shelf_marks() {
    let database = Database::create();
    let conn = &mut database.connect();
    let item = Item::create(conn, None, &[]).unwrap().id;
    let isbn = store::create(conn, None, &[Class::Isbn]).unwrap().id;
    let result = store::link(conn, item, LinkProperty::ShelfMark, isbn);
    assert!(is_foreign_key_error(result));
    for class in [Class::ShelfMark, Class::ShelfMarkDdc] {
        let mark = store::create(conn, None, &[class]).unwrap().id;
        assert!(store::link(conn, item, LinkProperty::ShelfMark, mark).unwrap());
    }
}

#[test]
fn a_removed_class_is_no_longer_found() {
    let database = Database::create();
    let conn = &mut database.connect();
    let iri = "http://example.org/1";
    let work = Work::create(conn, Some(iri), &[Class::Text]).unwrap();
    let remove = |conn: &mut PgConnection, class: Class| {
        diesel::delete(resource_class::table.find((work.id, class)))
            .execute(conn)
            .unwrap();
    };
    remove(conn, Class::Work);
    assert_eq!(
        Work::find_by_iri(conn, iri).unwrap(),
        Some(work),
        "a Text is a Work"
    );
    remove(conn, Class::Text);
    assert_eq!(Work::find_by_iri(conn, iri).unwrap(), None);
}

#[test]
fn long_iris_are_saved_and_unique() {
    let database = Database::create();
    let conn = &mut database.connect();
    let noise: String = (0..20_000_u32)
        .map(|i| char::from(b'a' + (i.wrapping_mul(2_654_435_761) >> 24) as u8 % 26))
        .collect();
    let iri = format!("http://example.org/{noise}");
    let made = store::find_or_create(conn, &iri, &[]).unwrap();
    assert_eq!(store::find_or_create(conn, &iri, &[]).unwrap(), made);
    assert_eq!(store::find_by_iri(conn, &iri).unwrap(), Some(made));
    assert!(store::create(conn, Some(&iri), &[]).is_err());
}

#[test]
fn equal_rdf_literals_are_saved_once() {
    let database = Database::create();
    let conn = &mut database.connect();
    let id = store::create(conn, None, &[]).unwrap().id;
    let plain = NewLiteral::new(id, LiteralProperty::Label, "x");
    // Longer than an index row may be.
    let noise = (0..20_000_u32)
        .map(|i| char::from(b'a' + (i.wrapping_mul(2_654_435_761) >> 24) as u8 % 26));
    let long: String = "http://example.org/".chars().chain(noise).collect();
    let language = |tag| NewLiteral {
        language: Some(tag),
        ..plain
    };
    let datatype = |iri| NewLiteral {
        datatype: Some(iri),
        ..plain
    };
    for (new, is_new) in [
        (language("en"), true),
        (language("EN"), false),
        (language("fr"), true),
        (plain, true),
        (datatype("http://www.w3.org/2001/XMLSchema#string"), false),
        (datatype("http://www.w3.org/2001/XMLSchema#token"), true),
        (datatype(&long), true),
        (datatype(&long), false),
    ] {
        assert_eq!(store::add_literal(conn, new).unwrap(), is_new, "{new:?}");
    }
}

#[test]
fn hierarchies_cover_links_and_literals() {
    use LiteralProperty as L;
    assert!(L::OriginDate.is_a(L::Date) && !L::Date.is_a(L::OriginDate));
    assert_eq!(L::Date.with_descendants().len(), 9);
    assert_eq!(L::MainTitle.domain(), Some(Class::Title));
    assert!(LinkProperty::BaseMaterial.is_a(LinkProperty::Material));
    assert!(LinkProperty::OriginPlace.is_a(LinkProperty::Place));
}

#[test]
fn joins_reach_details_and_the_link_view() {
    let database = Database::create();
    let conn = &mut database.connect();
    let instance = Instance::create(conn, None, &[]).unwrap();
    let value = (LiteralProperty::Value, "1");
    let isbn = part(
        conn,
        instance.id,
        LinkProperty::IdentifiedBy,
        &[Class::Isbn],
        value,
    );
    let label = (LiteralProperty::Label, "a source");
    let source = part(conn, isbn, LinkProperty::Source, &[Class::Source], label);

    let typed: Vec<i64> = resource_identified_by::table
        .inner_join(
            resource_source::table
                .on(resource_source::subject_id.eq(resource_identified_by::object_id)),
        )
        .select(resource_source::object_id)
        .load(conn)
        .unwrap();
    assert_eq!(typed, [source]);
    let through_view: Vec<i64> = resource_identified_by::table
        .inner_join(
            resource_link::table
                .on(resource_link::subject_id.eq(resource_identified_by::object_id)),
        )
        .filter(resource_link::property.eq(LinkProperty::Source))
        .select(resource_link::object_id)
        .load(conn)
        .unwrap();
    assert_eq!(through_view, [source]);
    let labels: Vec<String> = literal::table
        .inner_join(resource_class::table.on(resource_class::resource_id.eq(literal::resource_id)))
        .inner_join(class::table.on(class::name.eq(resource_class::class)))
        .filter(literal::resource_id.eq(source))
        .select(class::label)
        .load(conn)
        .unwrap();
    assert_eq!(labels, ["Source"]);

    let work = Work::create(conn, None, &[]).unwrap();
    store::relate(conn, instance.id, ResourceProperty::InstanceOf, work.id).unwrap();
    let owner = Resource {
        id: instance.id,
        iri: None,
    };
    let read = ResourceRelationshipBoth::belonging_to(&owner)
        .select(ResourceRelationshipBoth::as_select())
        .load(conn)
        .unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].property, ResourceProperty::InstanceOf);
    assert_eq!(read[0].object_id, work.id);
}

#[test]
fn triggers_and_data_only_restores_work_without_a_search_path() {
    let database = Database::create();
    let conn = &mut database.connect();
    diesel::sql_query("SET search_path = ''")
        .execute(conn)
        .unwrap();
    for statement in [
        "INSERT INTO public.resource (id) VALUES (101), (102), (103), (104)",
        "INSERT INTO public.resource_class VALUES
            (101, 'Work'), (102, 'Instance'), (103, 'Item'), (104, 'ShelfMarkLcc')",
        "INSERT INTO public.item_shelf_mark VALUES (103, 104)",
        "INSERT INTO public.work_has_instance VALUES (101, 102)",
        "INSERT INTO public.resource_other_physical_format VALUES (102, 101)",
        "INSERT INTO public.resource_relationship VALUES (102, 'partOf', 101)",
        "INSERT INTO public.literal (resource_id, property, value)
            VALUES (102, 'dimensions', '20 cm'), (101, 'rdfs:label', 'x')",
        "SELECT * FROM public.title_detail",
        "SELECT * FROM public.resource_relationship_both",
    ] {
        diesel::sql_query(statement).execute(conn).unwrap();
    }
    diesel::sql_query("RESET search_path")
        .execute(conn)
        .unwrap();

    let copy_database = Database::create();
    let copy = &mut copy_database.connect();
    let dump = Command::new("pg_dump")
        .args(["--data-only", "--disable-triggers", "--exclude-table=class"])
        .arg("--exclude-table=__diesel_schema_migrations")
        .arg(database.url())
        .output()
        .unwrap();
    assert!(dump.status.success());
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), dump.stdout).unwrap();
    let restore = |user| {
        Command::new("psql")
            .args(["--quiet", "--no-psqlrc", "--output=/dev/null"])
            .args(["--set=ON_ERROR_STOP=1", "--single-transaction", "--file"])
            .arg(file.path())
            .arg(copy_database.url_as(user))
            .status()
            .unwrap()
            .success()
    };
    // Without a superuser it must fail outright, not lose part of the data.
    for statement in [
        "CREATE ROLE restorer LOGIN",
        "GRANT ALL ON ALL TABLES IN SCHEMA public TO restorer",
    ] {
        diesel::sql_query(statement).execute(copy).unwrap();
    }
    assert!(!restore("restorer"));
    assert_eq!(resource::table.count().get_result(copy), Ok(0_i64));
    assert!(restore("postgres"));
    for id in 101..=104 {
        assert_eq!(store::describe(copy, id), store::describe(conn, id));
    }
}

/// Runs `first` and `second` over and over, each on its own connection.
fn race(
    database: &Database,
    first: impl Fn(&mut PgConnection) + Sync,
    second: impl Fn(&mut PgConnection) + Sync,
) {
    let end = Instant::now() + Duration::from_secs(2);
    let repeat = |step: &(dyn Fn(&mut PgConnection) + Sync)| {
        let conn = &mut database.connect();
        while Instant::now() < end {
            step(conn);
        }
    };
    std::thread::scope(|scope| {
        scope.spawn(|| repeat(&first));
        scope.spawn(|| repeat(&second));
    });
}

const RACE_IRI: &str = "http://example.org/race";

fn delete_raced(conn: &mut PgConnection) {
    diesel::delete(resource::table.filter(resource::iri.eq(RACE_IRI)))
        .execute(conn)
        .unwrap();
}

#[test]
fn find_or_create_survives_deletion() {
    let database = Database::create();
    race(
        &database,
        |conn| {
            store::find_or_create(conn, RACE_IRI, &[Class::Work]).unwrap();
        },
        delete_raced,
    );
}

#[test]
fn stating_classes_in_any_order_does_not_deadlock() {
    let database = Database::create();
    let conn = &mut database.connect();
    let id = store::create(conn, None, &[]).unwrap().id;
    let state = |conn: &mut PgConnection, classes: &[Class]| {
        store::add_classes(conn, id, classes).unwrap();
        // Taken in a fixed order, so that only add_classes could deadlock.
        for class in Class::ALL.iter().filter(|class| classes.contains(class)) {
            diesel::delete(resource_class::table.find((id, class)))
                .execute(conn)
                .unwrap();
        }
    };
    let forward = Class::ALL;
    let backward: Vec<_> = forward.iter().rev().copied().collect();
    race(
        &database,
        |conn| state(conn, forward),
        |conn| state(conn, &backward),
    );
}

#[test]
fn describe_reads_one_snapshot() {
    let database = Database::create();
    let conn = &mut database.connect();
    let id = store::create(conn, None, &[]).unwrap().id;
    race(
        &database,
        |conn| {
            // The class and the literal always change together.
            conn.transaction(|conn| {
                store::add_classes(conn, id, &[Class::Work])?;
                store::add_literal(conn, NewLiteral::new(id, LiteralProperty::Label, "x"))
            })
            .unwrap();
            conn.transaction(|conn| {
                diesel::delete(resource_class::table).execute(conn)?;
                diesel::delete(literal::table).execute(conn)
            })
            .unwrap();
        },
        |conn| {
            let read = store::describe(conn, id).unwrap().unwrap();
            assert_eq!(read.classes.len(), read.literals.len());
        },
    );
    conn.test_transaction::<_, Error, _>(|conn| {
        assert!(store::describe(conn, id)?.is_some());
        Ok(())
    });
}

#[test]
fn stating_different_classes_does_not_deadlock() {
    let database = Database::create();
    let conn = &mut database.connect();
    let ids: Vec<i64> = (0..1000)
        .map(|_| store::create(conn, None, &[]).unwrap().id)
        .collect();
    // Each set has a kind of Work and a kind of Instance, in opposite enum order.
    let sets = [
        [Class::Text, Class::Print],
        [Class::Archival, Class::Collection],
    ];
    let barrier = Barrier::new(sets.len());
    let failures: Vec<String> = std::thread::scope(|scope| {
        let sessions = sets.map(|classes| {
            let (ids, barrier, database) = (&ids, &barrier, &database);
            scope.spawn(move || {
                let conn = &mut database.connect();
                let mut failures = Vec::new();
                for &id in ids {
                    barrier.wait();
                    if let Err(error) = store::add_classes(conn, id, &classes) {
                        failures.push(error.to_string());
                    }
                }
                failures
            })
        });
        let sessions = sessions.into_iter();
        sessions
            .flat_map(|session| session.join().unwrap())
            .collect()
    });
    assert_eq!(failures, Vec::<String>::new());
}

fn is_duplicate_error<T>(result: &QueryResult<T>) -> bool {
    matches!(
        result,
        Err(Error::DatabaseError(DatabaseErrorKind::UniqueViolation, _))
    )
}

#[test]
fn creating_a_used_iri_is_a_duplicate_error() {
    let database = Database::create();
    let conn = &mut database.connect();
    store::create(conn, Some("http://example.org/1"), &[]).unwrap();
    let again = store::create(conn, Some("http://example.org/1"), &[]);
    assert!(is_duplicate_error(&again), "{again:?}");

    let create = |conn: &mut PgConnection| {
        let result = store::create(conn, Some(RACE_IRI), &[]);
        assert!(result.is_ok() || is_duplicate_error(&result), "{result:?}");
        delete_raced(conn);
    };
    race(&database, create, create);
}

#[test]
fn a_class_table_row_stays_while_its_class_is_stated() {
    let database = Database::create();
    let conn = &mut database.connect();
    let work = Work::create(conn, None, &[Class::Text]).unwrap();
    let delete = |conn: &mut PgConnection| diesel::delete(work::table.find(work.id)).execute(conn);
    assert!(is_foreign_key_error(delete(conn)));
    let upserted = diesel::insert_into(work::table)
        .values(work::id.eq(work.id))
        .on_conflict(work::id)
        .do_update()
        .set(work::id.eq(work.id))
        .execute(conn);
    assert_eq!(upserted, Ok(1), "the row stays, so nothing is lost");
    diesel::delete(resource_class::table).execute(conn).unwrap();
    assert_eq!(delete(conn), Ok(1));

    store::add_classes(conn, work.id, &[Class::Work]).unwrap();
    assert_eq!(work::table.count().get_result(conn), Ok(1_i64));
    let deleted = diesel::delete(resource::table.find(work.id)).execute(conn);
    assert_eq!(deleted, Ok(1), "deleting the resource is always allowed");
    assert_eq!(work::table.count().get_result(conn), Ok(0_i64));
}

#[test]
fn a_class_table_is_not_truncated_while_its_classes_are_stated() {
    let database = Database::create();
    let conn = &mut database.connect();
    let truncate = |conn: &mut PgConnection, table: &str| {
        diesel::sql_query(format!("TRUNCATE \"{table}\" CASCADE")).execute(conn)
    };
    let id = store::create(conn, None, Class::ALL).unwrap().id;
    let tables: BTreeSet<_> = Class::ALL.iter().map(|class| class.class_table()).collect();
    for table in &tables {
        assert!(is_foreign_key_error(truncate(conn, table)), "{table}");
    }
    assert_eq!(work::table.count().get_result(conn), Ok(1_i64));

    // Only classes that belong to the table matter.
    diesel::delete(resource_class::table.filter(resource_class::class.eq("Title")))
        .execute(conn)
        .unwrap();
    assert!(is_foreign_key_error(truncate(conn, "work")));
    diesel::delete(resource_class::table).execute(conn).unwrap();
    truncate(conn, "work").unwrap();
    assert_eq!(work::table.count().get_result(conn), Ok(0_i64));

    store::add_classes(conn, id, &[Class::Work]).unwrap();
    truncate(conn, "resource").expect("emptying everything is always allowed");
    assert_eq!(resource_class::table.count().get_result(conn), Ok(0_i64));
    assert_eq!(work::table.count().get_result(conn), Ok(0_i64));
}

#[test]
fn language_tags_ignore_case_in_a_turkish_database() {
    let database = Database::with_options(
        "TEMPLATE template0 LOCALE_PROVIDER icu ICU_LOCALE 'tr-TR' LOCALE 'C'",
    );
    let conn = &mut database.connect();
    conn.run_pending_migrations(MIGRATIONS).unwrap();
    let id = store::create(conn, None, &[]).unwrap().id;
    for (tag, is_new) in [("it", true), ("IT", false)] {
        let new = NewLiteral {
            language: Some(tag),
            ..NewLiteral::new(id, LiteralProperty::Label, "x")
        };
        assert_eq!(store::add_literal(conn, new).unwrap(), is_new, "{tag}");
    }
}

#[test]
fn another_role_can_use_tables_in_the_owners_schema() {
    let database = Database::with_options("");
    let run = |conn: &mut PgConnection, statements: &[&str]| {
        for statement in statements {
            diesel::sql_query(*statement).execute(conn).unwrap();
        }
    };
    run(
        &mut database.connect(),
        &[
            "CREATE ROLE lib LOGIN",
            "CREATE ROLE app LOGIN",
            "CREATE SCHEMA lib AUTHORIZATION lib",
        ],
    );
    let owner = &mut PgConnection::establish(&database.url_as("lib")).unwrap();
    owner.run_pending_migrations(MIGRATIONS).unwrap();
    run(
        owner,
        &[
            "GRANT USAGE ON SCHEMA lib TO app",
            "GRANT ALL ON ALL TABLES IN SCHEMA lib TO app",
            "GRANT ALL ON ALL SEQUENCES IN SCHEMA lib TO app",
        ],
    );

    let app = &mut PgConnection::establish(&database.url_as("app")).unwrap();
    run(
        app,
        &[
            "SET search_path = lib, public",
            // Must not be mistaken for the real table.
            "CREATE TEMPORARY TABLE class (name text, parent text, class_table text)",
        ],
    );
    let work = Work::create(app, None, &[]).unwrap();
    let instance = Instance::create(app, None, &[]).unwrap();
    assert!(store::relate(app, instance.id, ResourceProperty::InstanceOf, work.id).unwrap());
    let item = Item::create(app, None, &[]).unwrap().id;
    let mark = store::create(app, None, &[Class::ShelfMark]).unwrap().id;
    assert!(store::link(app, item, LinkProperty::ShelfMark, mark).unwrap());
}

fn orphans(conn: &mut PgConnection) -> Vec<i64> {
    orphaned_resource::table
        .order(orphaned_resource::id)
        .select(orphaned_resource::id)
        .load(conn)
        .unwrap()
}

#[test]
fn orphans_are_deleted_and_shared_resources_stay() {
    use LiteralProperty::Label;
    let database = Database::create();
    let conn = &mut database.connect();
    let work = Work::create(conn, None, &[]).unwrap().id;
    let other = Work::create(conn, None, &[]).unwrap().id;

    let title = part(
        conn,
        work,
        LinkProperty::Title,
        &[Class::Title],
        (Label, "t"),
    );
    let note = part(
        conn,
        title,
        LinkProperty::Note,
        &[Class::Note],
        (Label, "n"),
    );
    let source = part(
        conn,
        note,
        LinkProperty::Source,
        &[Class::Source],
        (Label, "s"),
    );
    let agent = (Label, "shared");
    let contribution = [Class::Contribution];
    let first = part(
        conn,
        work,
        LinkProperty::Contribution,
        &contribution,
        (Label, "1"),
    );
    let second = part(
        conn,
        other,
        LinkProperty::Contribution,
        &contribution,
        (Label, "2"),
    );
    let shared = part(conn, first, LinkProperty::Agent, &[Class::Person], agent);
    store::link(conn, second, LinkProperty::Agent, shared).unwrap();
    let iri = "http://example.org/roles/1";
    let named = store::find_or_create(conn, iri, &[Class::Role]).unwrap().id;
    store::link(conn, first, LinkProperty::Role, named).unwrap();
    // Related, so reachable, whichever end of the stored row each one is.
    let [whole, piece, event] = [Class::Topic, Class::Topic, Class::Event]
        .map(|class| store::create(conn, None, &[class]).unwrap().id);
    store::relate(conn, whole, ResourceProperty::HasPart, piece).unwrap();
    store::relate(conn, other, ResourceProperty::EventContentOf, event).unwrap();
    // Descriptions in their own right, one of them known only by a subclass.
    let roots = [Class::Text, Class::Instance, Class::Item, Class::Hub]
        .map(|class| store::create(conn, None, &[class]).unwrap().id);

    assert_eq!(orphans(conn), Vec::<i64>::new());
    assert_eq!(store::delete_orphans(conn), Ok(0));
    diesel::delete(resource::table.find(work))
        .execute(conn)
        .unwrap();
    assert_eq!(orphans(conn), [title, first]);
    assert_eq!(store::delete_orphans(conn), Ok(4));
    assert_eq!(orphans(conn), Vec::<i64>::new());

    let left: BTreeSet<i64> = resource::table
        .select(resource::id)
        .load(conn)
        .unwrap()
        .into_iter()
        .collect();
    let kept = [other, second, shared, named, whole, piece, event];
    assert_eq!(left, kept.into_iter().chain(roots).collect());
    for gone in [title, note, source, first] {
        assert_eq!(store::describe(conn, gone).unwrap(), None);
    }
}

#[test]
fn deleting_orphans_never_loses_a_new_link() {
    let database = Database::create();
    let conn = &mut database.connect();
    let work = Work::create(conn, None, &[]).unwrap().id;
    // The first link locks a row in the title table, the second one in resource.
    for (class, property) in [
        (Class::Title, LinkProperty::Title),
        (Class::Topic, LinkProperty::Subject),
    ] {
        let id = store::create(conn, None, &[class]).unwrap().id;
        std::thread::scope(|scope| {
            let cleanup = conn
                .transaction(|conn| {
                    store::link(conn, work, property, id)?;
                    // The cleanup cannot see this link yet, so it must wait for it.
                    let cleanup =
                        scope.spawn(|| store::delete_orphans(&mut database.connect()).unwrap());
                    let waiting = "SELECT 1 FROM pg_stat_activity
                        WHERE datname = current_database() AND wait_event_type = 'Lock'";
                    let end = Instant::now() + Duration::from_secs(10);
                    while diesel::sql_query(waiting).execute(conn)? == 0 {
                        assert!(Instant::now() < end, "{property}: the cleanup never waited");
                        // Activity is otherwise read once per transaction.
                        diesel::sql_query("SELECT pg_stat_clear_snapshot()").execute(conn)?;
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Ok::<_, Error>(cleanup)
                })
                .unwrap();
            assert_eq!(cleanup.join().unwrap(), 0, "{property}");
        });
        let loaded = store::describe(conn, work).unwrap().unwrap();
        assert!(
            loaded.links.contains(&(property, id)),
            "{property} was lost"
        );
    }
}

#[test]
fn deleting_orphans_needs_read_committed() {
    let database = Database::create();
    let conn = &mut database.connect();
    let id = store::create(conn, None, &[Class::Title]).unwrap().id;
    let result = conn
        .build_transaction()
        .repeatable_read()
        .run(store::delete_orphans);
    assert!(result.is_err());
    assert_eq!(orphans(conn), [id]);
    assert_eq!(conn.transaction(store::delete_orphans), Ok(1));
}
