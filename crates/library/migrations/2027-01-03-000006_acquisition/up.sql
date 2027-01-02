-- A digital edition that the library wants
CREATE TABLE targets (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    work_id text NOT NULL REFERENCES entities (id),
    -- An ISO 639-2 code. Empty while the work's language is unknown.
    language text NOT NULL,
    -- Only this edition will do, such as `gutenberg:158`
    edition text NOT NULL DEFAULT '',
    -- In order of preference
    formats text[] NOT NULL,
    -- Whether to go on after the first usable file, until every format is there
    complete boolean NOT NULL DEFAULT false,
    state text NOT NULL DEFAULT 'queued' CHECK (state IN ('queued', 'matching', 'preflight',
        'fetching', 'quarantined', 'verified', 'published', 'satisfied', 'no_match', 'needs_review',
        'suppressed', 'retry_wait', 'blocked', 'failed', 'withdrawn')),
    step text NOT NULL DEFAULT '',
    reason text NOT NULL DEFAULT '',
    checked_at timestamptz,
    next_at timestamptz,
    -- The sources as they were when last checked
    snapshots jsonb NOT NULL DEFAULT '{}',
    input_revision bigint,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (work_id, language, edition)
);
CREATE INDEX targets_state_idx ON targets (state, id);

-- One attempt to get one file
CREATE TABLE acquisitions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    target_id uuid NOT NULL REFERENCES targets (id),
    provider text NOT NULL,
    source_edition text NOT NULL,
    media_type text NOT NULL,
    source_revision text NOT NULL,
    policy text NOT NULL,
    state text NOT NULL,
    reason text NOT NULL DEFAULT '',
    evidence jsonb NOT NULL,
    reserved_bytes bigint NOT NULL DEFAULT 0,
    actual_bytes bigint,
    object_key text,
    s3_version text,
    sha256 bytea,
    report jsonb,
    asset_id text REFERENCES assets (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE NULLS NOT DISTINCT (target_id, provider, source_edition, media_type, source_revision, policy)
);

-- The story of a work's digital editions, for its timeline
CREATE TABLE target_events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    target_id uuid NOT NULL REFERENCES targets (id),
    at timestamptz NOT NULL DEFAULT now(),
    state text NOT NULL,
    summary text NOT NULL,
    detail jsonb NOT NULL DEFAULT '{}',
    -- Missing if the app decided by itself
    actor uuid REFERENCES users (id) ON DELETE SET NULL
);
CREATE INDEX target_events_idx ON target_events (target_id, id);

-- Candidates that a librarian has to choose from, and what they chose
CREATE TABLE candidates (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    target_id uuid NOT NULL REFERENCES targets (id),
    provider text NOT NULL,
    source_edition text NOT NULL,
    title text NOT NULL,
    creators text NOT NULL,
    language text NOT NULL,
    evidence jsonb NOT NULL,
    -- The facts that a decision was based on. It only holds while they are the same.
    facts_digest bytea NOT NULL,
    decision text CHECK (decision IN ('confirmed', 'rejected')),
    decided_by uuid REFERENCES users (id) ON DELETE SET NULL,
    decided_at timestamptz,
    UNIQUE (target_id, provider, source_edition)
);

CREATE TABLE suppressions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    -- `work` blocks every source for a work, `edition` one source edition for every work
    scope text NOT NULL CHECK (scope IN ('work', 'edition')),
    work_id text REFERENCES entities (id),
    provider text,
    source_edition text,
    version integer NOT NULL DEFAULT 1,
    reason text NOT NULL CHECK (reason <> ''),
    starts_at timestamptz NOT NULL DEFAULT now(),
    ends_at timestamptz,
    created_by uuid REFERENCES users (id) ON DELETE SET NULL,
    lifted_by uuid REFERENCES users (id) ON DELETE SET NULL,
    lifted_at timestamptz,
    CHECK ((scope = 'work') = (work_id IS NOT NULL)),
    CHECK ((scope = 'edition') = (provider IS NOT NULL AND source_edition IS NOT NULL))
);
CREATE INDEX suppressions_work_idx ON suppressions (work_id);
CREATE INDEX suppressions_edition_idx ON suppressions (provider, source_edition);
CREATE VIEW current_suppressions AS SELECT * FROM suppressions
WHERE lifted_at IS NULL AND starts_at <= now() AND (ends_at IS NULL OR ends_at > now());

CREATE TABLE transfer_budget (
    day date PRIMARY KEY,
    reserved bigint NOT NULL DEFAULT 0,
    used bigint NOT NULL DEFAULT 0
);

-- Project Gutenberg's offline catalog. Books belong to a snapshot, and one snapshot is current.
CREATE TABLE gutenberg_snapshots (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    source text NOT NULL,
    digest bytea NOT NULL,
    -- What the server calls this version, to ask whether there is a newer one
    etag text NOT NULL DEFAULT '',
    books integer NOT NULL,
    fetched_at timestamptz NOT NULL DEFAULT now(),
    current boolean NOT NULL DEFAULT false
);
CREATE UNIQUE INDEX gutenberg_snapshots_current ON gutenberg_snapshots (current) WHERE current;

CREATE TABLE gutenberg_books (
    snapshot_id uuid NOT NULL REFERENCES gutenberg_snapshots (id) ON DELETE CASCADE,
    number integer NOT NULL,
    title text NOT NULL,
    title_key text NOT NULL,
    languages text[] NOT NULL,
    issued text NOT NULL,
    -- Name, dates and role of each
    creators jsonb NOT NULL,
    subjects text[] NOT NULL,
    -- Address, media type, size and modification time of each
    files jsonb NOT NULL,
    modified text NOT NULL,
    PRIMARY KEY (snapshot_id, number)
);
CREATE INDEX gutenberg_books_title_idx ON gutenberg_books (snapshot_id, title_key);
