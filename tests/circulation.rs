//! Tests of lending, returning and holds.

mod common;

use std::num::NonZeroU32;

use app::{
    AppError, AppState,
    catalogue::{Record, store},
    circulation::{self, ItemDetails, Returned},
    schema::{holds, instances, items, loans, users, works},
};
use axum::http::StatusCode;
use diesel::prelude::*;
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
use time::{Date, Duration, macros::date};

use common::{sign_in, test_config, test_state};

const TODAY: Date = date!(2030 - 01 - 01);

fn copy(barcode: &str) -> ItemDetails {
    ItemDetails {
        barcode: barcode.to_owned(),
        call_number: String::new(),
        location: String::new(),
        status: "available".to_owned(),
    }
}

/// Adds an instance with a copy for each barcode.
async fn stock(conn: &mut AsyncPgConnection, state: &AppState, barcodes: &[&str]) -> i64 {
    let record = Record {
        title: "Emma".to_owned(),
        ..Record::default()
    };
    let sources = store::Sources::new();
    let id = store::create(conn, &record, &sources, None).await.unwrap();
    for barcode in barcodes {
        circulation::add_item(conn, &state.config, id, &copy(barcode), TODAY)
            .await
            .unwrap();
    }
    id
}

/// Like a request, which is undone if it fails.
macro_rules! attempt {
    ($conn:expr, $call:ident($($argument:expr),*)) => {
        $conn
            .transaction(async |conn| circulation::$call(conn, $($argument),*).await)
            .await
    };
}

#[track_caller]
fn refused<T: std::fmt::Debug>(result: Result<T, AppError>, message: &str) {
    match result {
        Err(AppError::Conflict(text) | AppError::Validation(text)) => {
            assert!(text.contains(message), "{text}");
        }
        other => panic!("expected {message:?}, got {other:?}"),
    }
}

/// Filters by member, because other tests can commit loans.
async fn loan_of(conn: &mut AsyncPgConnection, user_id: i64) -> i64 {
    loans::table
        .filter(loans::user_id.eq(user_id))
        .select(loans::id)
        .first(conn)
        .await
        .unwrap()
}

/// Pairs of a member and the copy set aside for them.
async fn queue(conn: &mut AsyncPgConnection) -> Vec<(i64, Option<String>)> {
    holds::table
        .left_join(items::table)
        .order(holds::id)
        .select((holds::user_id, items::barcode.nullable()))
        .load(conn)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn copies_are_lent_renewed_and_returned() {
    let state = test_state(test_config()).await;
    let ada = sign_in(&state, "ada", false).await.id;
    let bob = sign_in(&state, "bob", false).await.id;
    let config = &state.config;
    let conn = &mut *state.db.get().await.unwrap();
    stock(conn, &state, &["1"]).await;

    refused(
        attempt!(conn, lend(config, "9", ada, TODAY)),
        "No copy has this barcode",
    );
    refused(
        attempt!(conn, lend(config, "1", 0, TODAY)),
        "Choose a member",
    );
    let due = attempt!(conn, lend(config, "1", ada, TODAY)).unwrap();
    assert_eq!(due, date!(2030 - 01 - 22));
    refused(
        attempt!(conn, lend(config, "1", bob, TODAY)),
        "already on loan",
    );

    let loan = loan_of(conn, ada).await;
    let later = TODAY + Duration::days(10);
    assert!(matches!(
        attempt!(conn, renew(config, loan, bob, later)),
        Err(AppError::NotFound)
    ));
    let due = attempt!(conn, renew(config, loan, ada, later)).unwrap();
    assert_eq!(due, date!(2030 - 02 - 01));
    // Renewing early never shortens a loan.
    let due = attempt!(conn, renew(config, loan, ada, TODAY)).unwrap();
    assert_eq!(due, date!(2030 - 02 - 01));
    refused(
        attempt!(conn, renew(config, loan, ada, later)),
        "can't be renewed again",
    );

    let returned = attempt!(conn, give_back(config, "1", later)).unwrap();
    let expected = Returned {
        title: "Emma".to_owned(),
        waiting: None,
    };
    assert_eq!(returned, expected);
    refused(
        attempt!(conn, give_back(config, "1", later)),
        "isn't on loan",
    );
    refused(
        attempt!(conn, renew(config, loan, ada, later)),
        "already ended",
    );
    attempt!(conn, lend(config, "1", bob, later)).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn holds_are_served_in_order() {
    let state = test_state(test_config()).await;
    let ada = sign_in(&state, "ada", false).await.id;
    let bob = sign_in(&state, "bob", false).await.id;
    let cat = sign_in(&state, "cat", false).await.id;
    let config = &state.config;
    let conn = &mut *state.db.get().await.unwrap();
    let emma = stock(conn, &state, &["1"]).await;
    attempt!(conn, lend(config, "1", ada, TODAY)).unwrap();
    refused(
        attempt!(conn, place_hold(config, emma, ada, TODAY)),
        "already have a copy",
    );
    attempt!(conn, place_hold(config, emma, bob, TODAY)).unwrap();
    attempt!(conn, place_hold(config, emma, cat, TODAY)).unwrap();
    // Asking again doesn't change the order.
    attempt!(conn, place_hold(config, emma, bob, TODAY)).unwrap();
    assert_eq!(queue(conn).await, [(bob, None), (cat, None)]);

    let loan = loan_of(conn, ada).await;
    refused(
        attempt!(conn, renew(config, loan, ada, TODAY)),
        "Someone else is waiting",
    );

    let returned = attempt!(conn, give_back(config, "1", TODAY)).unwrap();
    assert_eq!(returned.waiting.as_deref(), Some("bob"));
    refused(
        attempt!(conn, lend(config, "1", ada, TODAY)),
        "set aside for bob",
    );

    // Bob has until the seventh day, then it's Cat's turn.
    let last = TODAY + Duration::days(7);
    circulation::expire_holds(conn, config, last).await.unwrap();
    assert_eq!(
        queue(conn).await,
        [(bob, Some("1".to_owned())), (cat, None)]
    );
    let after = last + Duration::days(1);
    circulation::expire_holds(conn, config, after)
        .await
        .unwrap();
    assert_eq!(queue(conn).await, [(cat, Some("1".to_owned()))]);

    attempt!(conn, lend(config, "1", cat, after)).unwrap();
    assert_eq!(queue(conn).await, []);
}

#[tokio::test(flavor = "multi_thread")]
async fn copies_move_on_when_plans_change() {
    let state = test_state(test_config()).await;
    let ada = sign_in(&state, "ada", false).await.id;
    let bob = sign_in(&state, "bob", false).await.id;
    let config = &state.config;
    let conn = &mut *state.db.get().await.unwrap();
    let emma = stock(conn, &state, &["1"]).await;

    // On the shelf, so it's set aside at once.
    attempt!(conn, place_hold(config, emma, ada, TODAY)).unwrap();
    attempt!(conn, place_hold(config, emma, bob, TODAY)).unwrap();
    assert_eq!(
        queue(conn).await,
        [(ada, Some("1".to_owned())), (bob, None)]
    );
    // A new copy goes to whoever is waiting.
    attempt!(conn, add_item(config, emma, &copy("2"), TODAY)).unwrap();
    assert_eq!(queue(conn).await[1], (bob, Some("2".to_owned())));

    // A copy that goes missing leaves its hold waiting.
    let one: i64 = items::table
        .filter(items::barcode.eq("1"))
        .select(items::id)
        .first(conn)
        .await
        .unwrap();
    let mut missing = copy("1");
    missing.status = "missing".to_owned();
    attempt!(conn, change_item(config, one, &missing, TODAY)).unwrap();
    assert_eq!(queue(conn).await[0], (ada, None));
    refused(
        attempt!(conn, lend(config, "1", ada, TODAY)),
        "This copy is missing",
    );

    // Cancelling passes the copy on.
    let ids: Vec<i64> = holds::table
        .order(holds::id)
        .select(holds::id)
        .load(conn)
        .await
        .unwrap();
    assert!(matches!(
        attempt!(conn, cancel_hold(config, ids[1], ada, TODAY)),
        Err(AppError::NotFound)
    ));
    attempt!(conn, cancel_hold(config, ids[1], bob, TODAY)).unwrap();
    assert_eq!(queue(conn).await, [(ada, Some("2".to_owned()))]);

    // Taking another copy frees the one that was set aside.
    attempt!(conn, change_item(config, one, &copy("1"), TODAY)).unwrap();
    attempt!(conn, lend(config, "1", ada, TODAY)).unwrap();
    assert_eq!(queue(conn).await, []);
    attempt!(conn, place_hold(config, emma, bob, TODAY)).unwrap();
    assert_eq!(queue(conn).await, [(bob, Some("2".to_owned()))]);

    refused(
        attempt!(conn, change_item(config, one, &missing, TODAY)),
        "on loan",
    );
    // Other details can still change.
    let mut moved = copy("1");
    moved.location = "Attic".to_owned();
    attempt!(conn, change_item(config, one, &moved, TODAY)).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn copies_are_deleted_with_their_past_loans() {
    let state = test_state(test_config()).await;
    let ada = sign_in(&state, "ada", false).await.id;
    let bob = sign_in(&state, "bob", false).await.id;
    let config = &state.config;
    let conn = &mut *state.db.get().await.unwrap();
    let emma = stock(conn, &state, &["1", "2"]).await;
    let ids: Vec<i64> = items::table
        .filter(items::instance_id.eq(emma))
        .order(items::id)
        .select(items::id)
        .load(conn)
        .await
        .unwrap();

    attempt!(conn, lend(config, "1", ada, TODAY)).unwrap();
    attempt!(conn, lend(config, "2", ada, TODAY)).unwrap();
    refused(
        attempt!(conn, delete_item(config, ids[0], TODAY)),
        "on loan",
    );
    attempt!(conn, give_back(config, "1", TODAY)).unwrap();
    attempt!(conn, place_hold(config, emma, bob, TODAY)).unwrap();
    attempt!(conn, give_back(config, "2", TODAY)).unwrap();
    assert_eq!(queue(conn).await, [(bob, Some("1".to_owned()))]);

    // The hold moves to the other copy, whose own past loan is kept.
    let instance = attempt!(conn, delete_item(config, ids[0], TODAY)).unwrap();
    assert_eq!(instance, emma);
    assert_eq!(queue(conn).await, [(bob, Some("2".to_owned()))]);
    let left: Vec<i64> = loans::table
        .filter(loans::user_id.eq(ada))
        .select(loans::item_id)
        .load(conn)
        .await
        .unwrap();
    assert_eq!(left, [ids[1]]);
    assert!(matches!(
        attempt!(conn, delete_item(config, ids[0], TODAY)),
        Err(AppError::NotFound)
    ));

    // Without any copies, the hold waits, until the edition is deleted.
    refused(store::delete(conn, emma).await, "This edition has copies");
    attempt!(conn, delete_item(config, ids[1], TODAY)).unwrap();
    assert_eq!(queue(conn).await, [(bob, None)]);
    store::delete(conn, emma).await.unwrap();
    assert_eq!(queue(conn).await, []);
}

#[tokio::test(flavor = "multi_thread")]
async fn details_of_copies_are_checked() {
    let state = test_state(test_config()).await;
    let ada = sign_in(&state, "ada", false).await.id;
    let config = &state.config;
    let conn = &mut *state.db.get().await.unwrap();
    let emma = stock(conn, &state, &["1"]).await;
    refused(
        attempt!(conn, add_item(config, emma, &copy("1"), TODAY)),
        "already has the barcode 1",
    );
    refused(
        attempt!(conn, add_item(config, emma, &copy(""), TODAY)),
        "Enter a barcode",
    );
    let mut odd = copy("2");
    odd.status = "eaten".to_owned();
    refused(
        attempt!(conn, add_item(config, emma, &odd, TODAY)),
        "Choose a status",
    );

    let empty = stock(conn, &state, &[]).await;
    refused(
        attempt!(conn, place_hold(config, empty, ada, TODAY)),
        "no copies that can be lent",
    );
}

/// Uses two real transactions, so it commits its data and deletes it afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_is_only_lent_once_at_a_time() {
    let mut config = test_config();
    config.database_pool_size = NonZeroU32::new(8).unwrap();
    app::db::migrate(&config).await.unwrap();
    let pool = app::db::pool(&config);
    let state = AppState::new(config, pool).unwrap();
    let name = format!("test-{}", app::auth::new_token());
    let user = sign_in(&state, &name, false).await.id;
    let mut conn = state.db.get().await.unwrap();
    let instance = stock(&mut conn, &state, &[&name]).await;

    let attempts = (0..6).map(|_| {
        let (state, name) = (state.clone(), name.clone());
        tokio::spawn(async move {
            let mut conn = state.db.get().await.unwrap();
            attempt!(conn, lend(&state.config, &name, user, TODAY))
        })
    });
    let mut results = Vec::new();
    for attempt in attempts.collect::<Vec<_>>() {
        results.push(attempt.await.unwrap());
    }

    // The database refuses too, without the checks in the code.
    let item: i64 = items::table
        .filter(items::barcode.eq(&name))
        .select(items::id)
        .first(&mut conn)
        .await
        .unwrap();
    let second = diesel::insert_into(loans::table)
        .values((
            loans::item_id.eq(item),
            loans::user_id.eq(user),
            loans::lent_on.eq(TODAY),
            loans::due_on.eq(TODAY),
        ))
        .execute(&mut conn)
        .await;

    diesel::delete(loans::table.filter(loans::item_id.eq(item)))
        .execute(&mut conn)
        .await
        .unwrap();
    diesel::delete(items::table.find(item))
        .execute(&mut conn)
        .await
        .unwrap();
    let work: i64 = instances::table
        .find(instance)
        .select(instances::work_id)
        .first(&mut conn)
        .await
        .unwrap();
    store::delete(&mut conn, instance).await.unwrap();
    diesel::delete(users::table.find(user))
        .execute(&mut conn)
        .await
        .unwrap();
    let left: i64 = works::table
        .find(work)
        .count()
        .get_result(&mut conn)
        .await
        .unwrap();
    assert_eq!(left, 0);

    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    for result in results {
        if result.is_err() {
            refused(result, "already on loan");
        }
    }
    assert!(
        second
            .unwrap_err()
            .to_string()
            .contains("one_open_loan_per_item")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pages_work_together() {
    let state = test_state(test_config()).await;
    let librarian = sign_in(&state, "lib", true).await;
    let ada = sign_in(&state, "ada", false).await;
    let emma = {
        let mut conn = state.db.get().await.unwrap();
        let id = stock(&mut conn, &state, &[]).await;
        let uuid = instances::table.find(id).select(instances::uuid);
        uuid.first::<uuid::Uuid>(&mut conn).await.unwrap()
    };
    let form = [
        ("barcode", " 42 "),
        ("call_number", "PR4034"),
        ("location", "Hall"),
        ("status", "available"),
    ];
    let page = librarian
        .post(&format!("/instances/{emma}/items"), &form)
        .await;
    let work = page.location().to_owned();
    let page = ada.get(&work).await;
    page.assert_contains("PR4034, Hall, <strong>available</strong>");
    page.assert_contains("Place a hold");
    assert!(!page.body.contains("/edit"));

    assert_eq!(
        ada.post(&format!("/instances/{emma}/hold"), &[])
            .await
            .location(),
        "/account"
    );
    ada.get("/account")
        .await
        .assert_contains("Ready. Pick it up by");
    ada.get(&work).await.assert_contains("set aside for you");
    librarian
        .get(&work)
        .await
        .assert_contains("set aside for someone else");
    librarian
        .get("/desk")
        .await
        .assert_contains("Set aside for pick-up");

    let member = ada.id.to_string();
    let lend = [("barcode", "42"), ("member", member.as_str())];
    librarian
        .post("/desk/lend", &lend)
        .await
        .assert_contains("Lent 42. It is due on");
    librarian
        .post("/desk/lend", &lend)
        .await
        .assert_contains("already on loan");
    ada.get(&work).await.assert_contains("on loan until");

    let page = ada.get("/account").await;
    let (_, rest) = page.body.split_once("action=\"/loans/").unwrap();
    let loan = rest.split('/').next().unwrap();
    assert_eq!(
        ada.post(&format!("/loans/{loan}/renew"), &[])
            .await
            .location(),
        "/account"
    );
    let page = librarian.post(&format!("/loans/{loan}/renew"), &[]).await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);

    let page = librarian
        .post(&format!("/instances/{emma}/delete"), &[])
        .await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    let page = librarian.post("/desk/return", &[("barcode", "42")]).await;
    page.assert_contains("Returned “Emma”.");
    page.assert_contains("Nothing is on loan.");

    // The work can only go once its copies have.
    let page = librarian.post(&format!("{work}/delete"), &[]).await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    page.assert_contains("This work has copies");
    let page = librarian.get(&work).await;
    let (_, rest) = page.body.split_once("href=\"/items/").unwrap();
    let copy = format!("/items/{}", rest.split('/').next().unwrap());
    let page = librarian.get(&format!("{copy}/edit")).await;
    page.assert_contains(&format!("action=\"{copy}/delete\""));
    let page = librarian.post(&format!("{copy}/delete"), &[]).await;
    assert_eq!(page.location(), work);
    assert!(!librarian.get(&work).await.body.contains("PR4034"));
    let page = librarian.post(&format!("{work}/delete"), &[]).await;
    assert_eq!(page.location(), "/");
    assert_eq!(librarian.get(&work).await.status, StatusCode::NOT_FOUND);
}
