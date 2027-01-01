-- Resources that nothing links to: without an IRI, and not at the far end of any
-- link or at either end of any relationship. Works, instances, items and hubs are
-- descriptions in their own right, so they are never orphans. Resources that link to
-- each other in a circle are not listed, even if nothing else links to them.
CREATE VIEW orphaned_resource AS
SELECT resource.id FROM resource
WHERE resource.iri IS NULL
    AND NOT EXISTS (
        SELECT FROM resource_class JOIN class ON class.name = resource_class.class
        WHERE resource_class.resource_id = resource.id
            AND class.class_table IN ('work', 'instance', 'item', 'hub')
    )
    AND NOT EXISTS (
        SELECT FROM (
            SELECT object_id AS id FROM resource_link
            UNION ALL SELECT subject_id FROM resource_relationship
            UNION ALL SELECT object_id FROM resource_relationship
            UNION ALL SELECT subject_id FROM typed_relationship
            UNION ALL SELECT object_id FROM typed_relationship
        ) AS used
        WHERE used.id = resource.id
    );

-- Deletes orphans, then whatever that orphans in turn, and returns how many went.
CREATE FUNCTION delete_orphaned_resources() RETURNS bigint LANGUAGE plpgsql AS $$
DECLARE
    ids bigint[];
    target text;
    deleted bigint;
    total bigint := 0;
BEGIN
    -- The second look below must see what other sessions have just committed.
    IF current_setting('transaction_isolation') NOT IN ('read committed', 'read uncommitted') THEN
        RAISE EXCEPTION 'delete_orphaned_resources needs the read committed isolation level'
            USING ERRCODE = 'feature_not_supported';
    END IF;
    LOOP
        SELECT array_agg(id) INTO ids FROM orphaned_resource;
        EXIT WHEN ids IS NULL;
        -- Another session may be linking to one of these. A link locks the row it
        -- refers to, in resource or a class table, so lock both kinds and then look
        -- again. Otherwise the delete would take the new link with it. The order is
        -- the one that stating classes uses.
        PERFORM FROM resource WHERE id = ANY (ids) ORDER BY id FOR UPDATE;
        FOR target IN SELECT DISTINCT class_table COLLATE "C" AS name FROM class ORDER BY name LOOP
            EXECUTE format('SELECT FROM %I WHERE id = ANY ($1) ORDER BY id FOR UPDATE', target)
                USING ids;
        END LOOP;
        DELETE FROM resource
            WHERE id = ANY (ids) AND id IN (SELECT orphan.id FROM orphaned_resource AS orphan);
        GET DIAGNOSTICS deleted = ROW_COUNT;
        total := total + deleted;
    END LOOP;
    RETURN total;
END
$$;

-- See the core migration for why.
DO $$
BEGIN
    EXECUTE format('ALTER FUNCTION delete_orphaned_resources()
        SET search_path = %I, pg_temp', current_schema());
END
$$;
