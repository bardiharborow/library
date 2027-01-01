-- Pictures are small and made by the app, so they need no bucket. They never change: a new picture
-- gets a new row, and src/covers.rs deletes rows that nothing refers to.
CREATE TABLE covers (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    jpeg BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE instances ADD COLUMN cover_id BIGINT REFERENCES covers ON DELETE SET NULL;
CREATE INDEX ON instances (cover_id);
-- The picture inside the file, for the instance that the file is added to
ALTER TABLE digital_files ADD COLUMN cover_id BIGINT REFERENCES covers ON DELETE SET NULL;
CREATE INDEX ON digital_files (cover_id);

-- Makes the next scan read these files again, for their covers.
UPDATE digital_files SET version = '' WHERE media_type = 'application/epub+zip';
