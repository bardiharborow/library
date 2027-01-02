# Library

A self-hosted library for physical and digital books, built with [axum](https://docs.rs/axum),
[Diesel](https://diesel.rs) and PostgreSQL.

- Descriptions are [BIBFRAME 3.0.1](https://id.loc.gov/ontologies/bibframe.html) linked data. Every work,
  edition, copy, person and subject has a permanent address, and every change can be looked up and
  undone.
- Librarians type or scan an ISBN. The Library of Congress, Open Library and Wikidata suggest the rest.
- Copies have barcodes and places on shelves. They can be moved, labelled and counted with a scanner.
- Digital editions come from Project Gutenberg and the Library of Congress by themselves, or from
  librarians. Files go straight between browsers and an S3 bucket, never through the app.
- Reading apps browse and download through [OPDS 2.0](https://specs.opds.io/opds-2.0.html).
- People sign in through your own OpenID Connect provider, whose groups decide what they may do.

[The specification](docs/specification.md) says what it does and why. This file says how to run it.

- [Try it](#try-it)
- [Install it](#install-it), [upgrade it](#upgrade), [back it up and restore it](#back-up-and-restore)
- [Use it](#using-the-library)
- [Work on it](#development)
- [All settings](#settings)

## Try it

```sh
cp .env.example .env
docker compose up -d --wait
cargo run -- all
```

Open <http://localhost:3000>, and sign in as `librarian@example.com` or `member@example.com`, with the
password `password`. `all` runs the web server and the worker in one process.

## Install it

You need a Kubernetes cluster, version 1.30 or later, with [Helm](https://helm.sh), a host name, and:

- **A Gateway** that terminates HTTPS, or another proxy in front of the service.
- **PostgreSQL**, set up [as below](#postgresql).

- **An OpenID Connect provider**, such as Keycloak, Authentik or Entra ID, that can put people's groups
  into ID tokens.
- **A private S3 bucket with versioning turned on**, which browsers can reach over HTTPS under another
  host name than the library's. The service must support signed `POST` forms, which Cloudflare R2
  doesn't.
- **A second bucket for backups**, with another provider or at least in another account.

The nodes' clocks have to be right, because signed links depend on it.

### 1. Prepare the provider

Register a confidential web client for the authorization code flow, with the redirect address
`https://<your host>/oidc/callback`. If the provider supports back-channel logout, its address is
`/oidc/backchannel-logout`.

Create the groups `library_users` and `library_librarians`. Everyone who may come in has to be in the
first. Librarians have to be in both: someone who is only in the second can't get in. If no
librarian can sign in any more, add one to the groups at the provider.

### 2. Prepare the buckets

Block public access to both, and turn on versioning. Make three pairs of keys:

| For | Bucket | Permissions |
| --- | --- | --- |
| `AWS_*` in the Secret `library` | books | `s3:GetObject`, `s3:GetObjectVersion`, `s3:PutObject` |
| `AWS_*` in the Secret `library-worker` | books | The same, and `s3:DeleteObjectVersion`, `s3:ListBucket`, `s3:ListBucketVersions` |
| `BACKUP_*` in the Secret `library-worker` | backups | The same as the worker |

Forms and links are signed with the first pair, so nobody who takes over the web server can delete a
file for good. Don't add lifecycle rules that delete versions. The bucket needs no CORS settings.

### 3. Start it

The chart in `chart/` runs the web server, the worker and the processor. CI publishes it after the images,
as `oci://ghcr.io/<owner>/<repository>/app`. Each version installs the images from the same commit.

Make the secrets. The second one is only for the worker, so that someone who takes over the web server
can't delete the backups too:

```sh
kubectl create secret generic library --from-literal=DATABASE_URL=postgres://... \
  --from-literal=OIDC_CLIENT_SECRET=... --from-literal=SECRET_KEY="$(openssl rand -base64 32)" \
  --from-literal=AWS_ACCESS_KEY_ID=... --from-literal=AWS_SECRET_ACCESS_KEY=...
kubectl create secret generic library-worker \
  --from-literal=AWS_ACCESS_KEY_ID=... --from-literal=AWS_SECRET_ACCESS_KEY=... \
  --from-literal=BACKUP_BUCKET=... --from-literal=BACKUP_ENDPOINT_URL=... \
  --from-literal=BACKUP_ACCESS_KEY_ID=... --from-literal=BACKUP_SECRET_ACCESS_KEY=... \
  --from-literal=BACKUP_KEY="$(openssl rand -base64 32)"
```

**Keep a copy of `BACKUP_KEY` somewhere else.** Nobody can read the backups without it, and it isn't in
them. `SECRET_KEY` encrypts tokens in the database. If you lose it, everyone has to sign in again.

Write `values.yaml`. `chart/values.yaml` lists everything you can change, and [Settings](#settings) what can
be under `env`:

```yaml
existingSecret: library
worker:
  existingSecret: library-worker
env:
  PUBLIC_URL: https://library.example.com
  OIDC_ISSUER_URL: https://id.example.com
  OIDC_CLIENT_ID: library
  S3_BUCKET: example-library
  AWS_ENDPOINT_URL: https://s3.example.com
  # Your Gateway's addresses
  TRUSTED_PROXIES: 10.0.0.0/8
httpRoute:
  enabled: true
  parentRefs: [{ name: my-gateway, namespace: gateways, sectionName: https }]
  hostnames: [library.example.com]
```

```sh
helm upgrade --install library oci://ghcr.io/<owner>/<repository>/app --values values.yaml
```

The commands below expect the release to be called `library`, as here.

- The published images are for ARM only. For other nodes, build both, push them to your own registry, and
  set `image.repository` and `image.tag`. The processor's image has the same name with `-processor` at the
  end:

  ```sh
  docker build -t <registry>/library:<tag> .
  docker build -t <registry>/library-processor:<tag> --target processor .
  ```

- The processor opens untrusted files, and has no secrets. It is only isolated if the cluster's network
  plugin enforces `NetworkPolicy`.
- Configure the Gateway to leave query strings out of its logs, because they contain searches.
- Pods don't notice when a Secret changes. Run `kubectl rollout restart deployment`.
- If migrations can take more than an hour, raise `startupTimeoutSeconds` and
  `MIGRATION_WAIT_TIMEOUT_SECS`.

To look for malware, run [ClamAV](https://docs.clamav.net/manual/Installing/Docker.html) in the cluster and
set `CLAMD_ADDRESS`. The chart doesn't include it. In its `clamd.conf`, set `StreamMaxLength`, `MaxFileSize`
and `MaxScanSize` above `MAX_BOOK_BYTES`, such as to `600M`, because books are larger than what it looks at
by default.

### 4. Check it

1. `kubectl get pods` shows everything as ready.
2. Sign in as a librarian, as a member, and as someone in neither group, who must be turned away.
3. Try to open an object in the bucket without a signature, which must fail.
4. Under "Administration", look at "How it is doing", set the sources' limits, and try an import
   without changing anything.
5. Make a backup, and [restore it](#back-up-and-restore) somewhere else:
   `kubectl exec deployment/library-worker -- /server backup`.

To fetch books from Project Gutenberg, set `GUTENBERG_MIRROR` to
[a mirror](https://www.gutenberg.org/MIRRORS.ALL) that allows it. Its main site doesn't want programs,
so without a mirror, matches are only listed.

### PostgreSQL

Version 15 or later, with the `unaccent` extension, which comes with it. The user needs the `CREATE`
privilege on the database. Set `max_locks_per_transaction` to 256, because one description can touch
most of BIBFRAME's 200 tables.

Connections use TLS if the server supports it. Add `?sslmode=require` to `DATABASE_URL` to refuse others,
or `?sslmode=disable` to turn it off. Certificates are always checked. For a private authority, put its
PEM file in a folder, and set `SSL_CERT_DIR` to the system's folder and that one, such as
`/etc/ssl/certs:/etc/ssl/database`.

Connect directly or through a pooler in session mode. Transaction mode, such as in PgBouncer, loses the
time limits and locks that belong to a connection.

## Upgrade

```sh
kubectl exec deployment/library-worker -- /server backup   # the way back
helm upgrade library oci://ghcr.io/<owner>/<repository>/app --values values.yaml
kubectl rollout status deployment/library
```

The new version updates the database when it starts, while the old one still runs. If it fails, go back with
`helm rollback library`. Each version works with the database of the next one. To go back further, or if
something is wrong with the data, restore the backup too.

This version starts with new migrations. It can't take over a database of the versions before it.

## Back up and restore

The worker makes a backup every night: the database, and every file that isn't in an earlier backup yet.
Each is encrypted here and read again after it was written. Backups are kept for `BACKUP_KEEP_DAYS`. If
one fails, or the last is more than a day old, the administration page says so and the worker logs an error
hourly.

To restore, use the same release that made the backup. Stop everything, because a running worker could back
up the empty database first:

```sh
kubectl scale deployment library library-worker --replicas=0
kubectl wait --for=delete pod --timeout=2m \
  -l 'app.kubernetes.io/instance=library,app.kubernetes.io/component in (web,worker)'
```

Then make an empty database, and change `DATABASE_URL` in the Secret if it has another address. This runs the
restore in a pod like the worker's, and needs [jq](https://jqlang.org):

```sh
kubectl get deployment library-worker -o json | jq '{
  apiVersion: "v1", kind: "Pod", metadata: {name: "library-restore"},
  spec: (.spec.template.spec | .restartPolicy = "Never"
    | .containers[0] |= (del(.startupProbe, .livenessProbe) | .args = ["restore"]))
}' | kubectl create -f -                    # or: .args = ["restore", "<name>"]
kubectl logs --follow library-restore       # once it has started
```

When it says "restored", start the library again, with as many replicas as in your `values.yaml`:

```sh
kubectl delete pod library-restore
kubectl scale deployment library --replicas=2
kubectl scale deployment library-worker --replicas=1
```

This needs the `BACKUP_KEY` that the backup was made with. It puts back files that the bucket has lost, checks each one's digest, and
builds the search index. Nobody stays signed in, and reading apps have to be connected again.

**Afterwards, the library stays closed to members**, and imports nothing. The output and the administration
page say which moment it went back to. Files that were withdrawn or blocked after that moment are back, so
withdraw them again. Then open the library on the administration page.

To practise, restore into another namespace, with other Secrets, an empty database and an empty bucket.

### Leaving

This writes the whole library to a new folder on a volume. Nothing in it needs this app. Make a
`PersistentVolumeClaim` called `library-export` that is large enough for all files, and then:

```sh
kubectl get deployment library-worker -o json | jq '{
  apiVersion: "v1", kind: "Pod", metadata: {name: "library-export"},
  spec: (.spec.template.spec | .restartPolicy = "Never"
    | .volumes += [{name: "export", persistentVolumeClaim: {claimName: "library-export"}}]
    | .containers[0] |= (del(.startupProbe, .livenessProbe) | .args = ["export", "/export/library"]
      | .volumeMounts += [{name: "export", mountPath: "/export"}]))
}' | kubectl create -f -
```

| File | |
| --- | --- |
| `library.nq`, `library.xml` | Descriptions as BIBFRAME, with their sources, and as MARCXML |
| `copies.csv` | Copies, barcodes and places |
| `files/` | The original files |
| `manifest.json` | For each file: its copy, edition and work, its checks, where it came from, why it matched, and its object in the bucket. Also, what may not be imported |
| `SHA256SUMS` | For `sha256sum --check SHA256SUMS` |

There are no people, passwords or sessions in them. Librarians can also get descriptions and lists one by
one under `/exports`.

## Using the library

### Cataloguing

"Add" looks an ISBN, LCCN, title or name up in all sources at once. Each says what it found, or why not, and
nothing waits for the slowest. You choose which source's value to keep for each field, and can type
another. Values that you typed are never replaced by a later lookup.

The form covers what books usually need. Everything else in BIBFRAME can be edited statement by
statement, by opening a description's "All statements". The app says which
[SHACL](https://www.w3.org/TR/shacl/) rules a description breaks before it is published.

Descriptions can also be imported as Turtle, TriG, N-Quads, JSON-LD or RDF/XML, after a look at what
would change. `/id/<id>` gives each description in RDF too. Librarians can ask questions in SPARQL at `/query`.

### Copies

Each copy has a barcode, and is on a shelf in a tree of places. Scanners that act as keyboards work
everywhere. "Move" and "Stocktake" take many scans in a row, and keep those that couldn't be sent while
the connection is down. A stocktake lists what is missing, unknown or on the wrong shelf, and
changes only what you confirm.

Barcodes can be printed as labels, and lists can be imported and exported as CSV. There is no lending.

### Digital editions

When a work is published, and again every night, the worker looks for a digital edition. It adds one by
itself only if the title, the main author and the language match and nothing contradicts them. Anything
less certain waits under "Imports", with the reasons. Books that were rejected, withdrawn or
blocked never come back by themselves.

Every file is checked before anyone can download it: its type, hidden programs, EPUBCheck, and malware if
`CLAMD_ADDRESS` is set. Without EPUBCheck, EPUBs wait for a librarian. While ClamAV is set but doesn't
answer, files wait for it.

What each source can do:

| Source | Search by title | ISBN, LCCN | Covers | Files | How it stays current | Requests |
| --- | --- | --- | --- | --- | --- | --- |
| Open Library | Yes | Yes | Yes | No | When looked up | 1 a second |
| Library of Congress, linked data | Yes | Yes | No | No | When looked up | 1 a second |
| Library of Congress catalog | No | Yes, for what the linked data doesn't have | No | No | When looked up | 1 every 3 seconds |
| Wikidata | Yes | Yes | No | No | When looked up | 10 a minute, or 200 with `METADATA_CONTACT` |
| Project Gutenberg | In its offline catalogue | No | From the EPUB | EPUB, PDF, text | The whole catalogue every night, if it changed | 1 every 2 seconds, to the mirror |
| LC Open Access Books | Yes | Through the matched edition | From the EPUB | EPUB, PDF | When a work is checked | 10 a minute |

### Reading apps

Add `<PUBLIC_URL>/opds` to an app that supports OPDS 2.0. It can sign in through the provider, if it
is registered there and in `OIDC_NATIVE_CLIENTS`, with the scope `opds.read`. For others, turn on `READER_PAIRING`. People can then
make a name and password for each device under "Reader devices", and take them back there. They end
when the person leaves the group, or after `DEVICE_UNUSED_DAYS` without use.

### The API and assistants

`/api/v1/openapi.json` describes the API. It uses the same sign-in as the pages.

AI assistants that support the [Model Context Protocol](https://modelcontextprotocol.io) can search the
library at `<PUBLIC_URL>/mcp`, but not change anything. They need an access token from your provider for
`OIDC_API_AUDIENCE`, from one of the `OIDC_NATIVE_CLIENTS` and with the scope `mcp.read`. Whatever an
assistant looks up is sent to the company that runs it.

### Browsers and accessibility

The current and previous major versions of Chrome, Edge, Firefox and Safari are supported, on computers and
phones. Everything also works without scripts, which only add live updates and faster scanning. Pages aim
for WCAG 2.2 AA.

### Privacy

Nobody can see who read what. Searches, downloads and signed links aren't logged or sent to
Sentry. Security events are kept for 30 days, finished jobs for 90 days, and staff's changes to settings and
copies for a year. The history of descriptions is kept for good.

If you turn on access logs for the bucket, they show who downloaded what by address, so restrict and
delete them accordingly.

## Running it

| Command | |
| --- | --- |
| `server` or `server web` | Serves pages, feeds and the API |
| `server worker` | Does everything else. Any number can run |
| `server all` | Both, for development |
| `server processor` | Checks untrusted files. Reads none of the other settings |
| `server migrate` | Updates the database, and stops |
| `server backup`, `server restore [name]` | See [Back up and restore](#back-up-and-restore) |
| `server export <folder>` | See [Leaving](#leaving) |
| `server reindex` | Builds the search index again |
| `server diagnostics` | Prints versions, sizes, queues and what needs attention. Without secrets, names or titles, so it can be sent to someone who helps |
| `server health [worker\|address]` | For health checks |

`/healthz` says that the process answers, and `/readyz` that the database does too.

Each response has an `X-Request-Id`, which is in the logs as well.

### Sentry

Set `SENTRY_DSN` to send errors, panics, and time limits that were exceeded to Sentry, and
`SENTRY_TRACES_SAMPLE_RATE` to time requests too. Reports have the path, but not the query string,
body, cookies or passwords. Functions with `#[tracing::instrument(skip_all)]` appear in timings. If only
your own services can reach the app, `SENTRY_TRUST_INCOMING_TRACES=true` follows their choice of what to
time. On a public server, that would let anyone use up your quota.

### security.txt

Set `SECURITY_CONTACT` and `SECURITY_CONTACT_EXPIRES` to tell researchers where to report vulnerabilities, at
`/.well-known/security.txt`. From 30 days before it expires, the app logs an error daily. Check that the
contact still works, then set a later date, less than a year away.

## Development

This is a Cargo workspace. Commands such as `cargo run` and `cargo test` only cover the app, unless you add
`--workspace`.

| Path | |
| --- | --- |
| `crates/library/` | The app |
| `crates/bibframe_diesel/` | BIBFRAME as PostgreSQL tables and Diesel models. See [its README](crates/bibframe_diesel/README.md) |
| `chart/` | Helm chart for a real library |
| `compose.yaml`, `dev/` | Services for development |

In `crates/library/`:

| Path | |
| --- | --- |
| `src/graph/` | Descriptions as statements, which are what counts. Changes are checked, recorded and undone here, and copied into the tables of `bibframe_diesel` in the same transaction |
| `src/rdf/` | RDF formats, the vocabulary, SHACL and SPARQL |
| `src/catalogue/` | Forms, pages and searches made from descriptions, and MARC |
| `src/inventory/` | Copies, barcodes, places and stocktakes |
| `src/sources/` | Lookups |
| `src/acquire/` | Finding digital editions, and deciding whether they match |
| `src/files/`, `src/s3.rs` | Uploads, downloads, exports, and checks of the bucket |
| `src/processor/` | What looks into untrusted files |
| `src/worker/`, `src/jobs.rs` | The queue, which is in PostgreSQL, and schedules |
| `src/auth.rs`, `src/oidc.rs`, `src/devices.rs` | Who someone is, and what they may do |
| `src/guard.rs`, `src/security.rs` | Forged requests, repeated requests and security headers |
| `src/backup.rs`, `src/monitor.rs` | Backups, and what needs attention |
| `src/routes/` | One module for each part of the site |
| `templates/` | Pages, one style sheet and one script |
| `migrations/` | The app's own tables. Those of `bibframe_diesel` come first |

The app's own tables are queried with SQL through `src/sql.rs`, and BIBFRAME's through Diesel.

Migrations are built into the program. To add one, make a folder with `up.sql` and `down.sql` in
`crates/library/migrations/`. New versions start while old ones still run on Kubernetes, so each has to
work with the code before it.

### Tests

`cargo test` needs PostgreSQL, from `DATABASE_URL` or `.env`. Each test makes a database of its own, whose
name starts with `library_test_`, and later runs delete them. No test needs the internet: they use saved answers
and stand-ins.

Two are left out of the usual run:

```sh
docker compose up -d --wait && cargo test --test s3 -- --ignored
LOAD_WORKS=50000 cargo test --release --test load -- --ignored --nocapture
```

The first uses a real S3 service. The second builds the library of the specification's reference load, which
takes about 5 minutes and 3 GB, and checks how long 25 people and 2 workers wait.

[cargo-mutants](https://mutants.rs) finds gaps in the tests, by changing the code and seeing whether a test
notices. `cargo mutants -f config.rs` tries one file. On pull requests, CI tries what changed. If a
mutant isn't worth a test, add it to `exclude_re` in `.cargo/mutants.toml`.

## Settings

From the environment, or `.env` in development. Those marked * can also be in a file, whose path is in the
variable with `_FILE` at the end.

| Variable | Default | |
| --- | --- | --- |
| `DATABASE_URL` * | Required | Such as `postgres://user:password@host/database?sslmode=require` |
| `PUBLIC_URL` | Required | Where browsers reach the app, such as `https://library.example.com`. Without a path. It becomes part of every description's address, so it can't change later |
| `SECRET_KEY` * | Required | 32 bytes in Base64, from `openssl rand -base64 32` |
| `LIBRARY_NAME` | `Library` | |
| **Signing in** | | |
| `OIDC_ISSUER_URL` | Required | Exactly as the provider writes it |
| `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` * | Required | |
| `OIDC_SCOPES` | `openid profile email` | Many providers only send groups if this includes `groups` |
| `OIDC_GROUPS_FROM` | `id_token` | Or `userinfo` |
| `OIDC_GROUPS_POINTER` | `/groups` | Where the groups are in there, as a JSON pointer, such as `/realm_access/roles` |
| `OIDC_USERS_GROUP` | `library_users` | |
| `OIDC_LIBRARIANS_GROUP` | `library_librarians` | |
| `OIDC_GROUP_RECHECK_SECS` | `3600` | How old groups can be before the provider is asked again |
| `OIDC_GROUP_MAX_SECS` | `86400` | How old they can be while it doesn't answer |
| `OIDC_API_AUDIENCE` | Unset | Accepts access tokens for this audience |
| `OIDC_NATIVE_CLIENTS` | Unset | Client IDs of reading apps, separated by spaces |
| `SESSION_DAYS` | `14` | |
| `READER_PAIRING` | `false` | Lets people make passwords for reading apps |
| `DEVICE_UNUSED_DAYS` | `365` | |
| **Files** | | |
| `S3_BUCKET` | Unset | Turns digital editions on |
| `AWS_ENDPOINT_URL` | AWS | For other services |
| `AWS_REGION` | `us-east-1` | |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` * | | The other ways in which AWS gives workloads credentials work too |
| `S3_PATH_STYLE` | `true` with an endpoint | Whether the bucket is in the path instead of the host name |
| `S3_ENCRYPTION` | `AES256` | `aws:kms`, or `none` if the service encrypts by itself |
| `DOWNLOAD_LINK_SECS` | `300` | At most 300 |
| `UPLOAD_FORM_SECS` | `3600` | |
| `MAX_BOOK_BYTES`, `MAX_COVER_BYTES` | 512 MB, 15 MB | For larger books, also raise ClamAV's limits |
| `PROCESSOR_URL` | Unset | Where `server processor` is. Without it, the worker checks files in a process of its own |
| `CLAMD_ADDRESS` | Unset | Such as `clamav:3310` |
| `EPUBCHECK` | Unset | For the processor: the command to run, such as `java -jar /epubcheck.jar` |
| `PROCESSOR_ADDR` | `0.0.0.0:3001` | For the processor |
| **Finding digital editions** | | |
| `ACQUIRE_ON_PUBLISH` | `true` | |
| `ACQUIRE_DAILY_AT` | `03:00` | In UTC. Librarians can change this and the next one, up to the limit here |
| `ACQUIRE_DAILY_BYTES` | 2 GB | |
| `ACQUIRE_JITTER_MINUTES` | `30` | |
| `ACQUIRE_FORMATS` | `epub pdf txt` | The ones to prefer first |
| `ACQUIRE_SOURCES` | `gutenberg lc_open_access` | |
| `GUTENBERG_MIRROR` | Unset | |
| `GUTENBERG_CATALOG` | gutenberg.org's | |
| `METADATA_CONTACT` | Unset | An email address or URL, sent with lookups. Some sources then allow more |
| **Backups**, for the worker | | |
| `BACKUP_BUCKET` | Unset | Turns them on |
| `BACKUP_KEY` * | Required | 32 bytes in Base64 |
| `BACKUP_ACCESS_KEY_ID`, `BACKUP_SECRET_ACCESS_KEY` * | Required | |
| `BACKUP_ENDPOINT_URL`, `BACKUP_REGION`, `BACKUP_PATH_STYLE` | | Like those for files |
| `BACKUP_KEEP_DAYS` | `30` | |
| **Serving** | | |
| `HOST`, `PORT` | `127.0.0.1`, `3000` | The Docker image sets `0.0.0.0` |
| `TRUSTED_PROXIES` | Unset | Networks whose `X-Forwarded-For` is believed, such as `10.0.0.0/8` |
| `HSTS_INCLUDE_SUBDOMAINS` | `false` | Only if all of them support HTTPS. Browsers remember it for a year |
| `REQUEST_TIMEOUT_SECS` | `30` | |
| `SHUTDOWN_TIMEOUT_SECS` | `7` | Keep it below your platform's limit, which is 10 for `docker stop` |
| `DATABASE_POOL_SIZE` | `10` | For each process |
| `DATABASE_POOL_TIMEOUT_SECS` | `5` | At most 5/6 of `REQUEST_TIMEOUT_SECS` |
| `DATABASE_STATEMENT_TIMEOUT_SECS` | 5/6 of `REQUEST_TIMEOUT_SECS` | |
| `MIGRATION_WAIT_TIMEOUT_SECS` | `3600` | How long to wait for another process that migrates |
| `MIGRATION_LOCK_TIMEOUT_SECS`, `MIGRATION_STATEMENT_TIMEOUT_SECS` | `10`, `300` | For each statement of a migration |
| `SECURITY_CONTACT`, `SECURITY_CONTACT_EXPIRES` | Unset | A `mailto:`, `https://` or `tel:` address, and a date |
| `LOG_FORMAT` | `text` | `json` in the Docker image |
| `RUST_LOG` | `info,tower_http=debug` | [Filters](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html) |
| `SENTRY_DSN` *, `SENTRY_TRACES_SAMPLE_RATE`, `SENTRY_TRUST_INCOMING_TRACES`, `SENTRY_ENVIRONMENT`, `SENTRY_RELEASE` | | See [Sentry](#sentry) |
