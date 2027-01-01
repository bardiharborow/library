# Library

A self-hosted library catalogue for physical and digital books, built with
[axum](https://docs.rs/axum), [Diesel](https://diesel.rs) and Postgres.

- People sign in through your own OpenID Connect provider.
- Descriptions come from the Library of Congress, Open Library, Wikidata, MARCXML files and the EPUBs
  themselves. You choose what to keep, field by field.
- Physical copies can be lent, returned, renewed and put on hold.
- Digital files stay in an S3 bucket. Uploads and downloads go straight to it, not through the app.
- Covers come from e-books, Open Library or your own pictures.
- E-reader apps can browse and download through OPDS 2.0.
- AI assistants can search the catalogue through the Model Context Protocol.

## Start

```sh
cp .env.example .env
docker compose up -d --wait
cargo run
```

Open <http://localhost:3000>, and sign in as `librarian@example.com` or `member@example.com`, with the
password `password`. To add a book, choose "Files", then "Upload a file". You can also add it to
the development bucket yourself, then choose "Files" and scan:

```sh
curl -T book.epub --aws-sigv4 aws:amz:us-east-1:s3 -u library:library-secret \
  http://localhost:8333/books/
```

## Signing in

Register the app with your provider as a confidential web client that uses the authorization code flow, with
the redirect URI `<PUBLIC_URL>/auth/callback`. It uses PKCE.

Anyone your provider lets sign in to this client becomes a member, so restrict that there if you need to.
Members can search, download, renew loans and place holds. Librarians can also edit the catalogue
and lend. They are those whose ID token has `OIDC_LIBRARIAN_VALUE` in the claim
`OIDC_LIBRARIAN_CLAIM`, either as its value or in a list. Many providers only send `groups` if
`OIDC_SCOPES` includes it. The claim can also be `email`, if the provider has verified the address.

Roles are read at sign-in, so a change at the provider takes effect when the session ends, after
`SESSION_DAYS` at most. App passwords for e-readers and assistants don't end with the session. To shut someone
out at once, delete their row in `users`, or their rows in `sessions` and `app_passwords` if they
have loans. Signing out ends the session here, not at the provider.

## Catalogue

The tables follow [BIBFRAME 3](https://www.loc.gov/bibframe/), but are ordinary tables in Postgres and not
linked data:

| BIBFRAME | Tables |
| --- | --- |
| Hub, which translations and other versions of a work share | `hubs` |
| Work, with its titles, languages and content types | `works` |
| Instance (edition), with its own title if it isn't the work's | `instances` |
| Item (copy) | `items` |
| Electronic locator | `digital_files` |
| Contribution and agent, to a work or only to one edition | `contributions`, `agents` |
| Subject and genre | `subjects`, `work_subjects` |
| Classification | `classifications` |
| Relation to another work, which doesn't have to be in the library | `relations` |
| Provision activity, such as publication or distribution | `provision_activities` |
| Series, with the edition's number in it | `series`, `instance_series` |
| Identifier, with its qualifier and whether it is invalid | `identifiers` |
| Admin metadata, such as where a record came from | `source_records`, and `sources` of works and instances |

Works with the same original title and main contributor share a hub. A work's page lists
the other versions, and related works in both directions. Notes, tables of contents and
intended audiences aren't kept, and there is no export as BIBFRAME.

Other standards are used where they fit:

| What | Standard |
| --- | --- |
| Import and export | MARC 21, as MARCXML |
| Roles, such as author | [MARC relators](https://www.loc.gov/marc/relators/) |
| Content, such as text | [RDA content types](https://www.loc.gov/standards/valuelist/rdacontent.html) |
| Carriers, such as volume | [RDA carrier types](https://www.loc.gov/standards/valuelist/rdacarrier.html) |
| Languages | ISO 639-2 |
| Subjects and classes | Any scheme, such as LCSH, with LCC and DDC |

Lookups ask the Library of Congress ([SRU](https://www.loc.gov/standards/sru/)),
[Open Library](https://openlibrary.org/developers/api) and
[Wikidata](https://www.wikidata.org/wiki/Wikidata:Data_access). Answers are kept in Postgres, and requests are
spaced out across all instances of the app to respect each service's limits. The catalogue remembers where each value
came from, and lookups never replace what you typed unless you choose so. Imports skip records that
are already in the catalogue.

Wikidata has few editions, so it often finds nothing by ISBN or LCCN, but it knows many works by title.
For a work without an edition, it only fills in what all editions share, such as the author and
subjects. It needs several requests for each lookup, and allows 10 a minute, or 200 if you set
`METADATA_CONTACT`. Without that, lookups can take half a minute longer.

### People

Catalogues write names as “Austen, Jane, 1775-1817”. Pages show “Jane Austen”, and add the dates if
someone else has the same name. Names that can't be turned around safely stay as they are. Librarians
can choose another name on the person's page, and merge duplicates there. It suggests people with
the same authority record, or the same name unless their dates or records differ. Later imports with
a merged name use the person it was merged into.

### Covers

Each edition can have a cover. It comes from the EPUB that is added to it, from Open Library if you
choose so in a lookup, or from a picture that a librarian uploads on the work's page. A scan never
replaces a cover from elsewhere, only one from an earlier version of the same file.

Covers are kept in Postgres, so they need no bucket. They are turned into JPEGs of at most 600 × 900
pixels, usually well under 200 kB. Covers from Open Library are downloaded in the background, from
`covers.openlibrary.org` and `archive.org`, and appear a few seconds later.

EPUBs that were found before the app had covers are read again at the next scan.

Books without a cover are shown with one that is drawn from their title. It isn't kept, and e-reader
apps don't get it.

### Deleting

Librarians can delete a work on its page, and an edition or a copy on the page where it is edited.
This can't be undone. Works and editions can only be deleted once they have no copies, and a copy
only while it isn't on loan. Deleting a copy deletes its past loans too, so mark copies that the
library once had as withdrawn instead. An edition's digital files stay in the bucket, and wait for
review under "Files". People, subjects and series aren't deleted, but are no longer shown if no work has
them. Works that are related to a deleted one still have its title.

### Sources

To add a source, implement `MetadataSource` in `crates/library/src/sources.rs`, and list it in
`crates/library/src/state.rs`.

Lookups, imports and scans run as jobs in Postgres. Any instance can run them, and one that was
interrupted is started again.

## Lending

Copies are lent and returned at the desk, by barcode. People can be chosen there once they have signed
in. A returned copy is set aside for whoever has waited longest, for `PICKUP_DAYS`, and
then for the next person. Loans can't be renewed while someone is waiting. Dates are in UTC.
There are no fines and no reminders.

## Digital files

Set `S3_BUCKET`, and the usual `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` and `AWS_REGION`. For other
S3-compatible services, also set `AWS_ENDPOINT_URL`. The app needs `s3:ListBucket` and
`s3:GetObject`, `s3:PutObject` for uploads, and `s3:DeleteObject` for deleting files.

Librarians can upload files of up to 5 GB under "Files". The app signs a form, and the browser sends it
to the bucket, which then sends the browser back to start a scan. The bucket needs no CORS settings, but
the service must support [`POST` uploads](https://docs.aws.amazon.com/AmazonS3/latest/API/RESTObjectPOST.html).
Cloudflare R2 doesn't, so add files there in another way. Uploads go to a new folder under `uploads/`
each time, so they never replace a file. If the bucket refuses one, the browser shows the bucket's own
error.

A file can also be uploaded for one edition, from its work's page. It is then added to that edition
whatever its type or ISBN. The folder has the edition's ID, `uploads/edition-<id>/`, so a scan
adds the file too if the browser never came back.

Files are also found when a librarian starts a scan. EPUB, PDF and other e-book and audiobook formats are
listed. An EPUB with the ISBN of one instance is added to it, and others wait for review under "Files".
Files that are gone from the bucket are hidden, not deleted from the catalogue.

Librarians can delete a file from its work's page or from "Files". This deletes it from the bucket too, or
the next scan would find it again. To keep it there, choose "Ignore" under "Files" instead.

Downloads redirect to a signed link that works for 5 minutes, so browsers must be able to reach the
endpoint. Every member can download every file, and nothing limits copying.

## E-readers

Add `<PUBLIC_URL>/opds` to an app that supports OPDS 2.0. These apps can't sign in through a provider, so
create an app password on your account page, and use it with any username. Only digital books are listed.

## AI assistants

Assistants that support the [Model Context Protocol](https://modelcontextprotocol.io) can search the
catalogue, see which copies and files there are, and list their user's own loans and holds. They can't
change anything.

Create an app password on your account page, and add `<PUBLIC_URL>/mcp` as a streamable HTTP server with the
password as a bearer token. In Claude Code, for example:

```sh
claude mcp add --transport http library <PUBLIC_URL>/mcp --header "Authorization: Bearer <password>"
```

Assistants that can only sign in through OAuth aren't supported. Whatever an assistant looks up is sent to
the company that runs it, including loans and holds. Librarians' assistants also see barcodes and withdrawn
copies.

The tools are in `crates/library/src/routes/mcp.rs`.

## Database

Migrations in `crates/library/migrations/` are built into the binary and run at startup. A lock stops
several instances from running them at once.

To change the schema, install the [Diesel CLI](https://diesel.rs/guides/getting-started), then:

```sh
cd crates/library
diesel migration generate add_users   # then edit up.sql and down.sql
diesel migration run                  # also regenerates src/schema.rs
```

`cargo test` needs a running Postgres and uses `DATABASE_URL`, from the environment or `.env`.
Use a dedicated test database. Tests apply pending migrations and normally roll back their
changes. The test of concurrent loans commits its data and deletes it afterward. No test needs the
network: they use saved responses and stand-ins for the other services.

Every record's `id` is a random UUID, which URLs use too. It says nothing about the order, so sort by
`created_at` or `position`.

The first migration creates the `unaccent` extension, which comes with Postgres. The user needs the
`CREATE` privilege on the database.

Database connections use TLS if the server supports it. Add `?sslmode=require` to `DATABASE_URL` to
refuse to connect without it, which you should do unless you trust the network, or
`?sslmode=disable` to turn it off. Other modes, such as `verify-full`, aren't supported, but the
server's certificate and host name are always checked, even without `sslmode`. The certificate must
come from an authority that the system trusts. For a private one, such as Amazon RDS uses, put its PEM
file in a folder of its own, and set `SSL_CERT_DIR` to the system's folder and that one, such as
`/etc/ssl/certs:/etc/ssl/database`. This replaces the default list, including for sign-in and other
HTTPS requests, which is why it needs both. In Kubernetes, mount the folder with the chart's
`volumes` and `volumeMounts`.

Connect to Postgres directly, or through a pooler in session mode. Transaction mode, such as in
PgBouncer, doesn't keep `SET statement_timeout` or the migration lock with the connection that
asked for them, so one request's short time limit could cancel another's queries.

## Mutation testing

[cargo-mutants](https://mutants.rs) finds gaps in the tests. It makes small changes to the code,
such as replacing a function's body, and lists the ones that no test notices.

```sh
cargo install --locked cargo-mutants   # or: brew install cargo-mutants
cargo mutants -j2                      # everything
cargo mutants -f config.rs             # one file
cargo mutants --iterate                # skip those already caught
```

Like `cargo test`, it needs a running Postgres. Results are saved in `mutants.out/`, and settings
are in `.cargo/mutants.toml`. On pull requests, CI tests only the code that changed, and fails if
a change goes unnoticed. If a mutant isn't worth a test, add it to `exclude_re` in the settings.

## Sentry

Set `SENTRY_DSN` to turn on reporting. Without it, nothing is sent. Sentry then receives:

- `AppError::Internal` errors, with their causes
- panics
- database outages, canceled queries and request timeouts, except while a client is still sending
  a body
- anything logged with `tracing::error!`
- errors that stop the server, except invalid settings
- request timings, if `SENTRY_TRACES_SAMPLE_RATE` is above 0
- browser reports of Content Security Policy violations

Reports include the full URL, most request headers, and the server's hostname and OS details,
but not request bodies. `Authorization`, `Cookie` and a few other well-known sensitive headers
are left out. **Query strings are sent**, which include
searches and the one-time code of each sign-in. That code can't be used without the client secret
and the browser's cookie. Don't put other secrets in query strings, custom headers or error messages.

To see where a request spends its time, add `#[tracing::instrument(skip_all)]` to functions you
want timed. Without `skip_all`, their arguments are sent too.

By default, `SENTRY_TRACES_SAMPLE_RATE` applies whatever the caller asks for. If only your own
services can reach the app, set `SENTRY_TRUST_INCOMING_TRACES=true` to follow the sampling
decision in their `sentry-trace` headers, so that traces across services are complete. On a public
server, this would let anyone use up your Sentry quota.

## Security headers

Every response gets these headers, set in `crates/library/src/security.rs`. A handler can replace any of them by
setting its own.

| Header | Default | When to change it |
| --- | --- | --- |
| `Content-Security-Policy` | Blocks everything. Pages allow their own style sheet, icon and forms, and the upload page the bucket | A page needs more |
| `X-Content-Type-Options` | `nosniff` | Never |
| `Cache-Control` | `no-store` | A response is safe to cache |
| `Cross-Origin-Resource-Policy` | `same-origin` | Other sites embed a response, such as an image |
| `Strict-Transport-Security` | `max-age=31536000` | Your proxy already sets it, or all subdomains support HTTPS and you want to include them |
| `Cross-Origin-Opener-Policy` | `same-origin-allow-popups` | Other sites open your page in a popup and need to talk to it, such as for sign-in |
| `Referrer-Policy` | `strict-origin-when-cross-origin` | Other sites shouldn't even see your origin |
| `Permissions-Policy` | Blocks camera, location and microphone | A page uses one of them |

The last three only affect HTML pages.

**Browsers remember `Strict-Transport-Security` for a year.** Once they have seen it over HTTPS, they
refuse to use plain HTTP for that host.

Pages have no scripts, and their policy, in `crates/library/src/routes/pages.rs`, blocks all of them. If you add
one, allow it with a nonce, as described at `security::content_security_policy`.

Requests that change something must have an `Origin` header that matches `PUBLIC_URL`, so that other
sites can't submit forms.

## security.txt

Set `SECURITY_CONTACT` and `SECURITY_CONTACT_EXPIRES` to tell security researchers where to report
vulnerabilities, at `/.well-known/security.txt`
([RFC 9116](https://www.rfc-editor.org/rfc/rfc9116)). Without them, that path is a 404.

Researchers shouldn't trust the file after the expiry date, which the RFC recommends keeping less
than a year away. From 30 days before, the app logs an error at startup and then daily, which also goes to Sentry if it is on. Check that
the contact still works, then set a later date. An expired file is still served.

To add fields such as `Policy`, update `SecurityTxt` and its `Display` implementation in
`crates/library/src/security_txt.rs`. Add any new environment settings to
`crates/library/src/config.rs`.

## Layout

This is a Cargo workspace. The app is in `crates/library/`, and `src/`, `templates/` and `tests/` below are
in there. Commands such as `cargo run` and `cargo test` only cover the app, unless you add `--workspace`.

`crates/bibframe_diesel/` has BIBFRAME 3 as Postgres tables and Diesel models. The app doesn't use it yet.
Unlike the app, it needs libpq. See [its README](crates/bibframe_diesel/README.md).

| Path | Purpose |
| --- | --- |
| `src/main.rs` | Startup and graceful shutdown |
| `src/routes/` | One module per feature; `mod.rs` combines them and adds middleware |
| `src/db.rs` | Connection pool and migrations |
| `src/schema.rs` | Tables, generated by the Diesel CLI |
| `src/state.rs` | Shared state, such as the database pool |
| `src/error.rs` | `AppError`, which turns failures into responses |
| `src/extract.rs` | Extractors that reject bad input with `AppError` |
| `src/auth.rs`, `src/oidc.rs` | Sessions, roles, app passwords and signing in |
| `src/catalogue/` | Records, MARC, EPUB metadata, and saving and finding them |
| `src/sources.rs` | Where lookups search |
| `src/circulation.rs` | Lending rules |
| `src/files.rs` | The bucket |
| `src/jobs.rs` | Work done in the background |
| `templates/` | Pages and their style sheet |
| `src/config.rs` | Settings from the environment |
| `src/security.rs` | Security headers, including the Content Security Policy |
| `src/security_txt.rs` | Settings and expiry reports for `security.txt` |
| `src/telemetry.rs` | Logging setup, and the request details added to log lines |
| `src/reporting.rs` | Sentry setup, request tracking, and which log events are sent |
| `tests/api.rs`, `tests/db.rs` | Tests of timeouts, errors, headers and the database pool |
| `tests/sign_in.rs` | Tests of signing in, and of the role that each route needs |
| `tests/catalogue.rs`, `tests/circulation.rs`, `tests/files.rs` | Tests of each part |
| `tests/common/` | Helpers shared by the tests |
| `dev/` | Settings for the services in `compose.yaml` |
| `chart/` | Helm chart |

## Configuration

In development, these can also go in `.env`.

| Variable | Default | |
| --- | --- | --- |
| `DATABASE_URL` | Required | For example, `postgres://user:password@host/database?sslmode=require` |
| `PUBLIC_URL` | Required | Where browsers reach the app, such as `https://library.example.com`. Without a path |
| `OIDC_ISSUER_URL` | Required | Exactly as the provider writes it |
| `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` | Required | |
| `OIDC_SCOPES` | `openid profile email` | Separated by spaces |
| `OIDC_LIBRARIAN_CLAIM` | `groups` | See [Signing in](#signing-in) |
| `OIDC_LIBRARIAN_VALUE` | `librarian` | |
| `SESSION_DAYS` | `7` | How long a sign-in lasts |
| `LOAN_DAYS` | `21` | |
| `MAX_RENEWALS` | `2` | |
| `PICKUP_DAYS` | `7` | How long a copy is set aside for someone |
| `METADATA_CONTACT` | Unset | An email address or URL, sent with lookups. Open Library and Wikidata then allow more requests |
| `S3_BUCKET` | Unset | Turns on digital files. See [Digital files](#digital-files) |
| `S3_PREFIX` | Unset | Only use files under this path |
| `AWS_*` | | Read if `S3_BUCKET` is set. `AWS_ALLOW_HTTP=true` allows an endpoint without TLS |
| `DATABASE_POOL_SIZE` | `10` | Maximum connections per instance |
| `HOST` | `127.0.0.1` | The Docker image sets `0.0.0.0` |
| `PORT` | `3000` | |
| `REQUEST_TIMEOUT_SECS` | `30` | HTTP deadline in seconds. Expired requests return status 503 |
| `DATABASE_POOL_TIMEOUT_SECS` | `5`, or 5/6 of `REQUEST_TIMEOUT_SECS` if that is shorter | Maximum wait for a pooled connection or the initial migration connection |
| `DATABASE_STATEMENT_TIMEOUT_SECS` | 5/6 of `REQUEST_TIMEOUT_SECS` | Limit per pooled SQL statement, 25 seconds by default. Handlers also apply the remaining HTTP budget |
| `MIGRATION_WAIT_TIMEOUT_SECS` | `3600` | Maximum wait at startup for another instance to finish migrating. Keep it longer than your slowest migrations |
| `MIGRATION_LOCK_TIMEOUT_SECS` | `10` | Maximum wait for each PostgreSQL lock during migrations that run in a transaction |
| `MIGRATION_STATEMENT_TIMEOUT_SECS` | `300` | Limit for each SQL statement during migrations that run in a transaction |
| `SHUTDOWN_TIMEOUT_SECS` | `7` | How long in-flight requests get to finish on shutdown. Keep it a few seconds below your platform's own limit, which is 10 for `docker stop` |
| `LOG_FORMAT` | `text` | `text` or `json`; the Docker image sets `json` |
| `RUST_LOG` | `info,tower_http=debug` | [Filter syntax](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html) |
| `SECURITY_CONTACT` | Unset | Turns on `security.txt`. A `mailto:`, `https://` or `tel:` URI |
| `SECURITY_CONTACT_EXPIRES` | Unset | Required with `SECURITY_CONTACT`. A date such as `2030-01-31`, in UTC |
| `SENTRY_DSN` | Unset | Turns on Sentry |
| `SENTRY_TRACES_SAMPLE_RATE` | `0` | Share of requests to time, from `0` to `1` |
| `SENTRY_TRUST_INCOMING_TRACES` | `false` | `true` lets callers override the sample rate |
| `SENTRY_ENVIRONMENT` | `production` | `development` in debug builds |
| `SENTRY_RELEASE` | `<name>@<version>` | From `crates/library/Cargo.toml` |

Request, pool, statement and migration timeouts accept whole seconds from 1 through 2147483.
A shutdown timeout of zero skips draining. Migration limits apply per statement and lock wait,
so a migration with multiple statements can run longer than either setting. They don't apply to
migrations with `run_in_transaction = false`, such as `CREATE INDEX CONCURRENTLY`, because
stopping one partway can leave an invalid index. Set limits in the migration itself if you need them.

The server generates a fresh `X-Request-Id` for each request and replaces any caller-supplied
value. Use the response header to correlate client reports with server logs.

## Docker

```sh
docker build -t library .
docker run --rm -p 3000:3000 --env-file library.env library
```

Put at least the required settings in `library.env`, without quotes around values.

After the checks pass on `main`, CI publishes the image to the GitHub Container Registry as
`ghcr.io/<owner>/<repository>`, for `linux/arm64` only. Images are tagged `latest` and
`sha-<commit>`, but `latest` only moves to a commit that is still the newest on `main`. Deploy the
`sha-` tag to pin an exact version.

## Kubernetes

The Helm chart in `chart/` runs the published image on Kubernetes 1.30 or later, on arm64 nodes. It
doesn't include Postgres. CI publishes the chart after the image, as
`oci://ghcr.io/<owner>/<repository>/app`. Each chart version installs the image built from the
same commit. Put `DATABASE_URL`, `OIDC_CLIENT_SECRET`, and `SENTRY_DSN` and the bucket's credentials if
you use them, in a Secret, and the other settings under `env` in a values file:

```sh
kubectl create secret generic my-app --from-literal=DATABASE_URL=postgres://... \
  --from-literal=OIDC_CLIENT_SECRET=...
helm upgrade --install my-app oci://ghcr.io/<owner>/<repository>/app --values values.yaml
```

```yaml
existingSecret: my-app
env:
  PUBLIC_URL: https://library.example.com
  OIDC_ISSUER_URL: https://id.example.com
  OIDC_CLIENT_ID: library
```

This installs the latest version. To pin one, add `--version 0.1.<run>`, where `<run>` is the number
of the CI run that published it. If the package is private, run `helm registry login ghcr.io` first.
To install from a checkout instead, use `chart` in place of the URL, and set `image.repository` and
`image.tag`.

`chart/values.yaml` lists everything you can change. If the image is
private, create a registry Secret and set `imagePullSecrets`.

To expose the app through the [Gateway API](https://gateway-api.sigs.k8s.io/), enable `httpRoute`,
which is off by default. It attaches to a Gateway that you already have, and TLS is configured there:

```yaml
httpRoute:
  enabled: true
  parentRefs:
    - name: my-gateway
      namespace: gateways
      sectionName: https
  hostnames: [example.com]
```

- Pods don't notice when the Secret changes. Run `kubectl rollout restart deployment/my-app`.
- New pods run migrations while old ones still serve requests, so each migration must work with
  the previous version of the code.
- If migrations can take more than an hour, raise `startupTimeoutSeconds`, or they are interrupted.
  Raise `MIGRATION_WAIT_TIMEOUT_SECS` too.
- A pod that is deleted while it runs a migration, such as by another deploy, is killed after
  `terminationGracePeriodSeconds`. Raise it if you have slow migrations. A killed
  `CREATE INDEX CONCURRENTLY` can leave an index behind without recording the migration, and then
  new pods fail to start until you drop the index.
- If you raise `SHUTDOWN_TIMEOUT_SECS`, raise `terminationGracePeriodSeconds` to match.
