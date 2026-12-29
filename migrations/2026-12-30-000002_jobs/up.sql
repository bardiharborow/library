CREATE TABLE jobs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    payload JSONB NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued' CHECK (state IN ('queued', 'running', 'done', 'failed')),
    result JSONB,
    error TEXT NOT NULL DEFAULT '',
    attempts INTEGER NOT NULL DEFAULT 0,
    -- When to try next. While a job is running, when to assume that its worker died.
    run_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ON jobs (run_at) WHERE state IN ('queued', 'running');

-- Answers from metadata sources, so that repeated lookups don't burden them
CREATE TABLE lookup_cache (
    source TEXT NOT NULL,
    query TEXT NOT NULL,
    candidates JSONB NOT NULL,
    fetched_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (source, query)
);

-- Spaces out requests to each source across all instances of the app
CREATE TABLE source_limits (
    source TEXT PRIMARY KEY,
    next_at TIMESTAMPTZ NOT NULL
);
