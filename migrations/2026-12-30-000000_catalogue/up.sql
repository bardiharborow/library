-- Shaped like BIBFRAME 2.0: a Work is the content, and an Instance is one publication of it.
-- Empty text means unknown.
CREATE EXTENSION IF NOT EXISTS unaccent;

CREATE TABLE works (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title TEXT NOT NULL CHECK (title <> ''),
    subtitle TEXT NOT NULL DEFAULT '',
    -- An ISO 639-2 code, as used by MARC
    language TEXT NOT NULL DEFAULT '',
    summary TEXT NOT NULL DEFAULT '',
    lcc TEXT NOT NULL DEFAULT '',
    ddc TEXT NOT NULL DEFAULT '',
    -- Where each field's value came from, such as {"title": "loc"}
    sources JSONB NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE instances (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    work_id BIGINT NOT NULL REFERENCES works,
    responsibility TEXT NOT NULL DEFAULT '',
    edition TEXT NOT NULL DEFAULT '',
    publisher TEXT NOT NULL DEFAULT '',
    place TEXT NOT NULL DEFAULT '',
    published TEXT NOT NULL DEFAULT '',
    extent TEXT NOT NULL DEFAULT '',
    -- An RDA carrier type code, such as nc for a volume
    carrier TEXT NOT NULL DEFAULT '',
    series TEXT NOT NULL DEFAULT '',
    sources JSONB NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ON instances (work_id);

CREATE TABLE identifiers (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    instance_id BIGINT NOT NULL REFERENCES instances ON DELETE CASCADE,
    scheme TEXT NOT NULL,
    value TEXT NOT NULL,
    UNIQUE (instance_id, scheme, value)
);
CREATE INDEX ON identifiers (scheme, value);

CREATE TABLE agents (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('person', 'organization', 'meeting')),
    name TEXT NOT NULL,
    uri TEXT NOT NULL DEFAULT '',
    UNIQUE (kind, name)
);

CREATE TABLE contributions (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    work_id BIGINT NOT NULL REFERENCES works ON DELETE CASCADE,
    agent_id BIGINT NOT NULL REFERENCES agents,
    -- A MARC relator code, such as aut
    role TEXT NOT NULL,
    UNIQUE (work_id, agent_id, role)
);
CREATE INDEX ON contributions (agent_id);

CREATE TABLE subjects (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- A MARC subject source code, such as lcsh
    scheme TEXT NOT NULL,
    term TEXT NOT NULL,
    uri TEXT NOT NULL DEFAULT '',
    UNIQUE (scheme, term)
);

CREATE TABLE work_subjects (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    work_id BIGINT NOT NULL REFERENCES works ON DELETE CASCADE,
    subject_id BIGINT NOT NULL REFERENCES subjects,
    UNIQUE (work_id, subject_id)
);
CREATE INDEX ON work_subjects (subject_id);

-- Records from other catalogues, exactly as received
CREATE TABLE source_records (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    instance_id BIGINT NOT NULL REFERENCES instances ON DELETE CASCADE,
    source TEXT NOT NULL,
    source_key TEXT NOT NULL,
    format TEXT NOT NULL,
    body TEXT NOT NULL,
    fetched_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (instance_id, source, source_key)
);

-- Kept up to date by catalogue::store, and left out of src/schema.rs
CREATE TABLE work_search (
    work_id BIGINT PRIMARY KEY REFERENCES works ON DELETE CASCADE,
    document TSVECTOR NOT NULL
);
CREATE INDEX ON work_search USING gin (document);
