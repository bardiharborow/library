-- Things that happened, recorded with the change itself. Jobs follow from them.
CREATE TABLE events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    key text NOT NULL UNIQUE,
    kind text NOT NULL,
    subject text NOT NULL,
    revision bigint,
    at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE jobs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL,
    payload jsonb NOT NULL,
    state text NOT NULL DEFAULT 'queued' CHECK (state IN
        ('queued', 'running', 'retry_wait', 'done', 'partial', 'failed', 'canceled')),
    -- At most one job with the same key waits at a time.
    dedupe_key text,
    -- Set if something changed while the job ran, so that it runs again.
    again boolean NOT NULL DEFAULT false,
    attempts integer NOT NULL DEFAULT 0,
    -- Grows with each lease, so that a worker that lost its lease can't commit.
    fence bigint NOT NULL DEFAULT 0,
    due_at timestamptz NOT NULL DEFAULT now(),
    lease_until timestamptz,
    result jsonb,
    reason text NOT NULL DEFAULT '',
    correlation_id uuid NOT NULL DEFAULT gen_random_uuid(),
    created_by uuid REFERENCES users (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz
);
CREATE UNIQUE INDEX jobs_outstanding ON jobs (dedupe_key)
    WHERE state IN ('queued', 'running', 'retry_wait');
CREATE INDEX jobs_due_idx ON jobs (due_at) WHERE state IN ('queued', 'running', 'retry_wait');

-- Schedules, and how far long scans have got
CREATE TABLE schedules (
    name text PRIMARY KEY,
    last_started timestamptz,
    last_finished timestamptz,
    high_water text NOT NULL DEFAULT ''
);

-- Shared by every process, so that together they respect each provider's limits
CREATE TABLE providers (
    id text PRIMARY KEY,
    enabled boolean NOT NULL DEFAULT true,
    next_at timestamptz NOT NULL DEFAULT '-infinity',
    blocked_until timestamptz,
    blocked_reason text NOT NULL DEFAULT '',
    last_success timestamptz,
    last_failure timestamptz,
    last_error text NOT NULL DEFAULT ''
);
INSERT INTO providers (id) VALUES ('openlibrary'), ('lc'), ('lc_catalog'), ('wikidata'), ('gutenberg'), ('lc_open_access');

CREATE TABLE provider_cache (
    provider text NOT NULL,
    query text NOT NULL,
    schema_version integer NOT NULL,
    records jsonb NOT NULL,
    fetched_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    PRIMARY KEY (provider, query, schema_version)
);

-- What each source answered to a lookup
CREATE TABLE lookup_sources (
    job_id uuid NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    provider text NOT NULL,
    state text NOT NULL CHECK (state IN
        ('pending', 'matched', 'no_match', 'retry_wait', 'failed', 'skipped')),
    reason text NOT NULL DEFAULT '',
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (job_id, provider)
);

CREATE TABLE lookup_proposals (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    job_id uuid NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    provider text NOT NULL,
    position integer NOT NULL,
    source_record_id uuid REFERENCES source_records (id) ON DELETE SET NULL,
    -- `instance` or `work`: what the result describes
    level text NOT NULL,
    -- Why the match is believed
    basis text NOT NULL,
    record jsonb NOT NULL,
    -- Set if the source was asked about a work that is there already. Someone has to look at it.
    work_id text REFERENCES entities (id),
    resolved_at timestamptz
);
CREATE INDEX lookup_proposals_open_idx ON lookup_proposals (work_id) WHERE resolved_at IS NULL;
CREATE INDEX lookup_proposals_job_idx ON lookup_proposals (job_id);

-- Fields that no source may fill or propose anything for. Those that someone empties are added here.
CREATE TABLE field_locks (
    entity_id text NOT NULL REFERENCES entities (id),
    field text NOT NULL,
    locked_by uuid REFERENCES users (id) ON DELETE SET NULL,
    locked_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (entity_id, field)
);
