//! Descriptions: saving, editing, merging, undoing and finding them.

#![cfg(test)]
#![allow(
    clippy::large_futures,
    clippy::string_slice,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::as_conversions,
    clippy::format_push_string,
    clippy::format_collect,
    clippy::items_after_statements,
    reason = "these only matter outside tests"
)]

mod common;

use app::{
    AppError,
    catalogue::{
        Field, Record,
        mapping::{self, Description, Editor, NewWork},
        search::{self, Filter, Query, Scope},
    },
    graph::{self, Author, ChangeSet, Committed, Kind, State, revise},
    rdf::{self, bf, io},
    sql::sql,
};
use common::{add_user, librarian, origin, test_pool};
use diesel_async::AsyncPgConnection;
use oxrdf::{NamedNode, Triple};

fn record(fields: &[(Field, &str)]) -> Record {
    let mut record = Record::default();
    for (field, text) in fields {
        record.set(*field, text).unwrap();
    }
    record
}

fn emma() -> Record {
    record(&[
        (Field::Title, "Emma"),
        (Field::TitleLanguage, "en"),
        (
            Field::Contributors,
            "Austen, Jane | aut | http://id.loc.gov/authorities/names/n79032879 | | 1775-1817\nStafford, Fiona J. | edt",
        ),
        (Field::Languages, "eng"),
        (Field::Contents, "txt"),
        (
            Field::Subjects,
            "Matchmaking | lcsh | http://id.loc.gov/authorities/subjects/sh1\nLove stories | gsafd |  | genre",
        ),
        (Field::Classifications, "lcc | PR4034 | .E5 2003"),
        (Field::Publisher, "Penguin"),
        (Field::Place, "London"),
        (Field::Published, "2003"),
        (Field::Extent, "474 pages"),
        (Field::Carriers, "nc"),
        (Field::Series, "Penguin classics | 12"),
        (Field::Identifiers, "isbn 9780141439587 | paperback"),
    ])
}

async fn add(
    conn: &mut AsyncPgConnection,
    author: Author,
    record: &Record,
    state: State,
) -> (String, String, Committed) {
    let mut change = ChangeSet::new("add");
    let new = NewWork {
        record,
        state,
        digital: false,
        original: None,
        work: None,
    };
    let (work, instance) = mapping::create(conn, &origin(), &mut change, new)
        .await
        .unwrap();
    let committed = graph::commit(conn, &origin(), author, &change)
        .await
        .unwrap();
    (work, instance, committed)
}

async fn edit(
    conn: &mut AsyncPgConnection,
    author: Author,
    work: &str,
    instance: &str,
    wanted: &Record,
) -> Result<Committed, AppError> {
    let description = Description::load(conn, &origin(), work, Some(instance)).await?;
    let mut change = ChangeSet::new("edit");
    let origin = origin();
    let fields: Vec<_> = Field::all().collect();
    Editor::start(conn, &origin, &mut change)
        .await?
        .edit(&description, wanted, &fields)
        .await?;
    graph::commit(conn, &origin, author, &change).await
}

async fn load(conn: &mut AsyncPgConnection, work: &str, instance: &str) -> Record {
    let description = Description::load(conn, &origin(), work, Some(instance))
        .await
        .unwrap();
    let mut record = description.record();
    for contributor in record
        .contributors
        .iter_mut()
        .chain(&mut record.edition_contributors)
    {
        contributor.display_name.clear();
    }
    record
}

const MEMBER: Scope = Scope {
    librarian: false,
    digital: false,
    size: 30,
    facets: true,
};

async fn find(conn: &mut AsyncPgConnection, query: &str) -> Vec<String> {
    let page = search::search(conn, &Query::parse(query), MEMBER)
        .await
        .unwrap();
    page.hits.into_iter().map(|hit| hit.work_id).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn forms_survive_being_saved() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    let (other, ..) = add(
        conn,
        author,
        &record(&[(Field::Title, "Another")]),
        State::Published,
    )
    .await;
    let mut full = emma();
    for (field, text) in [
        (Field::Subtitle, "a novel"),
        (Field::PartNumber, "Volume 1"),
        (Field::PartName, "Highbury"),
        (Field::VariantTitles, "Emma Woodhouse\nE."),
        (Field::Hub, "Emma (1815)"),
        (Field::Summary, "A comedy."),
        (Field::Contents, "txt sti"),
        (Field::Languages, "eng fre"),
        (Field::EditionTitle, "Emma & Co."),
        (Field::EditionSubtitle, "the novel"),
        (
            Field::EditionContributors,
            "Penguin Books | pbl |  | organization",
        ),
        (
            Field::Responsibility,
            "Jane Austen ; edited by Fiona Stafford.",
        ),
        (Field::Edition, "New ed."),
        (Field::Copyright, "2002"),
        (
            Field::Provisions,
            "publication | New York | Penguin\ndistribution |  | A Distributor | 2004",
        ),
        (
            Field::Identifiers,
            "isbn 9780141439587 | paperback\nisbn 0-00 | e-book | invalid\nlccn 2003269460\noclc 51898424\nissn 0317-8471\ndoi 10.1000/182\nopenlibrary OL37076991M",
        ),
        (
            Field::Classifications,
            "lcc | PR4034 | .E5 2003\nddc | 823.7\nbisacsh | FIC",
        ),
        (
            Field::Subjects,
            "Matchmaking | lcsh\nLove stories | gsafd |  | genre\nEngland | lcsh |  | place\n1800-1899 | fast |  | time\nA Family | lcsh |  | family\nFavourites",
        ),
    ] {
        full.set(field, text).unwrap();
    }
    full.set(
        Field::Relations,
        &format!("translationOf | A lost book\npartOf | Another | {other}"),
    )
    .unwrap();
    let (work, instance, _) = add(conn, author, &full, State::Published).await;
    let saved = load(conn, &work, &instance).await;
    for field in Field::all() {
        assert_eq!(saved.get(field), full.get(field), "{field:?}");
    }
    // Nothing changes when nothing was edited.
    let description = Description::load(conn, &origin(), &work, Some(&instance))
        .await
        .unwrap();
    let mut change = ChangeSet::new("edit");
    let origin = origin();
    let fields: Vec<_> = Field::all().collect();
    let mut editor = Editor::start(conn, &origin, &mut change).await.unwrap();
    editor.edit(&description, &saved, &fields).await.unwrap();
    assert!(change.is_empty(), "{change:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn editing_a_form_only_changes_what_was_edited() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    let (work, instance, first) = add(conn, author, &emma(), State::Published).await;
    let node = graph::get(conn, &work).await.unwrap().node();
    // Something that no form has.
    let mut change = ChangeSet::new("add");
    let unknown = NamedNode::new_unchecked("https://example.org/unknown#note");
    change.state(
        &work,
        [Triple::new(
            node.clone(),
            unknown.clone(),
            rdf::text("x", ""),
        )],
    );
    change.expected.insert(work.clone(), first.revision);
    graph::commit(conn, &origin(), author, &change)
        .await
        .unwrap();

    let before = graph::load(conn, &[work.clone(), instance.clone()])
        .await
        .unwrap();
    let mut wanted = load(conn, &work, &instance).await;
    wanted.set(Field::Title, "Emma!").unwrap();
    wanted.set(Field::Published, "2004").unwrap();
    wanted.set(Field::Languages, "fre eng").unwrap();
    wanted.set(Field::Contents, "spw").unwrap();
    let committed = edit(conn, author, &work, &instance, &wanted).await.unwrap();
    assert_eq!(load(conn, &work, &instance).await, wanted);

    let after = graph::load(conn, &[work.clone(), instance.clone()])
        .await
        .unwrap();
    let gone: Vec<_> = before
        .iter()
        .filter(|old| !after.iter().any(|new| new.quad == old.quad))
        .collect();
    // Both titles, the date, the content type and its class
    let mut predicates: Vec<_> = gone
        .iter()
        .map(|s| rdf::curie(s.quad.predicate.as_str()))
        .collect();
    predicates.sort();
    assert_eq!(
        predicates,
        [
            "bf:content",
            "bf:date",
            "bf:mainTitle",
            "bf:mainTitle",
            "rdf:type"
        ]
    );
    assert!(after.iter().any(|stored| stored.quad.predicate == unknown));

    // Undoing it restores exactly what was there.
    let undone = revise::undo(conn, &origin(), author, committed.revision, "oops")
        .await
        .unwrap();
    let restored = graph::load(conn, &[work.clone(), instance.clone()])
        .await
        .unwrap();
    let digest =
        |all: &[graph::Stored]| io::digest(&all.iter().map(|s| s.quad.clone()).collect::<Vec<_>>());
    assert_eq!(digest(&restored), digest(&before));
    assert_eq!(load(conn, &work, &instance).await, emma());
    let history = revise::history(conn, &work).await.unwrap();
    assert_eq!(history.len(), 4);
    assert_eq!(
        (history[0].id, history[0].undoes),
        (undone.revision, Some(committed.revision))
    );
    // What was undone can't be undone twice.
    let again = revise::undo(conn, &origin(), author, committed.revision, "").await;
    assert!(matches!(again, Err(AppError::Conflict(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn stale_changes_are_refused() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    let (work, _, first) = add(conn, author, &emma(), State::Published).await;
    let node = graph::get(conn, &work).await.unwrap().node();
    let change = |text: &str| {
        let mut change = ChangeSet::new("edit");
        change.state(
            &work,
            [Triple::new(node.clone(), rdf::label(), rdf::text(text, ""))],
        );
        change.expected.insert(work.clone(), first.revision);
        change
    };
    graph::commit(conn, &origin(), author, &change("one"))
        .await
        .unwrap();
    let error = graph::commit(conn, &origin(), author, &change("two"))
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Stale(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn incomplete_descriptions_stay_drafts() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    let mut change = ChangeSet::new("add");
    let work = change.entity(Kind::Work, State::Draft, None);
    let node = NamedNode::new_unchecked(graph::entity_iri(&origin(), &work));
    change.state(&work, [Triple::new(node, rdf::rdf_type(), bf("Work"))]);
    graph::commit(conn, &origin(), author, &change)
        .await
        .unwrap();
    assert!(find(conn, "").await.is_empty());

    let mut publish = ChangeSet::new("publish");
    publish.states.insert(work.clone(), State::Published);
    let error = graph::commit(conn, &origin(), author, &publish)
        .await
        .unwrap_err();
    let AppError::Invalid { fields, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(fields[0].path, "bf:title / (bf:mainTitle | rdfs:label)");
}

#[tokio::test(flavor = "multi_thread")]
async fn names_are_shared_and_kept_apart_by_their_authority() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    add(conn, author, &emma(), State::Published).await;
    let by = |contributor: &str| {
        record(&[
            (Field::Title, "Persuasion"),
            (Field::Contributors, contributor),
        ])
    };
    // The same heading without an address, and the same address in another form
    add(
        conn,
        author,
        &by("Austen, Jane |  |  |  | 1775-1817"),
        State::Published,
    )
    .await;
    add(
        conn,
        author,
        &by("Austen, J. | | https://id.loc.gov/rwo/agents/n79032879"),
        State::Published,
    )
    .await;
    let count = "SELECT count(*) FROM entities WHERE kind = 'agent'";
    assert_eq!(sql(count).value::<i64>(conn).await.unwrap(), Some(2));
    // Another person with the same name
    add(
        conn,
        author,
        &by("Austen, Jane | | http://id.loc.gov/authorities/names/n1 | | 1775-1817"),
        State::Published,
    )
    .await;
    assert_eq!(sql(count).value::<i64>(conn).await.unwrap(), Some(3));
}

#[tokio::test(flavor = "multi_thread")]
async fn descriptions_from_the_library_of_congress_are_kept() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    let mut statements = Vec::new();
    for file in [
        &include_bytes!("data/rdf/lc-work.rdf")[..],
        include_bytes!("data/rdf/lc-instance.rdf"),
    ] {
        for quad in io::parse(file, io::Format::RdfXml, "").unwrap() {
            let id = -1 - i64::try_from(statements.len()).unwrap();
            statements.push(graph::Stored {
                id,
                owner: None,
                quad,
            });
        }
    }
    let node = |kind: &str| {
        NamedNode::new_unchecked(format!("http://id.loc.gov/resources/{kind}/13183926"))
    };
    // The two files repeat each other's descriptions. What they say about the other counts once.
    let foreign = Description::new(node("works"), Some(node("instances")), statements);
    let record = foreign.record();
    assert_eq!(record.title, "Emma");
    assert_eq!(record.contributors[0].name, "Austen, Jane");
    assert_eq!(record.contributors[0].dates, "1775-1817");
    assert_eq!(
        record.contributors[0].uri,
        "http://id.loc.gov/authorities/names/n79032879"
    );
    assert!(record.contributors[0].primary);
    assert_eq!(
        record.get(Field::Identifiers),
        "lccn 2003269460\nisbn 9780141439587"
    );
    assert_eq!(
        (record.publisher.as_str(), record.published.as_str()),
        ("Penguin Books", "2003")
    );
    assert_eq!(record.get(Field::Languages), "eng");
    assert!(record.get(Field::Subjects).contains(
        "Fathers and daughters | lcsh | http://id.loc.gov/authorities/subjects/sh85047454"
    ));
    assert_eq!(record.get(Field::Series), "Penguin classics");

    let mut change = ChangeSet::new("add");
    let new = NewWork {
        record: &record,
        state: State::Published,
        digital: false,
        original: Some(&foreign),
        work: None,
    };
    let (work, instance) = mapping::create(conn, &origin(), &mut change, new)
        .await
        .unwrap();
    graph::commit(conn, &origin(), author, &change)
        .await
        .unwrap();
    let saved = load(conn, &work, &instance).await;
    for field in Field::all() {
        assert_eq!(saved.get(field), record.get(field), "{field:?}");
    }
    // What no form shows is still there.
    let all = graph::load(conn, &[work.clone(), instance]).await.unwrap();
    for name in [
        "bf:dimensions",
        "bf:geographicCoverage",
        "bf:tableOfContents",
        "bf:adminMetadata",
    ] {
        assert!(
            all.iter()
                .any(|s| rdf::curie(s.quad.predicate.as_str()) == name),
            "{name}"
        );
    }
    assert_eq!(
        find(conn, "q=0141439580").await,
        std::slice::from_ref(&work)
    );
    assert_eq!(find(conn, "q=austen+emm").await, [work]);
}

#[tokio::test(flavor = "multi_thread")]
async fn merging_keeps_links_and_former_addresses() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    let (kept, ..) = add(conn, author, &emma(), State::Published).await;
    let (extra, edition, _) = add(conn, author, &emma(), State::Published).await;
    let mut third = record(&[(Field::Title, "A commentary")]);
    third
        .set(Field::Relations, &format!("references | | {extra}"))
        .unwrap();
    let (commentary, commentary_edition, _) = add(conn, author, &third, State::Published).await;
    sql("INSERT INTO collections (id, name, librarians_only) VALUES ('k1', 'Hidden', true)")
        .run(conn)
        .await
        .unwrap();
    sql("INSERT INTO collection_works VALUES ('k1', $1)")
        .bind(&extra)
        .run(conn)
        .await
        .unwrap();

    let preview = revise::preview_merge(conn, &extra, &kept).await.unwrap();
    assert_eq!(preview.children, std::slice::from_ref(&edition));
    assert_eq!(preview.collections, ["Hidden"]);
    assert_eq!(preview.links, 2);
    revise::merge(
        conn,
        &origin(),
        author,
        &extra,
        &kept,
        [].into(),
        "same book",
    )
    .await
    .unwrap();

    let old = graph::get(conn, &extra).await.unwrap();
    assert_eq!(
        (old.state, old.merged_into.as_deref()),
        (State::Merged, Some(kept.as_str()))
    );
    let parent: Option<String> = sql("SELECT work_id FROM instances WHERE id = $1")
        .bind(&edition)
        .value(conn)
        .await
        .unwrap();
    assert_eq!(parent.as_deref(), Some(kept.as_str()));
    let relations = load(conn, &commentary, &commentary_edition)
        .await
        .get(Field::Relations);
    assert_eq!(relations, format!("references | Emma | {kept}"));
    // A restriction on either one applies to what they became.
    assert_eq!(find(conn, "").await, [commentary]);
    let again = revise::merge(conn, &origin(), author, &kept, &extra, [].into(), "").await;
    assert!(matches!(again, Err(AppError::Conflict(_))), "{again:?}");

    // The edition can have its own work again.
    let title = vec![
        Triple::new(revise::placeholder(), rdf::rdf_type(), bf("Work")),
        Triple::new(
            revise::placeholder(),
            bf("title"),
            oxrdf::BlankNode::new_unchecked("t1"),
        ),
        Triple::new(
            oxrdf::BlankNode::new_unchecked("t1"),
            bf("mainTitle"),
            rdf::text("Emma again", ""),
        ),
    ];
    let (split, _) = revise::split_work(
        conn,
        &origin(),
        author,
        &edition,
        title,
        None,
        "not the same",
    )
    .await
    .unwrap();
    let record = load(conn, &split, &edition).await;
    assert_eq!(
        (record.title.as_str(), record.edition_title.as_str()),
        ("Emma again", "Emma")
    );
    common::holdings_are_right(&mut pool.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn search_finds_and_filters() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    let (emma, ..) = add(conn, author, &emma(), State::Published).await;
    let (peace, ..) = add(
        conn,
        author,
        &record(&[
            (Field::Title, "Война и мир"),
            (Field::TitleLanguage, "ru"),
            (Field::VariantTitles, "War and Peace"),
            (Field::Contributors, "Tolstoy, Leo | aut"),
            (Field::Languages, "rus"),
            (Field::Published, "1869"),
            (Field::Subjects, "Émile's café"),
        ]),
        State::Published,
    )
    .await;
    let (kokoro, ..) = add(
        conn,
        author,
        &record(&[(Field::Title, "吾輩は猫である"), (Field::Languages, "jpn")]),
        State::Published,
    )
    .await;
    add(
        conn,
        author,
        &record(&[(Field::Title, "Secret draft")]),
        State::Draft,
    )
    .await;
    for (query, found) in [
        ("q=emma", vec![&emma]),
        ("q=EMM", vec![&emma]),
        ("q=978-0-14-143958-7", vec![&emma]),
        ("q=jane+austen", vec![&emma]),
        ("q=penguin+classics", vec![&emma]),
        ("q=PR4034", vec![&emma]),
        ("q=война", vec![&peace]),
        ("q=war+peace", vec![&peace]),
        ("q=emile's+cafe", vec![&peace]),
        ("q=猫", vec![&kokoro]),
        ("title=austen", vec![]),
        ("author=austen", vec![&emma]),
        ("q=secret", vec![]),
        ("q=%27%22%26%7C!", vec![]),
        ("language=rus", vec![&peace]),
        ("language=rus&language=eng", vec![&emma, &peace]),
        ("language=rus&material=Text", vec![]),
        ("from=1850&to=1900", vec![&peace]),
        ("available=digital", vec![]),
        ("", vec![&emma, &peace, &kokoro]),
    ] {
        assert_eq!(
            find(conn, query).await,
            found.into_iter().cloned().collect::<Vec<_>>(),
            "{query}"
        );
    }

    let page = search::search(conn, &Query::parse("language=rus"), MEMBER)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let facet = |filter: Filter| {
        let facet = page
            .facets
            .iter()
            .find(|facet| facet.filter == filter)
            .unwrap();
        facet
            .values
            .iter()
            .map(|v| (v.label.as_str(), v.count, v.selected))
            .collect::<Vec<_>>()
    };
    // A facet counts what choosing another of its values would add.
    assert_eq!(
        facet(Filter::Language),
        [
            ("Russian", 1, true),
            ("English", 1, false),
            ("Japanese", 1, false)
        ]
    );
    assert_eq!(facet(Filter::Creator), [("Leo Tolstoy", 1, false)]);

    // Pages
    let mut query = Query::parse("sort=title");
    let small = Scope { size: 1, ..MEMBER };
    let mut seen = Vec::new();
    loop {
        let page = search::search(conn, &query, small).await.unwrap();
        assert_eq!(page.total, 3);
        seen.extend(page.hits.into_iter().map(|hit| hit.work_id));
        let Some(next) = page.next else { break };
        query.cursor = next;
    }
    assert_eq!(seen, [emma, peace, kokoro]);
}

#[tokio::test(flavor = "multi_thread")]
async fn hidden_collections_leak_nothing() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let author = librarian(conn).await;
    let _ = add_user(conn, "member").await;
    let (work, ..) = add(conn, author, &emma(), State::Published).await;
    sql("INSERT INTO collections (id, name, librarians_only) VALUES ('k1', 'Open', false), ('k2', 'Hidden', true)").run(conn).await.unwrap();
    sql("INSERT INTO collection_works VALUES ('k1', $1), ('k2', $1)")
        .bind(&work)
        .run(conn)
        .await
        .unwrap();
    let member = search::search(conn, &Query::parse("q=emma"), MEMBER)
        .await
        .unwrap();
    assert_eq!((member.total, member.facets.len()), (0, 0));
    let scope = Scope {
        librarian: true,
        ..MEMBER
    };
    let staff = search::search(conn, &Query::parse("q=emma"), scope)
        .await
        .unwrap();
    assert_eq!(staff.total, 1);
    assert!(
        staff
            .facets
            .iter()
            .any(|facet| facet.filter == Filter::Collection && facet.values.len() == 2)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn sparql_reads_accepted_descriptions() {
    use app::rdf::query::{self, Answer};
    let pool = test_pool().await;
    let mut conn = pool.get().await.unwrap();
    let author = librarian(&mut conn).await;
    // Enough that properties are read at once
    for i in 0..30 {
        let title = format!("Title {i:02}");
        let contributors = format!("Author {i} | aut\nEditor, A. | edt\nEditor, B. | edt");
        add(
            &mut conn,
            author,
            &record(&[(Field::Title, &title), (Field::Contributors, &contributors)]),
            State::Published,
        )
        .await;
    }
    let ask = async |text: &str| {
        let conn = pool.get().await.unwrap();
        query::run(conn, query::parse(text).unwrap()).await
    };
    let Answer::Table {
        rows, truncated, ..
    } = ask(
        "SELECT ?title ?name { ?w a bf:Work ; bf:title/bf:mainTitle ?title ; bf:contribution ?c .
            ?c bf:role rel:aut ; bf:agent/rdfs:label ?name } ORDER BY ?title",
    )
    .await
    .unwrap()
    else {
        panic!("expected a table");
    };
    assert_eq!((rows.len(), truncated), (30, false));
    assert_eq!(rows[7][0].as_ref().unwrap().to_string(), "\"Title 07\"");
    assert_eq!(rows[7][1].as_ref().unwrap().to_string(), "\"Author 7\"");
    assert!(matches!(
        ask("ASK { ?i bf:instanceOf ?w . ?w a bf:Work }")
            .await
            .unwrap(),
        Answer::Boolean(true)
    ));
    assert!(matches!(
        ask("ASK { ?i bf:instanceOf <http://nowhere.test/> }")
            .await
            .unwrap(),
        Answer::Boolean(false)
    ));
    let Answer::Graph { triples, .. } =
        ask("CONSTRUCT { ?w rdfs:label ?t } { ?w a bf:Work ; bf:title/bf:mainTitle ?t }")
            .await
            .unwrap()
    else {
        panic!("expected a graph");
    };
    assert_eq!(triples.len(), 30);
    let Answer::Table {
        rows, truncated, ..
    } = ask("SELECT * { { ?s ?p ?o } UNION { ?s ?p ?o } }")
        .await
        .unwrap()
    else {
        panic!("expected a table");
    };
    assert_eq!((rows.len(), truncated), (1000, true));
    // Far too much work
    let started = std::time::Instant::now();
    let error = ask("SELECT (COUNT(*) AS ?n) { ?a ?b ?c . ?d ?e ?f . ?g ?h ?i }")
        .await
        .unwrap_err();
    assert!(error.to_string().contains("took longer"), "{error}");
    assert!(started.elapsed().as_secs() < 8);
}
