CREATE OR REPLACE VIEW member_works AS
SELECT id AS work_id FROM entities
WHERE kind = 'work' AND state = 'published' AND NOT EXISTS (
    SELECT FROM collection_works JOIN collections ON collections.id = collection_id
    WHERE collection_works.work_id = entities.id AND librarians_only
);
DROP TABLE search_names;
DROP TRIGGER holdings_changed ON entities;
DROP TRIGGER holdings_added ON entities;
DROP TRIGGER holdings_changed ON items;
DROP TRIGGER holdings_changed ON instances;
DROP TRIGGER holdings_changed ON asset_versions;
DROP TRIGGER holdings_changed ON assets;
DROP TRIGGER holdings_changed ON copies;
DROP FUNCTION holdings_changed();
DROP FUNCTION count_holdings(text[]);
DROP TABLE digital_holdings;
DROP TABLE holdings;
