-- What the library has of each work, counted in advance because every search asks for it. Triggers
-- keep these tables right in the transaction that changes something, so that withdrawn files and
-- missing copies are gone from searches at once.

CREATE TABLE holdings (
    work_id text PRIMARY KEY REFERENCES entities (id),
    -- The same as in `entities`, which is much larger
    state text NOT NULL,
    -- Media types that members can download
    formats text[] NOT NULL DEFAULT '{}',
    acquired_at timestamptz,
    -- On shelves
    copies bigint NOT NULL DEFAULT 0,
    shelves text[] NOT NULL DEFAULT '{}'
);

-- The same for editions with files
CREATE TABLE digital_holdings (
    instance_id text PRIMARY KEY REFERENCES instances (id),
    work_id text NOT NULL REFERENCES entities (id),
    formats text[] NOT NULL,
    acquired_at timestamptz NOT NULL,
    changed_at timestamptz NOT NULL
);
CREATE INDEX digital_holdings_work_idx ON digital_holdings (work_id);

CREATE FUNCTION count_holdings(works text[]) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO holdings (work_id, state) SELECT id, state FROM entities WHERE id = ANY (works) AND kind = 'work'
        ORDER BY id ON CONFLICT DO NOTHING;
    -- Whoever changes the same work waits here, and then sees what the other one did.
    PERFORM FROM holdings WHERE work_id = ANY (works) ORDER BY work_id FOR UPDATE;
    -- An edition that moves to another work is under its old one here, which is also counted again.
    DELETE FROM digital_holdings WHERE work_id = ANY (works);
    INSERT INTO digital_holdings
        SELECT instance_id, work_id, array_agg(DISTINCT media_type), min(created_at), max(updated_at)
        FROM deliverable_assets WHERE work_id = ANY (works) GROUP BY instance_id, work_id;
    UPDATE holdings SET state = (SELECT state FROM entities WHERE id = work_id), (formats, acquired_at) = (
            SELECT coalesce(array_agg(DISTINCT format), '{}'), min(digital_holdings.acquired_at)
            FROM digital_holdings, unnest(digital_holdings.formats) AS format
            WHERE digital_holdings.work_id = holdings.work_id),
        (copies, shelves) = (
            SELECT count(*), coalesce(array_agg(DISTINCT location_id), '{}')
            FROM instances JOIN items ON items.instance_id = instances.id JOIN copies ON copies.id = items.id
            JOIN entities ON entities.id = items.id
            WHERE instances.work_id = holdings.work_id AND copies.state = 'shelved' AND entities.state = 'published')
    WHERE work_id = ANY (works);
END
$$;

CREATE FUNCTION holdings_changed() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    works text[];
BEGIN
    IF TG_TABLE_NAME = 'instances' THEN
        works := ARRAY[OLD.work_id, NEW.work_id];
    ELSIF TG_TABLE_NAME = 'items' THEN
        SELECT array_agg(work_id) INTO works FROM instances WHERE id IN (OLD.instance_id, NEW.instance_id);
    ELSIF TG_TABLE_NAME = 'copies' THEN
        SELECT array_agg(work_id) INTO works FROM items JOIN instances ON instances.id = instance_id
            WHERE items.id = NEW.id;
    ELSIF TG_TABLE_NAME = 'assets' THEN
        SELECT array_agg(work_id) INTO works FROM items JOIN instances ON instances.id = instance_id
            WHERE items.id = NEW.item_id;
    ELSIF TG_TABLE_NAME = 'asset_versions' THEN
        SELECT array_agg(work_id) INTO works FROM assets JOIN items ON items.id = item_id
            JOIN instances ON instances.id = instance_id WHERE assets.active_version = NEW.id;
    ELSE
        SELECT array_agg(id) INTO works FROM (
            SELECT NEW.id WHERE NEW.kind = 'work'
            UNION SELECT work_id FROM instances WHERE id = NEW.id
            UNION SELECT work_id FROM items JOIN instances ON instances.id = instance_id WHERE items.id = NEW.id
        ) AS changed (id);
    END IF;
    IF works IS NOT NULL THEN
        PERFORM count_holdings(works);
    END IF;
    RETURN NULL;
END
$$;
CREATE TRIGGER holdings_changed AFTER INSERT OR UPDATE OF state, location_id ON copies
    FOR EACH ROW EXECUTE FUNCTION holdings_changed();
CREATE TRIGGER holdings_changed AFTER INSERT OR UPDATE ON assets
    FOR EACH ROW EXECUTE FUNCTION holdings_changed();
CREATE TRIGGER holdings_changed AFTER INSERT OR UPDATE OF intact, scan, purged_at ON asset_versions
    FOR EACH ROW EXECUTE FUNCTION holdings_changed();
CREATE TRIGGER holdings_changed AFTER UPDATE OF work_id ON instances
    FOR EACH ROW EXECUTE FUNCTION holdings_changed();
CREATE TRIGGER holdings_changed AFTER UPDATE OF instance_id ON items
    FOR EACH ROW EXECUTE FUNCTION holdings_changed();
CREATE TRIGGER holdings_added AFTER INSERT ON entities
    FOR EACH ROW WHEN (NEW.kind = 'work') EXECUTE FUNCTION holdings_changed();
CREATE TRIGGER holdings_changed AFTER UPDATE OF state ON entities
    FOR EACH ROW WHEN (OLD.state IS DISTINCT FROM NEW.state AND NEW.kind IN ('work', 'instance', 'item'))
    EXECUTE FUNCTION holdings_changed();

CREATE OR REPLACE VIEW member_works AS
SELECT work_id FROM holdings WHERE state = 'published' AND NOT EXISTS (
    SELECT FROM collection_works JOIN collections ON collections.id = collection_id
    WHERE collection_works.work_id = holdings.work_id AND librarians_only
);

-- Names of people, subjects and series, as pages show and sort them. Rebuilt with the search index.
CREATE TABLE search_names (
    id text PRIMARY KEY REFERENCES entities (id),
    name text NOT NULL,
    language text NOT NULL,
    sort text COLLATE "C" NOT NULL,
    key text NOT NULL
);
