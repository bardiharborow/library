//! Filling gaps in new descriptions. Only values that two sources agree on are taken over without
//! asking, and only where nothing is. Everything else waits for a librarian.

use std::collections::{BTreeMap, BTreeSet};

use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::Deserialize;
use serde_json::json;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use super::{Level, Query, lookup};
use crate::{
    AppError, AppState,
    catalogue::{
        Field, Record, edit,
        mapping::{self, Editor},
    },
    graph::{self, Author, ChangeSet, Evidence, State},
    jobs::{Lease, Outcome},
    sql::sql,
};

/// Text without what differs between catalogues: case, accents and punctuation.
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text
        .nfkd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
    {
        // An apostrophe is inside a word, and other punctuation is between words.
        if c.is_alphanumeric() {
            folded.extend(c.to_lowercase());
        } else if !matches!(c, '\'' | '’' | '‘' | 'ʼ')
            && !folded.ends_with(' ')
            && !folded.is_empty()
        {
            folded.push(' ');
        }
    }
    folded.truncate(folded.trim_end().len());
    folded
}

#[derive(Deserialize)]
struct Payload {
    work: String,
}

/// What to ask about a work: a number that it has, or else its title and creator.
fn question(record: &Record) -> Option<Query> {
    if let Some(isbn) = record.identifier("isbn") {
        return Query::new("isbn", isbn).ok();
    }
    if let Some(lccn) = record.identifier("lccn") {
        return Query::new("lccn", lccn).ok();
    }
    let creator = record
        .contributors
        .first()
        .map_or("", |person| person.name.as_str());
    let language = record.languages.first().map_or("", String::as_str);
    Query::title(&record.full_title(), creator, language)
}

pub async fn run(state: &AppState, lease: &Lease) -> Result<Outcome, AppError> {
    let payload: Payload =
        serde_json::from_value(lease.payload.clone()).map_err(anyhow::Error::new)?;
    let origin = &state.config.public_url;
    let mut conn = state.db.get().await?;
    let work = match graph::find(&mut conn, &payload.work).await? {
        Some(work) if work.state == State::Published => work,
        _ => {
            return Ok(Outcome::Done(
                json!({ "skipped": "The work isn’t published any more." }),
            ));
        }
    };
    let instance = first_edition(&mut conn, &work.id).await?;
    let record = mapping::Description::load(&mut conn, origin, &work.id, instance.as_deref())
        .await?
        .record();
    let Some(query) = question(&record) else {
        return Ok(Outcome::Done(
            json!({ "skipped": "The work has nothing to look for." }),
        ));
    };
    if lease.attempts == 1 {
        conn.transaction(async |conn| {
            lease.check(conn).await?;
            lookup::resolve(conn, &work.id).await?;
            lookup::add_sources(conn, lease.id, &query).await
        })
        .await?;
    }
    drop(conn);
    let outcome = lookup::ask_all(state, lease, &query, Some(&work.id)).await?;
    if matches!(outcome, Outcome::Retry { .. }) {
        return Ok(outcome);
    }

    let mut conn = state.db.get().await?;
    let applied = conn
        .transaction(async |conn| {
            lease.check(conn).await?;
            apply(conn, origin, &work.id, instance.as_deref(), &query).await
        })
        .await?;
    let result = json!({ "work": work.id, "applied": applied });
    Ok(if matches!(outcome, Outcome::Partial(_)) {
        Outcome::Partial(result)
    } else {
        Outcome::Done(result)
    })
}

async fn first_edition(
    conn: &mut AsyncPgConnection,
    work: &str,
) -> Result<Option<String>, AppError> {
    sql("SELECT i.id FROM instances i JOIN entities e USING (id)
        WHERE i.work_id = $1 AND e.state = 'published' ORDER BY e.created_at, id LIMIT 1")
    .bind(work)
    .value(conn)
    .await
}

/// Fields of a work, and those of one edition
fn fields(level: Level) -> Vec<Field> {
    match level {
        Level::Work => vec![Field::Languages, Field::Classifications, Field::Subjects],
        Level::Instance => vec![
            Field::Publisher,
            Field::Place,
            Field::Published,
            Field::Extent,
            Field::Identifiers,
        ],
    }
}

/// Values that at least two sources agree on, for fields that are empty.
fn agreed(record: &Record, answers: &[(String, Record)], locked: &BTreeSet<String>) -> Record {
    let mut result = record.clone();
    for field in fields(Level::Work)
        .into_iter()
        .chain(fields(Level::Instance))
    {
        if !record.get(field).is_empty() || locked.contains(field.key()) {
            continue;
        }
        let separator = if field.is_codes() { ' ' } else { '\n' };
        // Who says what, in the words of the first
        let mut said: BTreeMap<String, (String, BTreeSet<&str>)> = BTreeMap::new();
        let mut speakers = BTreeSet::new();
        for (provider, answer) in answers {
            let text = answer.get(field);
            for value in text
                .split(separator)
                .filter(|value| !value.trim().is_empty())
            {
                speakers.insert(provider.as_str());
                let (_, providers) = said
                    .entry(fold(value))
                    .or_insert_with(|| (value.to_owned(), BTreeSet::new()));
                providers.insert(provider);
            }
        }
        let good: Vec<&str> = said
            .values()
            .filter(|(_, providers)| providers.len() > 1)
            .map(|(value, _)| value.as_str())
            .collect();
        let several = matches!(
            field,
            Field::Subjects | Field::Classifications | Field::Identifiers
        );
        // One value is only certain if nobody says anything else.
        if good.is_empty() || (!several && (said.len() > 1 || speakers.len() < 2)) {
            continue;
        }
        let text = good.join(&separator.to_string());
        let _ = result.set(field, &text);
    }
    result
}

/// Takes over what is certain, and returns the names of the fields.
async fn apply(
    conn: &mut AsyncPgConnection,
    origin: &url::Url,
    work: &str,
    instance: Option<&str>,
    query: &Query,
) -> Result<Vec<&'static str>, AppError> {
    let proposals = lookup::suggestions(conn, work).await?;
    let description = mapping::Description::load(conn, origin, work, instance).await?;
    let record = description.record();
    let same_title = |other: &Record| fold(&other.title) == fold(&record.title);
    // Without a number, nothing says that it is the same book. Then a librarian decides.
    let certain: Vec<_> = proposals
        .iter()
        .filter(|proposal| {
            let other = &proposal.record.record;
            let number = match query {
                Query::Isbn(isbn) => other
                    .identifiers
                    .iter()
                    .any(|id| id.scheme == "isbn" && id.value == *isbn && !id.invalid),
                Query::Lccn(lccn) => other
                    .identifiers
                    .iter()
                    .any(|id| id.scheme == "lccn" && id.value == *lccn && !id.invalid),
                _ => false,
            };
            proposal.level == Level::Instance && number && same_title(other)
        })
        .collect();
    let mut change = ChangeSet::new("enrich");
    let mut applied = Vec::new();
    let mut per_provider: BTreeMap<&str, usize> = BTreeMap::new();
    for proposal in &certain {
        *per_provider.entry(proposal.provider.as_str()).or_default() += 1;
    }
    // Several records of one source with the same number contradict each other.
    let answers: Vec<(String, Record)> = certain
        .iter()
        .filter(|proposal| per_provider.get(proposal.provider.as_str()) == Some(&1))
        .map(|proposal| (proposal.provider.clone(), proposal.record.record.clone()))
        .collect();
    if let Some(instance) = instance {
        let locked = edit::locks(conn, &[work, instance]).await?;
        let wanted = agreed(&record, &answers, &locked);
        let changed: Vec<Field> = Field::all()
            .filter(|field| wanted.get(*field) != record.get(*field))
            .collect();
        if !changed.is_empty() {
            let names: Vec<String> = answers
                .iter()
                .map(|(provider, _)| super::label(provider).to_owned())
                .collect();
            change.explanation = format!("The same in {}", names.join(" and "));
            change.evidence = Some(Evidence {
                provider: answers
                    .first()
                    .map_or_default(|(provider, _)| provider.clone()),
                source_record: certain.first().and_then(|proposal| proposal.source_record),
                source_iri: certain
                    .first()
                    .map_or_default(|proposal| proposal.address.clone()),
                confidence: "corroborated".to_owned(),
                decision: "automatic".to_owned(),
            });
            let mut editor = Editor::start(conn, origin, &mut change).await?;
            editor.edit(&description, &wanted, &changed).await?;
            applied.extend(changed.iter().map(|field| field.key()));
        }
    }
    if !change.add.is_empty() || !change.create.is_empty() {
        graph::commit(conn, origin, Author::system("enrichment"), &change).await?;
    }
    links(conn, work, &certain).await?;
    // What says nothing new needs nobody's time.
    let now = mapping::Description::load(conn, origin, work, instance)
        .await?
        .record();
    if proposals
        .iter()
        .all(|proposal| says_nothing_new(&now, &proposal.record.record))
    {
        lookup::resolve(conn, work).await?;
    }
    Ok(applied)
}

fn says_nothing_new(ours: &Record, theirs: &Record) -> bool {
    Field::all().all(|field| {
        let separator = if field.is_codes() { ' ' } else { '\n' };
        let known: BTreeSet<String> = ours.get(field).split(separator).map(fold).collect();
        theirs
            .get(field)
            .split(separator)
            .filter(|value| !value.trim().is_empty())
            .all(|value| known.contains(&fold(value)))
    })
}

/// Remembers what others call the work. These are only hints until someone confirms them.
async fn links(
    conn: &mut AsyncPgConnection,
    work: &str,
    certain: &[&lookup::Proposal],
) -> Result<(), AppError> {
    let mut new = false;
    for proposal in certain {
        for link in &proposal.record.links {
            let external_id = match link.provider.as_str() {
                "openlibrary" if link.kind == "work" => {
                    format!("https://openlibrary.org/works/{}", link.id)
                }
                "openlibrary" => continue,
                "gutenberg" => link.id.clone(),
                _ => mapping::normalize_authority(&link.id),
            };
            new |= candidate_link(
                conn,
                work,
                &link.provider,
                &link.kind,
                &external_id,
                proposal.source_record,
            )
            .await?;
        }
    }
    if new {
        // It may be what was missing to find a file.
        let job = crate::jobs::New::of("acquire", json!({ "work": work }))
            .once(format!("acquire:{work}"));
        crate::jobs::enqueue(conn, &job).await?;
    }
    Ok(())
}

async fn candidate_link(
    conn: &mut AsyncPgConnection,
    work: &str,
    provider: &str,
    kind: &str,
    external_id: &str,
    source: Option<Uuid>,
) -> Result<bool, AppError> {
    let added = sql("INSERT INTO identity_links (provider, kind, external_id, entity_id, status, source_record_id)
        VALUES ($1, $2, $3, $4, 'candidate', $5) ON CONFLICT DO NOTHING")
        .bind(provider)
        .bind(kind)
        .bind(external_id)
        .bind(work)
        .bind(source)
        .run(conn)
        .await?;
    Ok(added > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_compared_without_typography() {
        for (one, other) in [
            ("Pride & Prejudice", "pride prejudice"),
            ("Les Misérables", "LES MISERABLES"),
            (
                "Alice’s Adventures: in Wonderland!",
                "Alice's adventures in Wonderland",
            ),
            ("  a — b ", "a b"),
        ] {
            assert_eq!(fold(one), fold(other));
        }
        assert_ne!(fold("Война и мир"), "");
        assert_ne!(fold("Emma 1"), fold("Emma 2"));
    }

    fn record(values: &[(Field, &str)]) -> Record {
        let mut record = Record::default();
        for (field, value) in values {
            record.set(*field, value).unwrap();
        }
        record
    }

    #[test]
    fn only_gaps_that_sources_agree_on_are_filled() {
        let ours = record(&[(Field::Title, "Emma"), (Field::Place, "Paris")]);
        let one = record(&[
            (Field::Publisher, "Penguin Books"),
            (Field::Place, "London"),
            (Field::Published, "2003"),
            (Field::Extent, "512 pages"),
            (Field::Languages, "eng"),
        ]);
        let other = record(&[
            (Field::Publisher, "PENGUIN BOOKS"),
            (Field::Place, "London"),
            (Field::Published, "2004"),
            (Field::Languages, "eng"),
        ]);
        let answers = [("lc".to_owned(), one), ("openlibrary".to_owned(), other)];
        let result = agreed(&ours, &answers, &BTreeSet::new());
        assert_eq!(result.publisher, "Penguin Books");
        assert_eq!(result.languages, ["eng"]);
        assert_eq!(result.place, "Paris");
        // They disagree, or only one of them knows.
        assert_eq!(
            (result.published.as_str(), result.extent.as_str()),
            ("", "")
        );
        let locked = BTreeSet::from(["publisher".to_owned()]);
        assert_eq!(agreed(&ours, &answers, &locked).publisher, "");
        // One source that says it twice isn't two sources.
        let twice = [answers[0].clone(), answers[0].clone()];
        assert_eq!(agreed(&ours, &twice, &BTreeSet::new()), ours);
    }

    #[test]
    fn numbers_come_before_titles() {
        let mut ours = record(&[
            (Field::Title, "Emma"),
            (Field::Contributors, "Austen, Jane | aut"),
        ]);
        assert!(
            matches!(question(&ours), Some(Query::Title { creator, .. }) if creator == "Austen, Jane")
        );
        ours.set(Field::Identifiers, "lccn 2003269460\nisbn 9780141439587")
            .unwrap();
        assert_eq!(
            question(&ours),
            Some(Query::Isbn("9780141439587".to_owned()))
        );
        assert_eq!(question(&Record::default()), None);
    }
}
