-- The name stays the whole heading, such as "Austen, Jane, 1775-1817", because that is what tells
-- people with the same name apart. The dates repeat its end, so that pages can leave them out.
ALTER TABLE agents ADD COLUMN dates TEXT NOT NULL DEFAULT '';
UPDATE agents
SET dates = substring(name FROM
    ', ((?:(?:active|approximately|born|died|b\.|d\.|fl\.|ca\.) )?-?\d{3,4}(?!\d)[^,]*)$')
WHERE kind = 'person'
    AND name ~ ', (?:(?:active|approximately|born|died|b\.|d\.|fl\.|ca\.) )?-?\d{3,4}(?!\d)[^,]*$';
ALTER TABLE agents ADD COLUMN short_name TEXT NOT NULL GENERATED ALWAYS AS
    (CASE WHEN dates = '' THEN name ELSE left(name, -length(dates) - 2) END) STORED;
CREATE INDEX ON agents (short_name);

-- Tidies earlier imports like src/catalogue/marc.rs does now, but not what a librarian typed.
-- The originals are still in source_records.
UPDATE instances
SET published = regexp_replace(translate(published, '[]', ''), '^(?:[cp]|©|℗) ?(?=\d)', '')
WHERE sources->>'published' <> 'manual' AND published ~ '[][]|^(?:[cp]|©|℗) ?\d';
-- Searches know "c2003" as one word.
UPDATE work_search
SET document = document || (
    SELECT setweight(to_tsvector('simple', string_agg(published, ' ')), 'C')
    FROM instances WHERE instances.work_id = work_search.work_id)
WHERE work_id IN (SELECT work_id FROM instances WHERE published <> '');

UPDATE instances SET responsibility = translate(responsibility, '[]', '')
WHERE sources->>'responsibility' IN ('loc', 'marcxml') AND responsibility ~ '[][]';
UPDATE instances SET responsibility = left(responsibility, -1)
WHERE sources->>'responsibility' IN ('loc', 'marcxml')
    AND responsibility ~ '[^[:upper:].]\.$'
    AND responsibility !~* '\m(al|aufl|co|corp|dept|ed|eds|etc|inc|jr|ltd|print|rev|sr|vol)\.$';
UPDATE instances SET edition = left(edition, -1)
WHERE sources->>'edition' IN ('loc', 'marcxml')
    AND edition ~ '[^[:upper:].]\.$'
    AND edition !~* '\m(al|aufl|co|corp|dept|ed|eds|etc|inc|jr|ltd|print|rev|sr|vol)\.$';

-- These answers have the dates in the names.
DELETE FROM lookup_cache;
