-- The RDF dataset. It is the record of every description. The tables of `bibframe_diesel`, which
-- must be migrated first, hold what is currently accepted in a form that is easy to query.
-- Names here are plural, and the other crate's are singular, so they can't clash.

CREATE EXTENSION IF NOT EXISTS unaccent;

CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    issuer text NOT NULL,
    subject text NOT NULL,
    name text NOT NULL,
    email text NOT NULL,
    -- Grants from before this time are refused. Set by "Sign out all devices".
    revoked_before timestamptz NOT NULL DEFAULT '-infinity',
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (issuer, subject)
);

-- IRIs (1), blank nodes (2) and literals (3). Labels of blank nodes are unique in the database.
CREATE TABLE terms (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind smallint NOT NULL CHECK (kind IN (1, 2, 3)),
    value text NOT NULL,
    datatype text,
    language text,
    CHECK (kind = 3 OR (datatype IS NULL AND language IS NULL)),
    CHECK (datatype IS NULL OR language IS NULL)
);
-- Hashed, because long values don't fit in an index.
CREATE UNIQUE INDEX terms_key ON terms (literal_hash(value), kind, datatype, language) NULLS NOT DISTINCT;

CREATE TABLE graphs (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL UNIQUE,
    -- `derived` facts are computed when asked for, and only named here.
    kind text NOT NULL CHECK (kind IN ('accepted', 'source', 'evidence', 'derived')),
    -- The staged import that a source graph came with
    import_id uuid
);
INSERT INTO graphs (name, kind) VALUES
    ('urn:library:graph:accepted', 'accepted'),
    ('urn:library:graph:evidence', 'evidence'),
    ('urn:library:graph:derived', 'derived');

-- One row per commit. What it changed are the quads that it added or removed.
CREATE TABLE revisions (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    created_at timestamptz NOT NULL DEFAULT now(),
    author uuid REFERENCES users (id) ON DELETE SET NULL,
    origin text NOT NULL CHECK (origin IN ('staff', 'import', 'enrichment', 'acquisition', 'system')),
    action text NOT NULL,
    explanation text NOT NULL DEFAULT '',
    profile text NOT NULL,
    undoes bigint REFERENCES revisions (id)
);

-- What the library manages: everything with an address below /id/. IDs are never reused.
CREATE TABLE entities (
    id text PRIMARY KEY,
    iri text NOT NULL UNIQUE,
    kind text NOT NULL CHECK (kind IN
        ('work', 'instance', 'item', 'hub', 'series', 'agent', 'subject', 'location', 'other')),
    state text NOT NULL DEFAULT 'draft' CHECK (state IN ('draft', 'published', 'retired', 'merged')),
    merged_into text REFERENCES entities (id),
    revision bigint NOT NULL REFERENCES revisions (id),
    -- Its row in the tables of `bibframe_diesel`
    resource_id bigint UNIQUE REFERENCES resource (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    published_at timestamptz,
    CHECK ((state = 'merged') = (merged_into IS NOT NULL)),
    CHECK (merged_into <> id)
);
CREATE INDEX entities_kind_idx ON entities (kind, state);
CREATE INDEX entities_merged_into_idx ON entities (merged_into);

CREATE TABLE entity_revisions (
    entity_id text NOT NULL REFERENCES entities (id),
    revision_id bigint NOT NULL REFERENCES revisions (id),
    predecessor bigint REFERENCES revisions (id),
    state_before text,
    state_after text NOT NULL,
    PRIMARY KEY (entity_id, revision_id)
);
CREATE INDEX entity_revisions_revision_idx ON entity_revisions (revision_id);

CREATE TABLE quads (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    graph_id bigint NOT NULL REFERENCES graphs (id),
    subject_id bigint NOT NULL REFERENCES terms (id),
    predicate_id bigint NOT NULL REFERENCES terms (id),
    object_id bigint NOT NULL REFERENCES terms (id),
    -- Whose description this is part of. Source graphs describe things that aren't the library's.
    owner text REFERENCES entities (id),
    added_in bigint NOT NULL REFERENCES revisions (id),
    removed_in bigint REFERENCES revisions (id)
);
CREATE UNIQUE INDEX quads_current ON quads (graph_id, subject_id, predicate_id, object_id)
    WHERE removed_in IS NULL;
CREATE INDEX quads_subject ON quads (subject_id, predicate_id) WHERE removed_in IS NULL;
CREATE INDEX quads_object ON quads (object_id, predicate_id) WHERE removed_in IS NULL;
CREATE INDEX quads_predicate ON quads (predicate_id) WHERE removed_in IS NULL;
CREATE INDEX quads_owner ON quads (owner) WHERE owner IS NOT NULL;
CREATE INDEX quads_added_in ON quads (added_in);
CREATE INDEX quads_removed_in ON quads (removed_in) WHERE removed_in IS NOT NULL;

-- The row of `bibframe_diesel` for each blank node
CREATE TABLE blank_resources (
    term_id bigint PRIMARY KEY REFERENCES terms (id),
    resource_id bigint NOT NULL UNIQUE REFERENCES resource (id) ON DELETE CASCADE
);

-- The library's own structure. An aggregate can embody several works, but is listed under one.
CREATE TABLE instances (
    id text PRIMARY KEY REFERENCES entities (id),
    work_id text NOT NULL REFERENCES entities (id),
    digital boolean NOT NULL DEFAULT false
);
CREATE INDEX instances_work_idx ON instances (work_id);

CREATE TABLE items (
    id text PRIMARY KEY REFERENCES entities (id),
    instance_id text NOT NULL REFERENCES instances (id),
    digital boolean NOT NULL DEFAULT false
);
CREATE INDEX items_instance_idx ON items (instance_id);

-- What a source said, and what it was asked about.
CREATE TABLE source_records (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    provider text NOT NULL,
    kind text NOT NULL,
    external_id text NOT NULL,
    source_iri text NOT NULL DEFAULT '',
    source_revision text NOT NULL DEFAULT '',
    media_type text NOT NULL,
    body text NOT NULL,
    digest bytea NOT NULL,
    retrieved_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider, kind, external_id, digest)
);

CREATE TABLE identity_links (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    provider text NOT NULL,
    kind text NOT NULL,
    external_id text NOT NULL,
    entity_id text NOT NULL REFERENCES entities (id),
    status text NOT NULL CHECK (status IN ('confirmed', 'candidate', 'rejected')),
    source_record_id uuid REFERENCES source_records (id) ON DELETE SET NULL,
    decided_by uuid REFERENCES users (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider, kind, external_id, entity_id)
);
CREATE UNIQUE INDEX identity_links_confirmed ON identity_links (provider, kind, external_id)
    WHERE status = 'confirmed';
CREATE INDEX identity_links_entity_idx ON identity_links (entity_id);

CREATE TABLE assertion_evidence (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    quad_id bigint NOT NULL REFERENCES quads (id),
    provider text NOT NULL,
    source_record_id uuid REFERENCES source_records (id) ON DELETE SET NULL,
    source_iri text NOT NULL DEFAULT '',
    source_revision text NOT NULL DEFAULT '',
    retrieved_at timestamptz,
    digest bytea,
    mapping_version text NOT NULL,
    confidence text NOT NULL,
    decision text NOT NULL,
    editor uuid REFERENCES users (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX assertion_evidence_quad_idx ON assertion_evidence (quad_id);

CREATE TABLE collections (
    id text PRIMARY KEY,
    name text NOT NULL CHECK (name <> ''),
    description text NOT NULL DEFAULT '',
    librarians_only boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE collection_works (
    collection_id text NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    work_id text NOT NULL REFERENCES entities (id),
    PRIMARY KEY (collection_id, work_id)
);
CREATE INDEX collection_works_work_idx ON collection_works (work_id);

-- Works that members may know about. Asked on every request, so changes apply at once.
CREATE VIEW member_works AS
SELECT id AS work_id FROM entities
WHERE kind = 'work' AND state = 'published' AND NOT EXISTS (
    SELECT FROM collection_works JOIN collections ON collections.id = collection_id
    WHERE collection_works.work_id = entities.id AND librarians_only
);

-- Turns text into words that compare equal however they are typed. The collation knows the letters of
-- every script, whatever the database's own one is.
CREATE FUNCTION search_key(value text) RETURNS text LANGUAGE sql STABLE PARALLEL SAFE
    RETURN trim(regexp_replace(lower(unaccent(normalize(value, NFKC)) COLLATE "und-x-icu"),
        '[^[:alnum:]]+', ' ', 'g')) COLLATE "default";

-- What to call someone in a list: `Austen, Jane, 1775-1817` becomes `Jane Austen`.
CREATE FUNCTION agent_name(agent bigint) RETURNS text LANGUAGE sql STABLE PARALLEL SAFE
    RETURN CASE WHEN EXISTS (SELECT FROM resource_class WHERE resource_id = agent AND class = 'Person')
        THEN regexp_replace(regexp_replace(regexp_replace(resource_name(agent),
            ', ((active|approximately|born|died|ca\.|b\.|d\.|fl\.) ?)?[-–]?[0-9][^,]*$', ''),
            ' \(.*$', ''), '^([^,]+), ([^,]+)(, .+)?$', '\2 \1\3')
        ELSE resource_name(agent) END;

-- Can be rebuilt from the other tables. One row per work that isn't merged. Files, shelves and
-- collections aren't here, because they have to be up to date in every search.
CREATE TABLE search_documents (
    work_id text PRIMARY KEY REFERENCES entities (id),
    revision bigint NOT NULL,
    title text NOT NULL,
    subtitle text NOT NULL,
    title_language text NOT NULL,
    sort_title text COLLATE "C" NOT NULL,
    title_keys text[] NOT NULL,
    creators text NOT NULL,
    creator_keys text[] NOT NULL,
    identifiers text[] NOT NULL,
    agents text[] NOT NULL,
    subjects text[] NOT NULL,
    series text[] NOT NULL,
    languages text[] NOT NULL,
    materials text[] NOT NULL,
    year_from integer,
    year_to integer,
    added_at timestamptz NOT NULL,
    document tsvector NOT NULL
);
CREATE INDEX search_documents_document_idx ON search_documents USING gin (document);
CREATE INDEX search_documents_identifiers_idx ON search_documents USING gin (identifiers);
CREATE INDEX search_documents_title_keys_idx ON search_documents USING gin (title_keys);
CREATE INDEX search_documents_agents_idx ON search_documents USING gin (agents);
CREATE INDEX search_documents_subjects_idx ON search_documents USING gin (subjects);
CREATE INDEX search_documents_series_idx ON search_documents USING gin (series);
CREATE INDEX search_documents_sort_idx ON search_documents (sort_title, work_id);
CREATE INDEX search_documents_added_idx ON search_documents (added_at DESC, work_id);
