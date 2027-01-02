//! Copies, shelves, stocktakes and lists of copies.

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
        mapping::{self, NewWork},
    },
    graph::{self, Author, ChangeSet, State},
    inventory::{
        barcode,
        batch::{self, Batch},
        copies::{self, Action, Copy, Desk, NewCopy},
        locations::{self, Location, Values},
        stocktake::{self, Finding},
    },
    rdf::{bf, triple},
    sql::sql,
};
use common::{librarian, origin, test_pool};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use oxrdf::{Graph, NamedNode, Term};
use url::Url;

struct Library {
    origin: Url,
    author: Author,
    instance: String,
}

impl Library {
    async fn new(conn: &mut AsyncPgConnection) -> Self {
        let (origin, author) = (origin(), librarian(conn).await);
        let mut record = Record::default();
        record.set(Field::Title, "Emma").unwrap();
        let mut change = ChangeSet::new("add");
        let new = NewWork {
            record: &record,
            state: State::Published,
            digital: false,
            original: None,
            work: None,
        };
        let (_, instance) = mapping::create(conn, &origin, &mut change, new)
            .await
            .unwrap();
        graph::commit(conn, &origin, author, &change).await.unwrap();
        Self {
            origin,
            author,
            instance,
        }
    }

    fn desk<'a>(&'a self, conn: &'a mut AsyncPgConnection) -> Desk<'a> {
        Desk {
            conn,
            origin: &self.origin,
            author: self.author,
            library: "Test Library",
            key: None,
        }
    }

    async fn place(
        &self,
        conn: &mut AsyncPgConnection,
        parent: Option<&Location>,
        name: &str,
        code: &str,
    ) -> Location {
        let values = Values {
            name: Some(name.to_owned()),
            code: Some(code.to_owned()),
            parent_id: parent.map(|parent| parent.id.clone()),
            ..Values::default()
        };
        locations::create(conn, &self.origin, self.author, values)
            .await
            .unwrap()
    }

    async fn add(
        &self,
        conn: &mut AsyncPgConnection,
        barcode: &str,
        location: &str,
    ) -> Result<Copy, AppError> {
        let new = NewCopy {
            instance: self.instance.clone(),
            barcode: barcode.to_owned(),
            location: location.to_owned(),
            ..NewCopy::default()
        };
        conn.transaction(async |conn| copies::add(&mut self.desk(conn), &new).await)
            .await
    }

    async fn act(
        &self,
        conn: &mut AsyncPgConnection,
        copy: &Copy,
        action: Action,
        to: &str,
    ) -> Result<Copy, AppError> {
        conn.transaction(async |conn| {
            copies::act(
                &mut self.desk(conn),
                &copy.id,
                copy.version,
                action,
                to,
                "because",
            )
            .await
        })
        .await
    }
}

async fn movements(conn: &mut AsyncPgConnection, copy: &str) -> Vec<String> {
    let all = copies::history(conn, copy).await.unwrap();
    all.into_iter()
        .rev()
        .map(|movement| movement.action)
        .collect()
}

async fn described(conn: &mut AsyncPgConnection, id: &str) -> Graph {
    let stored = graph::load(conn, &[id.to_owned()]).await.unwrap();
    stored.iter().map(graph::Stored::triple).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn copies_have_their_own_labels() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let library = Library::new(conn).await;
    let shelf = library.place(conn, None, "Shelf 7", "S7").await;

    let copy = library
        .add(conn, " 000042\n", &shelf.scan_code)
        .await
        .unwrap();
    assert_eq!(
        (copy.barcode.as_str(), copy.state.as_str()),
        ("000042", "shelved")
    );
    // Without a place, it waits at the intake, and without a label it gets one.
    let other = library.add(conn, "", "").await.unwrap();
    assert_eq!(
        (other.location.as_str(), other.state.as_str()),
        ("Intake", "intake")
    );
    assert!(other.barcode.starts_with("LIB"));
    for used in ["000042", &shelf.scan_code, "9780141439587"] {
        assert!(
            matches!(
                library.add(conn, used, "").await,
                Err(AppError::Invalid { .. })
            ),
            "{used}"
        );
    }

    let desk = &mut library.desk(conn);
    let replaced = copies::replace_barcode(desk, &copy.id, copy.version, "000043", "Torn")
        .await
        .unwrap();
    assert_eq!(replaced.barcode, "000043");
    assert!(copies::by_barcode(conn, "000042").await.unwrap().is_none());
    let Err(AppError::Invalid { fields, .. }) = library.add(conn, "000042", "").await else {
        panic!("the old label was used")
    };
    assert!(fields[0].message.contains("replaced before"), "{fields:?}");
    assert_eq!(
        copies::old_barcodes(conn, &copy.id).await.unwrap(),
        [("000042".to_owned(), "Torn".to_owned())]
    );
    let description = described(conn, &copy.id).await;
    let texts: Vec<String> = description
        .iter()
        .map(|triple| triple.object.to_string())
        .collect();
    assert!(
        texts.contains(&"\"000043\"".to_owned()) && !texts.contains(&"\"000042\"".to_owned()),
        "{texts:?}"
    );
    common::holdings_are_right(&mut pool.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn shelves_form_a_tree() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let library = Library::new(conn).await;
    let main = library.place(conn, None, "Main", "M").await;
    let maps = library.place(conn, Some(&main), "Maps", "MAPS").await;
    let shelf = library.place(conn, Some(&maps), "Shelf 7", "7").await;
    assert_eq!(shelf.path, "Main / Maps / Shelf 7");
    let copy = library.add(conn, "1", &shelf.id).await.unwrap();
    let revision = graph::get(conn, &copy.id).await.unwrap().revision;

    let update = async |conn: &mut AsyncPgConnection, place: &Location, values: Values| {
        conn.transaction(async |conn| {
            locations::update(
                conn,
                &library.origin,
                library.author,
                &place.id,
                place.version,
                values,
            )
            .await
        })
        .await
    };
    let inside = Values {
        parent_id: Some(shelf.id.clone()),
        ..Values::default()
    };
    assert!(matches!(
        update(conn, &main, inside).await,
        Err(AppError::Invalid { .. })
    ));
    let retired = Values {
        active: Some(false),
        ..Values::default()
    };
    assert!(matches!(
        update(conn, &shelf, retired).await,
        Err(AppError::Conflict(_))
    ));
    let duplicate = Values {
        name: Some("Other".to_owned()),
        code: Some("MAPS".to_owned()),
        parent_id: Some(main.id.clone()),
        ..Values::default()
    };
    let duplicate = conn
        .transaction(async |conn| {
            locations::create(conn, &library.origin, library.author, duplicate).await
        })
        .await;
    assert!(matches!(duplicate, Err(AppError::Invalid { .. })));

    let renamed = Values {
        name: Some("Atlases".to_owned()),
        ..Values::default()
    };
    update(conn, &maps, renamed).await.unwrap();
    assert_eq!(
        copies::get(conn, &copy.id).await.unwrap().location,
        "Main / Atlases / Shelf 7"
    );
    assert_eq!(
        graph::get(conn, &copy.id).await.unwrap().revision,
        revision,
        "the copy itself didn't change"
    );
    let labels: Vec<String> = described(conn, &shelf.id)
        .await
        .iter()
        .map(|t| t.object.to_string())
        .collect();
    assert!(
        labels.contains(&"\"Main / Atlases / Shelf 7\"".to_owned()),
        "{labels:?}"
    );
    let paths: Vec<(usize, String)> = locations::tree(conn)
        .await
        .unwrap()
        .into_iter()
        .map(|l| (l.depth, l.name))
        .collect();
    assert_eq!(
        paths,
        [
            (0, "Main".to_owned()),
            (1, "Atlases".to_owned()),
            (2, "Shelf 7".to_owned())
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn every_change_is_recorded_once() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let library = Library::new(conn).await;
    let (a, b) = (
        library.place(conn, None, "A", "A").await,
        library.place(conn, None, "B", "B").await,
    );
    let copy = library.add(conn, "1", &a.scan_code).await.unwrap();
    let other = library.add(conn, "2", &a.scan_code).await.unwrap();

    let missing = library.act(conn, &copy, Action::Missing, "").await.unwrap();
    assert_eq!(
        (missing.state.as_str(), missing.location.as_str()),
        ("missing", "A")
    );
    assert!(matches!(
        library.act(conn, &copy, Action::Withdraw, "").await,
        Err(AppError::Stale(_))
    ));
    assert!(matches!(
        library.act(conn, &missing, Action::Restore, "").await,
        Err(AppError::Conflict(_))
    ));

    // Scanning it on another shelf finds it. The second copy changed since the preview.
    let codes = ["1", "2", "1", "nope"].map(str::to_owned);
    let preview = copies::preview_move(conn, &b, &codes).await.unwrap();
    let problems: Vec<bool> = preview.iter().map(|row| !row.problem.is_empty()).collect();
    assert_eq!(problems, [false, false, true, true]);
    library.act(conn, &other, Action::Repair, "").await.unwrap();
    let chosen = [
        (missing.id.clone(), missing.version),
        (other.id.clone(), other.version),
    ];
    for _ in 0..2 {
        let mut desk = library.desk(conn);
        desk.key = Some("same request".to_owned());
        let results = copies::move_all(&mut desk, &b.scan_code, &chosen, "")
            .await
            .unwrap();
        assert!(
            results[0].problem.is_empty() && !results[1].problem.is_empty(),
            "{results:?}"
        );
    }
    assert_eq!(movements(conn, &copy.id).await, ["add", "missing", "find"]);
    let moved = copies::get(conn, &copy.id).await.unwrap();
    assert_eq!(
        (moved.state.as_str(), moved.location.as_str()),
        ("shelved", "B")
    );
    let node = |id: &str| NamedNode::new_unchecked(graph::entity_iri(&library.origin, id));
    let link = triple(node(&copy.id), bf("sublocation"), node(&b.id));
    assert!(described(conn, &copy.id).await.contains(&link));

    let withdrawn = library
        .act(conn, &moved, Action::Withdraw, "")
        .await
        .unwrap();
    assert_eq!(
        graph::get(conn, &copy.id).await.unwrap().state,
        State::Retired
    );
    for id in [&other.id, &library.instance, &copy.work_id] {
        assert_eq!(graph::get(conn, id).await.unwrap().state, State::Published);
    }
    assert!(
        library
            .act(conn, &withdrawn, Action::Reinstate, "")
            .await
            .is_err(),
        "it needs a place"
    );
    library
        .act(conn, &withdrawn, Action::Reinstate, &a.scan_code)
        .await
        .unwrap();
    assert_eq!(
        graph::get(conn, &copy.id).await.unwrap().state,
        State::Published
    );
    common::holdings_are_right(&mut pool.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stocktakes_change_only_what_was_confirmed() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let library = Library::new(conn).await;
    let room = library.place(conn, None, "Room", "R").await;
    let (a, b) = (
        library.place(conn, Some(&room), "A", "A").await,
        library.place(conn, Some(&room), "B", "B").await,
    );
    let elsewhere = library.place(conn, None, "Elsewhere", "E").await;
    let mut all = Vec::new();
    for (code, place) in [
        ("001", &a),
        ("002", &a),
        ("003", &a),
        ("004", &a),
        ("005", &elsewhere),
        ("006", &b),
    ] {
        all.push(library.add(conn, code, &place.id).await.unwrap());
    }
    let id = stocktake::open(&mut library.desk(conn), &room.scan_code)
        .await
        .unwrap()
        .id;
    let desk = &mut library.desk(conn);
    let shelf = stocktake::scan(desk, id, &a.scan_code, "")
        .await
        .unwrap()
        .shelf
        .unwrap();
    for code in ["005", "001", "001", "999", "006", "004"] {
        stocktake::scan(desk, id, code, &shelf).await.unwrap();
    }
    assert!(
        stocktake::scan(desk, id, &elsewhere.scan_code, "")
            .await
            .is_err()
    );
    library
        .act(conn, &all[3], Action::Move, &elsewhere.id)
        .await
        .unwrap();

    let report = stocktake::compare(conn, id).await.unwrap();
    let found: Vec<(Finding, &str)> = report
        .rows
        .iter()
        .map(|row| (row.finding, row.barcode.as_str()))
        .collect();
    for expected in [
        (Finding::Match, "001"),
        (Finding::Duplicate, "001"),
        (Finding::Unknown, "999"),
        (Finding::Unexpected, "005"),
        (Finding::Unexpected, "006"),
        (Finding::Absent, "002"),
        (Finding::Absent, "003"),
        (Finding::Moved, "004"),
    ] {
        assert!(found.contains(&expected), "{expected:?} in {found:?}");
    }
    assert_eq!(found.len(), 8);
    for (copy, state) in all.iter().zip(["shelved"; 6]) {
        assert_eq!(
            copies::get(conn, &copy.id).await.unwrap().state,
            state,
            "nothing changes on its own"
        );
    }

    // 002 is confirmed, 003 isn't, and 004 was moved by someone else in the meantime.
    let confirmed = [&all[1], &all[3], &all[4]].map(|copy| (copy.id.clone(), copy.version));
    let closed = stocktake::close(&mut library.desk(conn), id, &confirmed)
        .await
        .unwrap();
    let state = async |conn: &mut AsyncPgConnection, index: usize| {
        let copy = copies::get(conn, &all[index].id).await.unwrap();
        (copy.state, copy.location)
    };
    assert_eq!(
        state(conn, 1).await,
        ("missing".to_owned(), "Room / A".to_owned())
    );
    assert_eq!(
        state(conn, 2).await,
        ("shelved".to_owned(), "Room / A".to_owned())
    );
    assert_eq!(
        state(conn, 3).await,
        ("shelved".to_owned(), "Elsewhere".to_owned())
    );
    assert_eq!(
        state(conn, 4).await,
        ("shelved".to_owned(), "Room / A".to_owned())
    );
    let report = closed.report.unwrap();
    assert!(
        report
            .rows
            .iter()
            .any(|row| row.outcome.contains("Marked as missing"))
    );
    assert!(
        stocktake::close(&mut library.desk(conn), id, &[])
            .await
            .is_err()
    );

    // Scanning the room without its shelves is enough to see that everything is there.
    let id = stocktake::open(&mut library.desk(conn), &room.scan_code)
        .await
        .unwrap()
        .id;
    for code in ["003", "006"] {
        stocktake::scan(&mut library.desk(conn), id, code, "")
            .await
            .unwrap();
    }
    let report = stocktake::compare(conn, id).await.unwrap();
    assert_eq!(report.of(&Finding::Match).len(), 2);
    stocktake::abandon(conn, id).await.unwrap();
    assert_eq!(state(conn, 0).await.0, "shelved");
    common::holdings_are_right(&mut pool.get().await.unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_are_checked_first() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let library = Library::new(conn).await;
    let shelf = library.place(conn, None, "Shelf", "S").await;
    let iri = graph::entity_iri(&library.origin, &library.instance);
    let file = format!(
        "instance,barcode,location,shelf_mark,condition,status\r\n\
        {iri},000042,{code},'=PR 1,,shelved\r\n{iri},000042,{code},,,\r\n{iri},7,NOWHERE,,,\r\nhttp://x/id/i123,8,,,,\r\n",
        code = shelf.scan_code
    );
    let id = batch::stage(conn, Batch::Copies, file.as_bytes(), library.author.user)
        .await
        .unwrap();
    let preview: serde_json::Value = sql("SELECT preview FROM staged_imports WHERE id = $1")
        .bind(id)
        .value(conn)
        .await
        .unwrap()
        .unwrap();
    let preview: batch::Preview = serde_json::from_value(preview).unwrap();
    let wrong: Vec<u64> = preview
        .lines
        .iter()
        .filter(|line| !line.problem.is_empty())
        .map(|line| line.line)
        .collect();
    assert_eq!((preview.valid(), wrong), (1, vec![3, 4, 5]));
    assert!(copies::by_barcode(conn, "000042").await.unwrap().is_none());

    let done = batch::commit(&mut library.desk(conn), Batch::Copies, preview)
        .await
        .unwrap();
    let copy = copies::by_barcode(conn, "000042").await.unwrap().unwrap();
    assert_eq!(copy.shelf_mark, "=PR 1");
    let results = String::from_utf8(batch::results(Batch::Copies, &done).unwrap()).unwrap();
    assert!(
        results.lines().nth(1).unwrap().contains("'=PR 1"),
        "{results}"
    );
    assert_eq!(results.lines().count(), 5);

    // What was exported can be changed and read again, with the zeros.
    let exported = String::from_utf8(batch::export(conn).await.unwrap()).unwrap();
    assert!(exported.contains(",000042,"), "{exported}");
    let moves = exported.replace(",shelved,", ",missing,");
    let id = batch::stage(conn, Batch::Moves, moves.as_bytes(), None)
        .await
        .unwrap();
    let preview: serde_json::Value = sql("SELECT preview FROM staged_imports WHERE id = $1")
        .bind(id)
        .value(conn)
        .await
        .unwrap()
        .unwrap();
    batch::commit(
        &mut library.desk(conn),
        Batch::Moves,
        serde_json::from_value(preview).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        copies::by_barcode(conn, "000042")
            .await
            .unwrap()
            .unwrap()
            .state,
        "missing"
    );
    assert!(
        batch::stage(conn, Batch::Moves, b"barcode\n1\n", None)
            .await
            .is_err()
    );
    assert!(
        batch::stage(conn, Batch::Moves, b"barcode,location\n\xff,1\n", None)
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn descriptions_cannot_contradict_the_inventory() {
    let pool = test_pool().await;
    let conn = &mut pool.get().await.unwrap();
    let library = Library::new(conn).await;
    let shelf = library.place(conn, None, "Shelf", "S").await;
    let copy = library.add(conn, "1", &shelf.id).await.unwrap();
    let ids = [copy.id.clone(), shelf.id.clone()];
    copies::unchanged(conn, &library.origin, &ids)
        .await
        .unwrap();
    let barcode = graph::load(conn, &ids)
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.quad.object == Term::from(oxrdf::Literal::new_simple_literal("1")))
        .unwrap();
    let mut change = ChangeSet::new("edit");
    change.remove.insert(barcode.id);
    let mut wrong = barcode.triple();
    wrong.object = oxrdf::Literal::new_simple_literal("2").into();
    change.state(&copy.id, [wrong]);
    graph::commit(conn, &library.origin, library.author, &change)
        .await
        .unwrap();
    assert!(
        copies::unchanged(conn, &library.origin, &ids)
            .await
            .is_err()
    );
    assert!(barcode::bars("1").is_some());
    common::holdings_are_right(&mut pool.get().await.unwrap()).await;
}
