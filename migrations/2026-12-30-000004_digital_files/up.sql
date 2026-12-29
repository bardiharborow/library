-- Files found in the bucket. Those without an instance wait for a librarian's review.
CREATE TABLE digital_files (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    instance_id BIGINT REFERENCES instances ON DELETE SET NULL,
    object_key TEXT NOT NULL UNIQUE,
    -- Changes when the file does
    version TEXT NOT NULL,
    size BIGINT NOT NULL,
    media_type TEXT NOT NULL,
    -- Metadata read from the file
    candidate JSONB,
    ignored BOOLEAN NOT NULL DEFAULT false,
    -- False once a scan no longer finds the file
    present BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ON digital_files (instance_id);
