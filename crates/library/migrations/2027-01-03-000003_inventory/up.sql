CREATE TABLE locations (
    id text PRIMARY KEY REFERENCES entities (id),
    parent_id text REFERENCES locations (id),
    code text NOT NULL CHECK (code <> ''),
    name text NOT NULL CHECK (name <> ''),
    sort_key text NOT NULL DEFAULT '',
    active boolean NOT NULL DEFAULT true,
    -- What a label on the shelf says when scanned. Different from every barcode.
    scan_code text NOT NULL UNIQUE CHECK (scan_code <> ''),
    -- For copies that have no shelf yet
    intake boolean NOT NULL DEFAULT false,
    version integer NOT NULL DEFAULT 1,
    UNIQUE NULLS NOT DISTINCT (parent_id, code),
    CHECK (parent_id <> id)
);

CREATE FUNCTION refuse_location_cycle() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    -- Two moves that are fine on their own could form a circle together.
    PERFORM pg_advisory_xact_lock(7236402);
    IF EXISTS (
        WITH RECURSIVE above AS (
            SELECT id, parent_id FROM locations WHERE id = NEW.parent_id
            UNION
            SELECT locations.id, locations.parent_id FROM locations JOIN above ON locations.id = above.parent_id
        )
        SELECT FROM above WHERE id = NEW.id
    ) THEN
        RAISE EXCEPTION 'location % would be inside itself', NEW.id USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER locations_refuse_cycle BEFORE INSERT OR UPDATE OF parent_id ON locations
    FOR EACH ROW WHEN (NEW.parent_id IS NOT NULL) EXECUTE FUNCTION refuse_location_cycle();

CREATE FUNCTION location_path(location text) RETURNS text LANGUAGE sql STABLE PARALLEL SAFE
    RETURN (
        WITH RECURSIVE above AS (
            SELECT parent_id, name, 1 AS depth FROM locations WHERE id = location
            UNION ALL
            SELECT locations.parent_id, locations.name, depth + 1
            FROM locations JOIN above ON locations.id = above.parent_id
        )
        SELECT string_agg(name, ' / ' ORDER BY depth DESC) FROM above
    );

-- Managed physical items
CREATE TABLE copies (
    id text PRIMARY KEY REFERENCES items (id),
    barcode text NOT NULL,
    state text NOT NULL CHECK (state IN ('intake', 'shelved', 'missing', 'repair', 'withdrawn')),
    condition text NOT NULL DEFAULT '',
    -- The last known one if the copy is missing or withdrawn
    location_id text NOT NULL REFERENCES locations (id),
    shelf_mark text NOT NULL DEFAULT '',
    staff_note text NOT NULL DEFAULT '',
    version integer NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX copies_location_idx ON copies (location_id, state);

-- Every barcode ever used, so that a retired one can't identify something else.
CREATE TABLE barcodes (
    value text PRIMARY KEY CHECK (value <> ''),
    copy_id text NOT NULL REFERENCES copies (id) DEFERRABLE INITIALLY DEFERRED,
    created_at timestamptz NOT NULL DEFAULT now(),
    retired_at timestamptz,
    reason text NOT NULL DEFAULT ''
);
CREATE UNIQUE INDEX barcodes_active ON barcodes (copy_id) WHERE retired_at IS NULL;
ALTER TABLE copies ADD FOREIGN KEY (barcode) REFERENCES barcodes (value) DEFERRABLE INITIALLY DEFERRED;
CREATE SEQUENCE barcode_numbers;

CREATE TABLE stocktakes (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    location_id text NOT NULL REFERENCES locations (id),
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'closed', 'abandoned')),
    opened_by uuid REFERENCES users (id) ON DELETE SET NULL,
    opened_at timestamptz NOT NULL DEFAULT now(),
    closed_at timestamptz,
    report jsonb
);

-- Frozen when the stocktake starts
CREATE TABLE stocktake_expected (
    stocktake_id uuid NOT NULL REFERENCES stocktakes (id) ON DELETE CASCADE,
    copy_id text NOT NULL REFERENCES copies (id),
    version integer NOT NULL,
    location_id text NOT NULL REFERENCES locations (id),
    PRIMARY KEY (stocktake_id, copy_id)
);

CREATE TABLE stocktake_scans (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    stocktake_id uuid NOT NULL REFERENCES stocktakes (id) ON DELETE CASCADE,
    barcode text NOT NULL,
    copy_id text REFERENCES copies (id),
    -- The copy's version when it was scanned
    version integer,
    -- The shelf on which it was found, within the stocktake's location
    location_id text NOT NULL REFERENCES locations (id),
    at timestamptz NOT NULL DEFAULT now(),
    actor uuid REFERENCES users (id) ON DELETE SET NULL
);
CREATE INDEX stocktake_scans_idx ON stocktake_scans (stocktake_id, barcode);

-- Only ever added to
CREATE TABLE movements (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    copy_id text NOT NULL REFERENCES copies (id),
    action text NOT NULL,
    from_location text REFERENCES locations (id),
    to_location text NOT NULL REFERENCES locations (id),
    from_state text,
    to_state text NOT NULL,
    reason text NOT NULL DEFAULT '',
    actor uuid REFERENCES users (id) ON DELETE SET NULL,
    request_key text,
    stocktake_id uuid REFERENCES stocktakes (id),
    at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (copy_id, request_key)
);
