//! Saves what a form says about a work, one of its editions and a copy, all at once or not at all.

use std::collections::{BTreeMap, BTreeSet};

use diesel_async::AsyncPgConnection;
use uuid::Uuid;

use super::{
    Field, Record,
    mapping::{self, Description, Editor, NewWork},
};
use crate::{
    AppError, Config,
    graph::{self, Author, ChangeSet, Evidence, Kind, State},
    inventory::{
        copies::{self, Copy, Desk, NewCopy},
        take_turns,
    },
    sources::lookup,
    sql::sql,
};

#[derive(Debug, Clone, Default)]
pub struct Save {
    pub record: Record,
    pub target: Target,
    /// For new editions
    pub digital: bool,
    /// Show it to members. Published things stay so in any case.
    pub publish: bool,
    /// The revisions that the form showed
    pub expected: BTreeMap<String, i64>,
    /// The description that the form was filled with
    pub proposal: Option<Uuid>,
    /// A first copy for a new edition
    pub copy: Option<NewCopy>,
    /// Fields that no source may change. Missing if the form doesn't say.
    pub locks: Option<BTreeSet<String>>,
    pub explanation: String,
}

#[derive(Debug, Clone, Default)]
pub enum Target {
    /// A new work with an edition
    #[default]
    NewWork,
    /// A new edition of this work
    NewEdition(String),
    /// A work that is there already, with one of its editions if that was shown too
    Existing {
        work: String,
        instance: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct Saved {
    pub work: String,
    pub instance: Option<String>,
    pub revision: Option<i64>,
    pub copy: Option<Copy>,
}

/// Must run in a transaction.
#[expect(
    clippy::too_many_lines,
    reason = "one step after another, in one transaction"
)]
pub async fn save(
    conn: &mut AsyncPgConnection,
    config: &Config,
    user: Uuid,
    save: Save,
) -> Result<Saved, AppError> {
    take_turns(conn).await?;
    let (origin, author) = (&config.public_url, Author::staff(user));
    if save.publish && save.record.title.is_empty() {
        return Err(AppError::field(
            "title",
            "Enter a title, or save this as a draft.",
        ));
    }
    let proposal = match save.proposal {
        Some(id) => Some(lookup::proposal(conn, id).await?),
        None => None,
    };
    let state = if save.publish {
        State::Published
    } else {
        State::Draft
    };
    let mut change = ChangeSet::new("");
    change.explanation = super::record::clean(&save.explanation, false);
    change.expected.clone_from(&save.expected);
    change.evidence = proposal.as_ref().map(|proposal| Evidence {
        provider: proposal.provider.clone(),
        source_record: proposal.source_record,
        source_iri: proposal.address.clone(),
        confidence: proposal.basis.clone(),
        decision: "reviewed by staff".to_owned(),
    });

    let (work, instance, before) = match &save.target {
        Target::Existing { work, instance } => {
            check_edition(conn, work, instance.as_deref()).await?;
            "edit".clone_into(&mut change.action);
            let description = Description::load(conn, origin, work, instance.as_deref()).await?;
            let before = description.record();
            let fields: Vec<Field> = Field::all()
                .filter(|field| {
                    (instance.is_some() || Field::WORK.contains(field))
                        && save.record.get(*field) != before.get(*field)
                })
                .collect();
            let mut editor = Editor::start(conn, origin, &mut change).await?;
            editor.edit(&description, &save.record, &fields).await?;
            if save.publish {
                publish(conn, &mut change, work, instance.as_deref()).await?;
            }
            (work.clone(), instance.clone(), before)
        }
        new => {
            let work = match new {
                Target::NewEdition(work) => Some(work),
                _ => None,
            };
            if let Some(work) = work
                && graph::get_active(conn, work, Kind::Work).await?.state == State::Draft
                && save.publish
            {
                return Err(AppError::field(
                    "",
                    "Publish the work first. Members can’t see an edition of a draft.",
                ));
            }
            (if work.is_some() {
                "add an edition"
            } else {
                "add"
            })
            .clone_into(&mut change.action);
            let original = match &proposal {
                Some(proposal) => lookup::original(conn, proposal).await?,
                None => None,
            };
            let new = NewWork {
                record: &save.record,
                state,
                digital: save.digital,
                original: original.as_ref(),
                work: work.map(String::as_str),
            };
            let (work, instance) = mapping::create(conn, origin, &mut change, new).await?;
            (work, Some(instance), Record::default())
        }
    };
    if let Some(proposal) = &proposal {
        change.identities =
            free_identities(conn, proposal.identities(&work, instance.as_deref())).await?;
    }
    let changed = !change.is_empty();
    let committed = if changed {
        Some(graph::commit(conn, origin, author, &change).await?)
    } else {
        None
    };
    lock(conn, user, &work, instance.as_deref(), &before, &save).await?;
    if proposal.is_some() {
        lookup::resolve(conn, &work).await?;
    }
    let copy = match (save.copy, &instance) {
        (Some(mut copy), Some(instance)) => {
            copy.instance.clone_from(instance);
            let mut desk = Desk {
                conn,
                origin,
                author,
                library: &config.library_name,
                key: None,
            };
            Some(copies::add(&mut desk, &copy).await?)
        }
        _ => None,
    };
    Ok(Saved {
        work,
        instance,
        revision: committed.map(|committed| committed.revision),
        copy,
    })
}

async fn check_edition(
    conn: &mut AsyncPgConnection,
    work: &str,
    instance: Option<&str>,
) -> Result<(), AppError> {
    graph::get_active(conn, work, Kind::Work).await?;
    let Some(instance) = instance else {
        return Ok(());
    };
    graph::get_active(conn, instance, Kind::Instance).await?;
    let parent: Option<String> = sql("SELECT work_id FROM instances WHERE id = $1")
        .bind(instance)
        .value(conn)
        .await?;
    if parent.as_deref() == Some(work) {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

/// Publishes drafts, with the copies that were added to them.
async fn publish(
    conn: &mut AsyncPgConnection,
    change: &mut ChangeSet,
    work: &str,
    instance: Option<&str>,
) -> Result<(), AppError> {
    let drafts: Vec<String> = sql(
        "SELECT id FROM entities WHERE state = 'draft' AND (id = $1 OR id = $2
            OR id IN (SELECT id FROM items WHERE instance_id = $2))",
    )
    .bind(work)
    .bind(instance.map(str::to_owned))
    .values(conn)
    .await?;
    change
        .states
        .extend(drafts.into_iter().map(|id| (id, State::Published)));
    Ok(())
}

/// Each record of another catalogue belongs to one of ours. The first stays.
async fn free_identities(
    conn: &mut AsyncPgConnection,
    identities: Vec<graph::Identity>,
) -> Result<Vec<graph::Identity>, AppError> {
    let mut free = Vec::new();
    for identity in identities {
        let taken: Option<String> = sql(
            "SELECT entity_id FROM identity_links WHERE provider = $1 AND kind = $2 AND external_id = $3 AND status = 'confirmed'",
        )
        .bind(&identity.provider)
        .bind(identity.kind)
        .bind(&identity.external_id)
        .value(conn)
        .await?;
        if taken.is_none() {
            free.push(identity);
        }
    }
    Ok(free)
}

/// The fields of these entities that sources may not change.
pub async fn locks(
    conn: &mut AsyncPgConnection,
    entities: &[&str],
) -> Result<BTreeSet<String>, AppError> {
    let fields: Vec<String> =
        sql("SELECT DISTINCT field FROM field_locks WHERE entity_id = ANY ($1)")
            .bind(entities)
            .values(conn)
            .await?;
    Ok(fields.into_iter().collect())
}

/// Remembers which fields are locked. Those that someone has emptied are too, so that they stay empty.
async fn lock(
    conn: &mut AsyncPgConnection,
    user: Uuid,
    work: &str,
    instance: Option<&str>,
    before: &Record,
    save: &Save,
) -> Result<(), AppError> {
    for (owner, fields) in [
        (Some(work), &Field::WORK[..]),
        (instance, &Field::INSTANCE[..]),
    ] {
        let Some(owner) = owner else { continue };
        for field in fields {
            let emptied = !before.get(*field).is_empty() && save.record.get(*field).is_empty();
            let chosen = save.locks.as_ref().map(|locks| locks.contains(field.key()));
            if emptied || chosen == Some(true) {
                sql("INSERT INTO field_locks (entity_id, field, locked_by) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
                    .bind(owner)
                    .bind(field.key())
                    .bind(user)
                    .run(conn)
                    .await?;
            } else if chosen == Some(false) {
                sql("DELETE FROM field_locks WHERE entity_id = $1 AND field = $2")
                    .bind(owner)
                    .bind(field.key())
                    .run(conn)
                    .await?;
            }
        }
    }
    Ok(())
}

/// What is wrong with a form's fields, each under its own name.
pub fn read(
    values: impl Fn(Field) -> Option<String>,
    base: Record,
) -> (Record, Vec<crate::error::FieldError>) {
    let (mut record, mut errors) = (base, Vec::new());
    for field in Field::all() {
        if let Some(text) = values(field)
            && let Err(message) = record.set(field, &text)
        {
            errors.push(crate::error::FieldError::new(field.key(), message));
        }
    }
    (record, errors)
}
