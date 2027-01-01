# bibframe_diesel

[BIBFRAME 3.0.1](https://id.loc.gov/ontologies/bibframe.html), the Library of
Congress vocabulary for describing library materials, as PostgreSQL tables with
[Diesel](https://diesel.rs) models. It needs PostgreSQL 15 or later and libpq.

```no_run
use bibframe_diesel::models::{Instance, NewLiteral, Work};
use bibframe_diesel::terms::{Class, LinkProperty, LiteralProperty, ResourceProperty};
use bibframe_diesel::{MIGRATIONS, store};
use diesel::{Connection, PgConnection};
use diesel_migrations::MigrationHarness;

# fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
let conn = &mut PgConnection::establish("postgres://localhost/library")?;
conn.run_pending_migrations(MIGRATIONS)?;

let work = conn.transaction(|conn| {
    let work = Work::create(conn, Some("http://example.org/works/1"), &[Class::Text])?;
    let title = store::create(conn, None, &[Class::Title])?;
    store::add_literal(conn, NewLiteral::new(title.id, LiteralProperty::MainTitle, "Emma"))?;
    store::link(conn, work.id, LinkProperty::Title, title.id)?;
    Ok::<_, diesel::result::Error>(work)
})?;

let instance = Instance::create(conn, None, &[Class::Print])?;
store::relate(conn, instance.id, ResourceProperty::InstanceOf, work.id)?;
assert_eq!(work.instances(conn)?.len(), 1);
# Ok(())
# }
```

## How BIBFRAME maps to tables

| BIBFRAME | PostgreSQL |
| --- | --- |
| Anything with an IRI, or a blank node | A row in `resource` |
| `rdf:type` | Rows in `resource_class`, one per stated class |
| 90 top-level classes | A table each, such as `work`, sharing its key with `resource` |
| 134 subclasses, such as `Isbn` | Rows in `class` and `resource_class` only |
| 97 object properties | A link table each, named `<domain>_<property>`, or `resource_<property>` if any class may be the subject |
| 11 properties below `relatedTo` that have a domain or range, such as `instanceOf` | 6 link tables, each shared by a property and its inverse |
| `relatedTo` and the 42 other properties below it | `resource_relationship` |
| 69 literal properties | `literal` |
| 11 pure inverses, such as `titleOf` | Not stored: read the forward link table by `object_id` |

- **State classes through `resource_class`** (or `store::add_classes`). A trigger
  then adds the resource to the right class table. Removing a class does not
  remove the class table row, because that would delete the links that use it.
  Ask `resource_class`, not the class table, what something is.
- **Delete from `resource`, not from a class table.** That removes everything stated
  about the resource. The database refuses to delete a class table row, or to truncate
  the table, while a class that belongs to the table is still stated.
- **Deleting a resource leaves its parts behind**, such as its titles and contributions,
  because other resources may share them. `store::delete_orphans`, or
  `SELECT delete_orphaned_resources()`, deletes every resource that has no IRI and that
  nothing links to. Works, instances, items, hubs and anything in a relationship stay.
  - Read the `orphaned_resource` view first to see what would go. It does not list what
    those would orphan in turn.
  - An agent or subject that you want to keep while it is unused needs an IRI.
  - Save a new resource and the link to it in one transaction, or a cleanup in between
    may delete it.
- **Roles that save data need `UPDATE`** as well as `SELECT` and `INSERT`, even if they
  only add rows. Saving locks existing rows with `FOR KEY SHARE`, which requires it.
- **Raise `max_locks_per_transaction`** if many sessions write at once. Deleting one
  resource takes about 400 locks, because it checks every link table. At PostgreSQL's
  default of 64, around 80 such deletes at once can fail with `out of shared memory`.
  A value of 256 is enough for that.
- **Link tables enforce domain and range** with foreign keys, plus a trigger for
  `item_shelf_mark`, whose range is a subclass. A trigger on `literal` checks domains,
  so state a resource's classes before its literals. RDF treats domain and range as
  hints, so some published data may be rejected.
- **A relationship and its inverse are one row.** `store::relate` accepts either and
  picks the table. In SQL, `resource_relationship` also accepts either, but refuses
  the 11 properties with link tables. Insert those in the direction the table is named
  for: `work_has_instance`, `item_item_of`, `event_event_content`,
  `instance_has_reproduction`, `work_arrangement` or `resource_other_physical_format`.
  Read `resource_relationship_both` to see every relationship from both ends.
- **`otherPhysicalFormat` is symmetric, but only its object must be an `Instance`.**
  Either end may be the one that is.
- **Parent classes and properties are not added for you.** Use `is_a` and
  `with_descendants` on the enums to work with the hierarchy. For example, filter
  by `LiteralProperty::Date.with_descendants()` to find every kind of date.
- **Literals are text**, with an optional language tag or datatype. BIBFRAME dates
  are often EDTF values such as `19uu`, which the `date` type cannot hold.
- `rdfs:label` and `rdf:value` are included as literal properties. They are not
  BIBFRAME terms, but BIBFRAME data keeps names and identifier values in them.
- BIBFRAME 3.0.1 misspells the range of `mediumComponentQualifier` as
  `MediumComponentQualifer`. It is mapped to `MediumComponentQualifier`.
- `resource_relation` and `resource_relationship` differ: the first is the link
  table for `bf:relation`, which points to a `Relation` resource.

Diesel must be told which tables can share a query. Allowing every pair would slow
compiling, so only joins that the ontology declares and a few common ones are
allowed. For others, use two views that can be joined to any table: `resource_link`,
which combines the 97 link tables outside the `relatedTo` hierarchy, and
`resource_relationship_both`, which covers `relatedTo` and everything below it.

## Reading details as columns

Four views show common details without joining to `literal`: `title_detail`,
`identifier_detail`, `contribution_detail` and `provision_activity_detail`. For example:

```sql
SELECT main_title, subtitle FROM title_detail WHERE resource_id = 1;
```

- **A text column shows one value**, the first by `position`. `literal` holds any
  others, such as a title in a second script, and every language tag.
- **`classes`, `roles`, `places` and similar are arrays** of every value. Linked
  resources appear by label, or else code, or else IRI.
- **Check `statuses` on identifiers**, because cancelled ones are listed too.
- **`contribution_detail` has a row for each agent**, so a contribution with two agents
  appears twice.

The views are read-only. A role that reads them needs `SELECT` on `literal` and
`resource` as well, because the functions they call run as that role. They look up each value separately, so filter by
`resource_id`. To find a resource by a value, search `literal`, as
`store::find_by_literal` does.

The LC extension vocabulary (BFLC) and RDF import and export are not included.

## Development

The second migration, `src/schema.rs` and `src/generated/` are generated from
`ontology/bibframe-3.0.1.rdf`. After changing the generator, run:

```sh
cargo run -p bibframe_diesel_codegen
cargo test -p bibframe_diesel -p bibframe_diesel_codegen
```

The generator overwrites the second migration. That is only safe until a database
you want to keep has run it, because Diesel never reruns a migration. From then on,
leave the existing migrations alone and put each change in a new one.

To copy only the data into an empty database that is already migrated, turn
triggers off so that they do not add rows the dump also contains. This needs a
superuser; for anyone else it fails and leaves the copy unchanged. A full dump and
restore needs neither.

```sh
pg_dump --data-only --disable-triggers --exclude-table=class \
    --exclude-table=__diesel_schema_migrations --file=data.sql library &&
    psql --set=ON_ERROR_STOP=1 --single-transaction --file=data.sql copy
```

Tests start temporary PostgreSQL servers, so `initdb`, `pg_ctl`, `pg_dump` and
`psql` must be on your `PATH`. The generator and its test also need `rustfmt`.
