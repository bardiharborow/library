//! The reference load of the specification: how long people wait when the library is large and busy.
//!
//! Not part of the usual tests, because it needs some gigabytes and minutes:
//! `LOAD_WORKS=50000 cargo test --release --test load -- --ignored --nocapture`
//!
//! People wait for `LOAD_PAUSE_MS` (1000) on average between requests. With 0, they never do, which
//! shows what happens beyond the reference load. `LOAD_DATABASE` is the address of a database that an
//! earlier run filled, and saves filling another one.

#![cfg(test)]
#![allow(
    clippy::large_futures,
    clippy::too_many_lines,
    clippy::string_slice,
    clippy::similar_names,
    clippy::format_push_string,
    clippy::format_collect,
    clippy::items_after_statements,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::print_stdout,
    reason = "these only matter outside tests"
)]

mod common;

use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

use app::{
    catalogue::{Field, mapping, search},
    files::uploads::{self, NewUpload, Purpose},
    graph::{self, Author, project},
    sql::sql,
};
use common::{Client, USUAL, bucket::Bucket, samples, sign_in, work, world};
use diesel_async::{AsyncConnection, SimpleAsyncConnection};
use rand::seq::{IndexedRandom, SliceRandom};
use serde_json::{Value, json};

const WORDS: [&str; 40] = [
    "harbour",
    "winter",
    "garden",
    "silent",
    "river",
    "letters",
    "crown",
    "island",
    "glass",
    "shadow",
    "summer",
    "train",
    "mirror",
    "orchard",
    "storm",
    "paper",
    "lantern",
    "bridge",
    "forest",
    "clock",
    "ocean",
    "salt",
    "marble",
    "voyage",
    "ashes",
    "comet",
    "thread",
    "meadow",
    "cathedral",
    "sparrow",
    "copper",
    "desert",
    "echo",
    "festival",
    "granite",
    "horizon",
    "ivory",
    "jungle",
    "kingdom",
    "labyrinth",
];

/// How many of a list of times are at most this long
fn p95(times: &mut [Duration]) -> f64 {
    times.sort_unstable();
    times
        .get(times.len().saturating_sub(1) * 95 / 100)
        .map_or(0.0, |time| time.as_secs_f64() * 1000.0)
}

/// Copies a few works that were made the usual way: new addresses, words in titles, people,
/// barcodes and files, and everything else the same.
const COPY: &str = "
CREATE FUNCTION pg_temp.other(id text, k text) RETURNS text LANGUAGE sql IMMUTABLE
    AS $$ SELECT left(id, 1) || left(md5(id || k), 11) $$;
CREATE TEMP TABLE proto AS
    SELECT id, iri, kind, row_number() OVER (PARTITION BY kind ORDER BY id) - 1 AS n FROM entities
    WHERE kind IN ('work', 'instance', 'item', 'agent', 'subject');
CREATE TEMP TABLE owner_of AS
    SELECT id AS work, id FROM proto WHERE kind = 'work'
    UNION SELECT work_id, id FROM instances
    UNION SELECT work_id, items.id FROM items JOIN instances ON instances.id = instance_id;
CREATE TEMP TABLE proto_quads AS
    SELECT quads.*, work, p.value AS p FROM quads LEFT JOIN owner_of ON owner_of.id = owner
        JOIN terms AS p ON p.id = predicate_id
    WHERE removed_in IS NULL AND graph_id = (SELECT id FROM graphs WHERE kind = 'accepted')
        AND (work IS NOT NULL OR owner IN (SELECT id FROM proto));
CREATE TEMP TABLE proto_terms AS
    SELECT DISTINCT work, t.* FROM proto_quads JOIN terms AS t ON t.id IN (subject_id, object_id);
CREATE TEMP TABLE ks (k integer, work text, a text);
";

const BATCH: &str = "
TRUNCATE ks;
INSERT INTO ks SELECT k, id, (k / 4)::text FROM generate_series($1::int, $2::int) AS k
    JOIN proto ON kind = 'work' AND n = k % (SELECT count(*) FROM proto WHERE kind = 'work');
";

const TERMS: &str = "
CREATE TEMP TABLE changed ON COMMIT DROP AS
    SELECT k, a, t.work, t.id AS old, t.kind, t.datatype, t.language, CASE
        WHEN t.kind = 2 THEN md5(t.value || CASE WHEN t.work IS NULL THEN a ELSE k::text END)
        WHEN e.kind IN ('agent', 'subject') THEN replace(t.value, e.id, pg_temp.other(e.id, a))
        WHEN e.id IS NOT NULL THEN replace(t.value, e.id, pg_temp.other(e.id, k::text))
        WHEN b.value IS NOT NULL THEN 'L' || k || '-' || t.value
        WHEN t.kind = 3 AND t.value LIKE '%@' THEN replace(t.value, '@',
            ($1::text[])[1 + k % 40] || ' ' || ($1::text[])[1 + k / 40 % 40] || ' ' || k)
        WHEN t.kind = 3 AND t.value LIKE '%#%' THEN replace(t.value, '#', ($1::text[])[1 + a::int % 40] || a)
        ELSE t.value END AS value
    FROM ks JOIN proto_terms AS t ON t.work = ks.work
        OR (t.work IS NULL AND ks.k % 4 < (SELECT count(*) FROM proto WHERE kind = 'work'))
    LEFT JOIN proto AS e ON t.kind = 1 AND e.iri = t.value
    LEFT JOIN barcodes AS b ON t.kind = 3 AND b.value = t.value;
INSERT INTO terms (kind, value, datatype, language)
    SELECT DISTINCT kind, value, datatype, language FROM changed ON CONFLICT DO NOTHING;
CREATE TEMP TABLE mapped ON COMMIT DROP AS
    SELECT changed.*, terms.id AS new FROM changed JOIN terms
        ON literal_hash(terms.value) = literal_hash(changed.value) AND terms.kind = changed.kind
        AND terms.datatype IS NOT DISTINCT FROM changed.datatype AND terms.language IS NOT DISTINCT FROM changed.language;
CREATE INDEX ON mapped (old, k);
ANALYZE mapped;
INSERT INTO entities (id, iri, kind, state, revision, published_at, created_at)
    SELECT DISTINCT ON (new) new, replace(iri, old, new), kind, state, revision, published_at, created_at - random() * interval '900 days'
    FROM (SELECT e.id AS old, pg_temp.other(e.id, CASE WHEN o.work IS NULL THEN a ELSE k::text END) AS new,
            e.iri, e.kind, e.state, e.revision, e.published_at, e.created_at
        FROM ks JOIN entities AS e ON e.kind IN ('work', 'instance', 'item', 'agent', 'subject')
            AND e.id IN (SELECT id FROM proto)
        LEFT JOIN owner_of AS o ON o.id = e.id WHERE o.work = ks.work OR o.work IS NULL) AS e
    ON CONFLICT DO NOTHING;
INSERT INTO quads (graph_id, subject_id, predicate_id, object_id, owner, added_in)
    SELECT graph_id, s.new, predicate_id, o.new,
        pg_temp.other(q.owner, CASE WHEN q.work IS NULL THEN s.a ELSE s.k::text END), added_in
    FROM proto_quads AS q JOIN mapped AS s ON s.old = q.subject_id AND s.work IS NOT DISTINCT FROM q.work
        JOIN mapped AS o ON o.old = q.object_id AND o.k = s.k AND o.work IS NOT DISTINCT FROM q.work
    ON CONFLICT DO NOTHING;
INSERT INTO instances SELECT pg_temp.other(i.id, k::text), pg_temp.other(i.work_id, k::text), digital
    FROM ks JOIN instances AS i ON i.work_id = ks.work;
CREATE TEMP TABLE new_items ON COMMIT DROP AS SELECT k, k::text AS t, items.* FROM ks JOIN owner_of USING (work) JOIN items ON items.id = owner_of.id;
INSERT INTO items SELECT pg_temp.other(id, t), pg_temp.other(instance_id, t), digital FROM new_items;
INSERT INTO barcodes (value, copy_id) SELECT 'L' || k || '-' || barcode, pg_temp.other(copies.id, t) FROM new_items JOIN copies USING (id);
INSERT INTO copies (id, barcode, state, location_id)
    SELECT pg_temp.other(copies.id, t), 'L' || k || '-' || barcode, state, location_id FROM new_items JOIN copies USING (id);
CREATE TEMP TABLE new_assets ON COMMIT DROP AS
    SELECT t, a.*, v.size, v.sha256, v.checks, v.scan, v.s3_version, gen_random_uuid() AS version
    FROM new_items JOIN assets AS a ON a.item_id = new_items.id JOIN asset_versions AS v ON v.id = a.active_version;
INSERT INTO assets (id, item_id, media_type, state, origin, active_version)
    SELECT pg_temp.other(id, t), pg_temp.other(item_id, t), media_type, state, origin, version FROM new_assets;
INSERT INTO asset_versions (id, asset_id, object_key, s3_version, size, sha256, checks, scan)
    SELECT version, pg_temp.other(id, t), 'objects/' || version, s3_version, size, sha256, checks, scan FROM new_assets;
";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes minutes and gigabytes"]
async fn the_library_stays_quick_when_it_is_large() {
    let works: i32 = std::env::var("LOAD_WORKS").map_or(50_000, |n| n.parse().unwrap());
    let seconds: u64 = std::env::var("LOAD_SECONDS").map_or(20, |n| n.parse().unwrap());
    let (mut state, bucket, _web) = world().await;
    if let Ok(address) = std::env::var("LOAD_DATABASE") {
        let mut config = (*state.config).clone();
        config.database_url = address;
        state = common::state_for(config).await;
        bucket.attach(&mut state);
    } else {
        fill(&state, works).await;
    }
    let run = uuid::Uuid::new_v4();
    // A small library would be quick for the wrong reason.
    let seen: i64 = sql("SELECT count(*) FROM member_works JOIN holdings USING (work_id) WHERE formats <> '{}' AND copies > 0")
        .value(&mut state.db.get().await.unwrap())
        .await
        .unwrap()
        .unwrap();
    assert!(seen >= i64::from(works), "only {seen} works");
    let ann = sign_in(&state, &format!("Ann {run}"), true).await;
    let conn = &mut *state.db.get().await.unwrap();
    let ids: Vec<String> = sql("SELECT work_id FROM member_works ORDER BY random() LIMIT 500")
        .values(conn)
        .await
        .unwrap();
    let files: Vec<String> = sql("SELECT id FROM assets ORDER BY random() LIMIT 500")
        .values(conn)
        .await
        .unwrap();

    let barcodes: Vec<String> = sql("SELECT barcode FROM copies ORDER BY random() LIMIT 500")
        .values(conn)
        .await
        .unwrap();

    // 20 members and 5 librarians, and two workers that add books. They pause too, because providers only
    // answer so often.
    let pause: u64 = std::env::var("LOAD_PAUSE_MS").map_or(1000, |n| n.parse().unwrap());
    let mut people = Vec::new();
    for n in 0..25 {
        people.push((
            n,
            sign_in(&state, &format!("Person {n} {run}"), n < 5).await,
        ));
    }
    // The targets are for a library that is warm, so the first moments don't count.
    let warm = Instant::now() + Duration::from_secs(5);
    let until = warm + Duration::from_secs(seconds);
    let workers: Vec<_> = (0..2)
        .map(|_| {
            let ann = ann.clone();
            tokio::spawn(async move {
                let mut times = Vec::new();
                while Instant::now() < until {
                    let time = rand::random::<u64>() % (2 * pause + 1);
                    tokio::time::sleep(Duration::from_millis(time)).await;
                    let title = format!("New {}", uuid::Uuid::new_v4());
                    let start = Instant::now();
                    let body = json!({ "publish": true, "description": { "title": title } });
                    ann.api("POST", "/api/v1/works", &[], body)
                        .await
                        .expect(201);
                    times.push(("ingest", start.elapsed()));
                }
                times
            })
        })
        .collect();
    let tasks = people.into_iter().map(|(n, client)| {
        let (barcodes, files, ids) = (barcodes.clone(), files.clone(), ids.clone());
        tokio::spawn(async move {
            visit(
                &client,
                n < 5,
                (warm, until, pause),
                &barcodes,
                &files,
                &ids,
            )
            .await
        })
    });
    let mut times: BTreeMap<&str, Vec<Duration>> = BTreeMap::new();
    for task in tasks.collect::<Vec<_>>().into_iter().chain(workers) {
        for (what, time) in task.await.unwrap() {
            times.entry(what).or_default().push(time);
        }
    }
    let mut late = Vec::new();
    for (what, times) in &mut times {
        let target = match *what {
            "barcode" | "download" => 500.0,
            "save" => 1000.0,
            "failures" => 0.0,
            _ => 750.0,
        };
        let found = p95(times);
        println!(
            "{what}: {} requests, p95 {found:.0} ms, target {target:.0} ms",
            times.len()
        );
        if found > target {
            late.push(*what);
        }
    }
    assert!(late.is_empty(), "too slow: {late:?}");
}

/// Makes a few books as a librarian would, and many copies of their descriptions.
async fn fill(state: &app::AppState, works: i32) {
    let ann = sign_in(state, "Ann", true).await;
    let conn = &mut *state.db.get().await.unwrap();
    let shelf = ann
        .api(
            "POST",
            "/api/v1/locations",
            &[],
            json!({ "name": "Shelf", "code": "S" }),
        )
        .await
        .expect(201)
        .json()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (n, language) in ["eng", "fre", "ger", "spa"].into_iter().enumerate() {
        let made = ann
            .api("POST", "/api/v1/works", &[], json!({
                "publish": true,
                "description": {
                    "title": format!("The {} @", WORDS[n]),
                    "contributors": [{ "name": format!("#, {}", WORDS[n + 9]), "role": "aut" }, { "name": "Everywhere, Someone", "role": "edt" }],
                    "languages": [language],
                    "subjects": [{ "scheme": "", "term": "Fiction" }, { "scheme": "", "term": format!("About # {n}") }],
                    "published": "1984", "publisher": "Penguin", "summary": "What happens in this book, in one or two sentences that say enough.",
                },
                "copies": [{ "location": shelf, "barcode": format!("P{n}A") }, { "location": shelf, "barcode": format!("P{n}B") }],
            }))
            .await
            .expect(201)
            .json();
        let id = made["id"].as_str().unwrap();
        let mut record = app::catalogue::Record::default();
        for (field, value) in [
            (Field::Title, format!("The {} @", WORDS[n])),
            (Field::Carriers, "cr".to_owned()),
        ] {
            record.set(field, &value).unwrap();
        }
        let instance = conn
            .transaction(async |conn| {
                let mut change = graph::ChangeSet::new("add");
                let new = mapping::NewWork {
                    record: &record,
                    state: graph::State::Published,
                    digital: true,
                    original: None,
                    work: Some(id),
                };
                let ids = mapping::create(conn, &state.config.public_url, &mut change, new).await?;
                graph::commit(
                    conn,
                    &state.config.public_url,
                    Author::staff(ann.id),
                    &change,
                )
                .await?;
                Ok::<_, app::AppError>(ids.1)
            })
            .await
            .unwrap();
        let file = samples::epub(&format!("{n}"), "en", &[]);
        let new = NewUpload {
            purpose: Purpose::Book,
            media_type: "application/epub+zip".to_owned(),
            instance: Some(instance),
            file_name: "a.epub".to_owned(),
            size: Some(file.len() as u64),
        };
        let (upload, form) = uploads::request(state, conn, ann.id, &new, true)
            .await
            .unwrap();
        assert_eq!(Bucket::send(&form, &file).await.0, 303);
        uploads::sent(conn, upload.id).await.unwrap();
        work(state, USUAL).await;
        let upload = uploads::get(conn, upload.id).await.unwrap();
        if upload.state == "needs_review" {
            conn.transaction(async |conn| uploads::accept(conn, upload.id, ann.id).await)
                .await
                .unwrap();
        }
    }
    work(state, USUAL).await;

    let start = Instant::now();
    conn.batch_execute("SET statement_timeout = 0; SET synchronous_commit = off")
        .await
        .unwrap();
    conn.batch_execute(COPY).await.unwrap();
    // Each is counted once at the end instead of after every step.
    let counted = ["copies", "assets", "asset_versions", "entities"];
    for table in counted {
        conn.batch_execute(&format!("ALTER TABLE {table} DISABLE TRIGGER USER"))
            .await
            .unwrap();
    }
    let words: Vec<String> = WORDS.iter().map(|word| (*word).to_owned()).collect();
    for first in (1..=works).step_by(1000) {
        let last = (first + 999).min(works);
        let batch = BATCH
            .replace("$1", &first.to_string())
            .replace("$2", &last.to_string());
        let list = format!("'{{{}}}'", words.join(","));
        conn.batch_execute(&format!(
            "BEGIN; {batch} {} COMMIT",
            TERMS.replace("$1", &list)
        ))
        .await
        .unwrap();
        // So that the later ones are planned for what is there.
        if first % 10_000 == 1 {
            conn.batch_execute("ANALYZE").await.unwrap();
        }
    }
    for table in counted {
        conn.batch_execute(&format!("ALTER TABLE {table} ENABLE TRIGGER USER"))
            .await
            .unwrap();
    }
    conn.batch_execute(
        "ANALYZE; SELECT count_holdings(ARRAY(SELECT id FROM entities WHERE kind = 'work'))",
    )
    .await
    .unwrap();
    println!("statements: {:?}", start.elapsed());
    // The app's own code makes the tables and the search index from the statements.
    // Everything in one description stays together, because these run at the same time.
    let parts: Vec<Vec<i64>> = sql(
        "SELECT jsonb_agg(DISTINCT subject_id) FROM quads WHERE removed_in IS NULL AND owner IS NOT NULL
        GROUP BY abs(hashtext(owner)) % greatest($1, 1)",
    )
    .bind(works / 40)
    .values(conn)
    .await
    .unwrap();
    let ids: Vec<String> = sql("SELECT id FROM entities WHERE kind = 'work'")
        .values(conn)
        .await
        .unwrap();
    in_parallel(state, parts, async |conn, nodes| {
        project::project(conn, &nodes.into_iter().collect::<BTreeSet<_>>())
            .await
            .unwrap();
    })
    .await;
    conn.batch_execute("UPDATE entities SET resource_id = resource.id FROM resource WHERE resource.iri = entities.iri AND resource_id IS NULL; ANALYZE").await.unwrap();
    println!("tables: {:?}", start.elapsed());
    in_parallel(
        state,
        ids.chunks(250).map(<[String]>::to_vec).collect(),
        async |conn, works| {
            search::reindex(conn, &works).await.unwrap();
        },
    )
    .await;
    conn.batch_execute("VACUUM ANALYZE").await.unwrap();
    let counts: Value = sql("SELECT jsonb_build_object('works', (SELECT count(*) FROM search_documents), 'instances', (SELECT count(*) FROM instances),
        'items', (SELECT count(*) FROM items), 'files', (SELECT count(*) FROM assets), 'statements', (SELECT count(*) FROM quads),
        'megabytes', pg_database_size(current_database()) / 1000000)").value(conn).await.unwrap().unwrap();
    println!("ready: {:?} {counts}", start.elapsed());
}

async fn in_parallel<T: Send + 'static>(
    state: &app::AppState,
    parts: Vec<T>,
    run: impl AsyncFn(&mut diesel_async::AsyncPgConnection, T) + Copy,
) {
    let queue = std::sync::Mutex::new(parts);
    let worker = async || {
        let mut conn = state.db.get().await.unwrap();
        conn.batch_execute("SET statement_timeout = 0; SET synchronous_commit = off")
            .await
            .unwrap();
        loop {
            let Some(part) = queue.lock().unwrap().pop() else {
                return;
            };
            run(&mut conn, part).await;
        }
    };
    tokio::join!(worker(), worker(), worker(), worker(), worker(), worker());
}

async fn visit(
    client: &Client,
    librarian: bool,
    (warm, until, pause): (Instant, Instant, u64),
    barcodes: &[String],
    files: &[String],
    ids: &[String],
) -> Vec<(&'static str, Duration)> {
    let mut times = Vec::new();
    while Instant::now() < until {
        let (word, other, code, file, id) = {
            let rng = &mut rand::rng();
            (
                *WORDS.choose(rng).unwrap(),
                *WORDS.choose(rng).unwrap(),
                barcodes.choose(rng).unwrap(),
                files.choose(rng).unwrap(),
                ids.choose(rng).unwrap(),
            )
        };
        let mut visits = vec![
            ("search", format!("/search?q={word}+{other}"), 200),
            ("one word", format!("/search?q={word}"), 200),
            (
                "filters",
                format!("/search?q={word}&language=eng&from=1980"),
                200,
            ),
            ("everything", "/search?sort=title".to_owned(), 200),
            ("home", "/".to_owned(), 200),
            ("work", format!("/id/{id}"), 200),
            ("feed", "/opds/all".to_owned(), 200),
            ("feed search", format!("/opds/search?query={word}"), 200),
            ("download", format!("/files/{file}"), 302),
        ];
        if librarian {
            visits.push(("barcode", format!("/inventory/find?code={code}"), 303));
        }
        // Nobody does the same things in the same order.
        visits.shuffle(&mut rand::rng());
        let wait = async || {
            let time = rand::random::<u64>() % (2 * pause + 1);
            tokio::time::sleep(Duration::from_millis(time)).await;
        };
        for (what, path, status) in visits {
            wait().await;
            let start = Instant::now();
            let page = client.get(&path).await;
            if start > warm {
                times.push((what, start.elapsed()));
            }
            if page.status != status {
                times.push(("failures", start.elapsed()));
                println!("{what} {path}: {} after {:?}", page.status, start.elapsed());
            }
        }
        if librarian {
            wait().await;
            let form = client.get(&format!("/works/{id}/edit")).await;
            if form.status != 200 {
                continue;
            }
            let action = format!("/works/{id}/edit");
            let title = format!("{word} {other} again");
            let (action, fields) = common::html::fill(&form, &action, "Save", &[("title", &title)]);
            let fields: Vec<(&str, &str)> = fields
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .collect();
            let start = Instant::now();
            let page = client.post(&action, &fields).await;
            times.push(("save", start.elapsed()));
            if !(page.status.is_redirection() || page.status == 409) {
                println!("save: {}", page.status);
                times.push(("failures", start.elapsed()));
            }
        }
    }
    times
}
