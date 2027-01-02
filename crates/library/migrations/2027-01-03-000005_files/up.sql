CREATE TABLE uploads (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    actor uuid REFERENCES users (id) ON DELETE SET NULL,
    purpose text NOT NULL CHECK (purpose IN ('book', 'cover', 'rdf', 'copies', 'moves')),
    media_type text NOT NULL,
    -- The instance that a book or cover is for
    instance_id text REFERENCES instances (id),
    file_name text NOT NULL DEFAULT '',
    -- What an API client declared
    declared_size bigint,
    max_size bigint NOT NULL,
    object_key text NOT NULL UNIQUE,
    s3_version text,
    -- `needs_review` waits for a librarian to accept the warnings in `report`.
    state text NOT NULL DEFAULT 'pending' CHECK (state IN
        ('pending', 'checking', 'needs_review', 'accepted', 'rejected', 'expired')),
    reason text NOT NULL DEFAULT '',
    report jsonb,
    warnings_accepted_by uuid REFERENCES users (id) ON DELETE SET NULL,
    size bigint,
    sha256 bytea,
    scan text NOT NULL DEFAULT '',
    job_id uuid REFERENCES jobs (id) ON DELETE SET NULL,
    -- What came of it, such as the asset or the staged import
    result text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL
);
CREATE INDEX uploads_state_idx ON uploads (state, created_at);

-- A file of a digital item. There is at most one of each media type that members can get.
CREATE TABLE assets (
    id text PRIMARY KEY,
    item_id text NOT NULL REFERENCES items (id),
    media_type text NOT NULL,
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'withheld', 'withdrawn')),
    reason text NOT NULL DEFAULT '',
    -- The upload, or the source and its edition
    origin text NOT NULL,
    source_edition text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    active_version uuid
);
CREATE UNIQUE INDEX assets_active ON assets (item_id, media_type) WHERE state = 'active';
CREATE INDEX assets_item_idx ON assets (item_id);

CREATE TABLE asset_versions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    asset_id text NOT NULL REFERENCES assets (id),
    object_key text NOT NULL UNIQUE,
    s3_version text NOT NULL,
    size bigint NOT NULL,
    sha256 bytea NOT NULL,
    checks jsonb NOT NULL,
    scan text NOT NULL CHECK (scan IN ('clean', 'off', 'skipped', 'infected')),
    -- False after the object was found to be missing or damaged
    intact boolean NOT NULL DEFAULT true,
    -- When the whole object was last read and compared
    verified_at timestamptz NOT NULL DEFAULT now(),
    source_revision text NOT NULL DEFAULT '',
    purged_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX asset_versions_sha256_idx ON asset_versions (sha256);
CREATE INDEX asset_versions_asset_idx ON asset_versions (asset_id);
ALTER TABLE assets ADD FOREIGN KEY (active_version) REFERENCES asset_versions (id) DEFERRABLE INITIALLY DEFERRED;

CREATE TABLE covers (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    instance_id text NOT NULL REFERENCES instances (id),
    -- The file that the cover was taken from. Blocks on it apply to the cover too.
    asset_id text REFERENCES assets (id),
    object_key text NOT NULL UNIQUE,
    s3_version text NOT NULL,
    size bigint NOT NULL,
    sha256 bytea NOT NULL,
    width integer NOT NULL,
    height integer NOT NULL,
    active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX covers_active ON covers (instance_id) WHERE active;

-- What members can download. Checked again for every link.
CREATE VIEW deliverable_assets AS
SELECT assets.id, assets.item_id, items.instance_id, instances.work_id, assets.media_type,
    versions.id AS version_id, versions.object_key, versions.s3_version, versions.size,
    versions.sha256, assets.origin, assets.source_edition, assets.created_at, assets.updated_at
FROM assets
JOIN asset_versions AS versions ON versions.id = assets.active_version
JOIN items ON items.id = assets.item_id
JOIN entities AS item ON item.id = items.id AND item.state = 'published'
JOIN instances ON instances.id = items.instance_id
JOIN entities AS instance ON instance.id = instances.id AND instance.state = 'published'
JOIN entities AS work ON work.id = instances.work_id AND work.state = 'published'
WHERE assets.state = 'active' AND versions.intact AND versions.scan <> 'infected'
    AND versions.purged_at IS NULL;

CREATE VIEW visible_covers AS
SELECT covers.* FROM covers
WHERE active AND (asset_id IS NULL OR asset_id IN (SELECT id FROM assets WHERE state = 'active'));

CREATE TABLE staged_imports (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('rdf', 'copies', 'moves')),
    format text NOT NULL,
    base_iri text NOT NULL DEFAULT '',
    original text NOT NULL,
    digest bytea NOT NULL,
    state text NOT NULL DEFAULT 'staged' CHECK (state IN ('staged', 'rejected', 'committed', 'discarded')),
    -- What was understood, and what would happen
    content text NOT NULL DEFAULT '',
    preview jsonb NOT NULL,
    results jsonb,
    actor uuid REFERENCES users (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    committed_at timestamptz
);
ALTER TABLE graphs ADD FOREIGN KEY (import_id) REFERENCES staged_imports (id);

CREATE TABLE exports (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    job_id uuid REFERENCES jobs (id) ON DELETE SET NULL,
    actor uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind text NOT NULL,
    parameters jsonb NOT NULL,
    media_type text NOT NULL,
    file_name text NOT NULL,
    object_key text,
    s3_version text,
    size bigint,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL DEFAULT now() + interval '24 hours'
);

-- Objects that were deleted for good
CREATE TABLE deletions (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    object_key text NOT NULL,
    s3_version text NOT NULL,
    sha256 bytea,
    reason text NOT NULL,
    actor uuid REFERENCES users (id) ON DELETE SET NULL,
    at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE backups (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    started_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz,
    state text NOT NULL DEFAULT 'running' CHECK (state IN ('running', 'verified', 'failed')),
    object_key text NOT NULL DEFAULT '',
    size bigint,
    sha256 bytea,
    objects integer NOT NULL DEFAULT 0,
    error text NOT NULL DEFAULT ''
);
