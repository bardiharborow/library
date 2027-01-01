-- Follows BIBFRAME 3.0.1, <https://id.loc.gov/ontologies/bibframe.html>. Comments name its classes and
-- properties where ours differ. The previous version of the app can't use these tables, so its
-- requests fail until it is replaced.

-- bf:Hub, which brings together a work's translations and other versions
CREATE TABLE hubs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    title TEXT NOT NULL CHECK (title <> ''),
    -- The primary contributor of its works
    agent_id UUID REFERENCES agents,
    UNIQUE NULLS NOT DISTINCT (title, agent_id)
);
CREATE INDEX ON hubs (agent_id);

ALTER TABLE works
    ADD COLUMN part_number TEXT NOT NULL DEFAULT '',
    ADD COLUMN part_name TEXT NOT NULL DEFAULT '',
    -- bf:VariantTitle
    ADD COLUMN variant_titles TEXT[] NOT NULL DEFAULT '{}',
    -- ISO 639-2 codes, the main one first
    ADD COLUMN languages TEXT[] NOT NULL DEFAULT '{}',
    -- RDA content type codes, such as txt for text
    ADD COLUMN contents TEXT[] NOT NULL DEFAULT '{}',
    -- bf:expressionOf
    ADD COLUMN hub_id UUID REFERENCES hubs;
CREATE INDEX ON works (hub_id);
-- Like Record::full_title in src/catalogue/record.rs
ALTER TABLE works ADD COLUMN full_title TEXT NOT NULL GENERATED ALWAYS AS (
    title
    || CASE WHEN part_number = '' THEN '' ELSE '. ' || part_number END
    || CASE WHEN part_name = '' THEN ''
        WHEN part_number = '' THEN '. ' || part_name
        ELSE ', ' || part_name END) STORED;
UPDATE works SET languages = ARRAY[language] WHERE language <> '';

-- bf:classification
CREATE TABLE classifications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    work_id UUID NOT NULL REFERENCES works ON DELETE CASCADE,
    -- lcc, ddc, nlm, udc, or another MARC classification source code
    scheme TEXT NOT NULL,
    -- bf:classificationPortion
    class TEXT NOT NULL CHECK (class <> ''),
    -- bf:itemPortion
    item TEXT NOT NULL DEFAULT '',
    position INTEGER NOT NULL
);
CREATE INDEX ON classifications (work_id);
-- Records from MARC had both portions, with a space between them.
INSERT INTO classifications (work_id, scheme, class, item, position)
SELECT id, 'lcc',
    CASE WHEN divided THEN split_part(lcc, ' ', 1) ELSE lcc END,
    CASE WHEN divided THEN substring(lcc FROM ' (.+)$') ELSE '' END, 0
FROM (SELECT *, lcc ~ ' .' AND sources->>'lcc' IN ('loc', 'marcxml') IS TRUE AS divided FROM works)
WHERE lcc <> '';
INSERT INTO classifications (work_id, scheme, class, position)
SELECT id, 'ddc', ddc, 1 FROM works WHERE ddc <> '';

-- bf:relation
CREATE TABLE relations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    work_id UUID NOT NULL REFERENCES works ON DELETE CASCADE,
    -- A BIBFRAME property, such as translationOf
    relationship TEXT NOT NULL,
    -- Of the other work, which the library may not have
    title TEXT NOT NULL CHECK (title <> ''),
    related_id UUID REFERENCES works ON DELETE SET NULL CHECK (related_id <> work_id),
    position INTEGER NOT NULL
);
CREATE INDEX ON relations (work_id);
CREATE INDEX ON relations (related_id);

ALTER TABLE agents
    DROP CONSTRAINT agents_kind_check,
    ADD CHECK (kind IN ('person', 'family', 'organization', 'jurisdiction', 'meeting'));

-- People can contribute to a work, or to only one of its instances.
ALTER TABLE instances ADD UNIQUE (id, work_id);
ALTER TABLE contributions
    ADD COLUMN instance_id UUID,
    -- bf:PrimaryContribution
    ADD COLUMN is_primary BOOLEAN NOT NULL DEFAULT false,
    DROP CONSTRAINT contributions_work_id_agent_id_role_key,
    ADD UNIQUE NULLS NOT DISTINCT (work_id, instance_id, agent_id, role),
    -- The work is always the instance's.
    ADD FOREIGN KEY (instance_id, work_id) REFERENCES instances (id, work_id)
        ON UPDATE CASCADE ON DELETE CASCADE,
    ADD CHECK (NOT is_primary OR instance_id IS NULL);
CREATE INDEX ON contributions (instance_id);
UPDATE contributions SET is_primary = true WHERE id IN (
    SELECT DISTINCT ON (work_id) id FROM contributions WHERE role = 'aut'
    ORDER BY work_id, position);
CREATE UNIQUE INDEX one_primary_contribution_per_work ON contributions (work_id) WHERE is_primary;

-- What a subject is. A genre isn't what a work is about, so it is bf:genreForm instead of bf:subject.
ALTER TABLE subjects
    ADD COLUMN kind TEXT NOT NULL DEFAULT 'topic' CHECK (kind IN ('topic', 'person', 'family',
        'organization', 'jurisdiction', 'meeting', 'place', 'time', 'title', 'genre')),
    DROP CONSTRAINT subjects_scheme_term_key;
-- Earlier imports didn't keep this, but these lists have nothing else.
UPDATE subjects SET kind = 'genre'
WHERE scheme IN ('lcgft', 'gsafd', 'rbgenr') OR uri LIKE '%/authorities/genreForms/%';
ALTER TABLE subjects ALTER COLUMN kind DROP DEFAULT, ADD UNIQUE (kind, scheme, term);
-- Finds subjects that are an agent, before any subdivisions.
CREATE INDEX ON subjects (kind, split_part(term, '--', 1));

ALTER TABLE instances
    -- Empty if they are the work's
    ADD COLUMN title TEXT NOT NULL DEFAULT '',
    ADD COLUMN subtitle TEXT NOT NULL DEFAULT '',
    ADD COLUMN copyright TEXT NOT NULL DEFAULT '',
    -- RDA carrier type codes, such as nc for a volume. Their first letter is the bf:media.
    ADD COLUMN carriers TEXT[] NOT NULL DEFAULT '{}';
UPDATE instances SET carriers = ARRAY[carrier] WHERE carrier <> '';

-- bf:provisionActivity. The first publication is the one that lists show.
CREATE TABLE provision_activities (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    instance_id UUID NOT NULL REFERENCES instances ON DELETE CASCADE,
    kind TEXT NOT NULL
        CHECK (kind IN ('publication', 'distribution', 'manufacture', 'production')),
    place TEXT NOT NULL DEFAULT '',
    agent TEXT NOT NULL DEFAULT '',
    date TEXT NOT NULL DEFAULT '',
    position INTEGER NOT NULL
);
CREATE INDEX ON provision_activities (instance_id);
INSERT INTO provision_activities (instance_id, kind, place, agent, date, position)
SELECT id, 'publication', place, publisher, published, 0 FROM instances
WHERE place <> '' OR publisher <> '' OR published <> '';

-- bf:Series, which BIBFRAME sees as a kind of work. Ours are apart, because they have no instances.
CREATE TABLE series (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    title TEXT NOT NULL UNIQUE CHECK (title <> '')
);
-- bf:hasSeries
CREATE TABLE instance_series (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    instance_id UUID NOT NULL REFERENCES instances ON DELETE CASCADE,
    series_id UUID NOT NULL REFERENCES series,
    -- bf:seriesEnumeration
    number TEXT NOT NULL DEFAULT '',
    position INTEGER NOT NULL,
    UNIQUE (instance_id, series_id, number)
);
CREATE INDEX ON instance_series (series_id);
-- Imports wrote the number after a semicolon.
CREATE FUNCTION pg_temp.series_title(text) RETURNS text LANGUAGE sql IMMUTABLE
RETURN regexp_replace($1, '(.) ; [^;]+$', '\1');
CREATE FUNCTION pg_temp.series_number(text) RETURNS text LANGUAGE sql IMMUTABLE
RETURN coalesce(substring($1 FROM '. ; ([^;]+)$'), '');
INSERT INTO series (title)
SELECT DISTINCT pg_temp.series_title(series) FROM instances WHERE series <> '';
INSERT INTO instance_series (instance_id, series_id, number, position)
SELECT instances.id, s.id, pg_temp.series_number(instances.series), 0
FROM instances JOIN series AS s ON s.title = pg_temp.series_title(instances.series)
WHERE instances.series <> '';

ALTER TABLE identifiers
    -- Such as paperback
    ADD COLUMN qualifier TEXT NOT NULL DEFAULT '',
    -- bf:status. Printed in the book, but wrong, or for another edition
    ADD COLUMN invalid BOOLEAN NOT NULL DEFAULT false;

-- The fields have new names in the record of where each came from.
UPDATE works SET sources = (sources - 'language' - 'lcc' - 'ddc') || jsonb_strip_nulls(
    jsonb_build_object(
        'languages', sources->'language',
        -- What a librarian typed matters most.
        'classifications', CASE WHEN 'manual' IN (sources->>'lcc', sources->>'ddc')
            THEN to_jsonb('manual'::text) ELSE coalesce(sources->'lcc', sources->'ddc') END));
UPDATE instances SET sources = (sources - 'carrier')
    || jsonb_strip_nulls(jsonb_build_object('carriers', sources->'carrier'));

ALTER TABLE works DROP COLUMN language, DROP COLUMN lcc, DROP COLUMN ddc;
ALTER TABLE instances
    DROP COLUMN publisher, DROP COLUMN place, DROP COLUMN published, DROP COLUMN carrier,
    DROP COLUMN series;

-- Records that wait for a librarian are kept as JSON.
CREATE FUNCTION pg_temp.convert(record jsonb) RETURNS jsonb LANGUAGE sql IMMUTABLE
RETURN (record - 'language' - 'lcc' - 'ddc' - 'carrier' - 'series') || jsonb_build_object(
    'languages', to_jsonb(array_remove(ARRAY[coalesce(record->>'language', '')], '')),
    'carriers', to_jsonb(array_remove(ARRAY[coalesce(record->>'carrier', '')], '')),
    'classifications',
        CASE WHEN coalesce(record->>'lcc', '') = '' THEN '[]'::jsonb ELSE jsonb_build_array(
            jsonb_build_object('scheme', 'lcc', 'class', record->'lcc', 'item', '')) END
        || CASE WHEN coalesce(record->>'ddc', '') = '' THEN '[]'::jsonb ELSE jsonb_build_array(
            jsonb_build_object('scheme', 'ddc', 'class', record->'ddc', 'item', '')) END,
    'series',
        CASE WHEN coalesce(record->>'series', '') = '' THEN '[]'::jsonb ELSE jsonb_build_array(
            jsonb_build_object('title', pg_temp.series_title(record->>'series'),
                'number', pg_temp.series_number(record->>'series'))) END);
UPDATE digital_files
SET candidate = jsonb_set(candidate, '{record}', pg_temp.convert(candidate->'record'))
WHERE jsonb_typeof(candidate->'record') = 'object';
UPDATE jobs SET result = jsonb_set(result, '{candidates}', (
    SELECT coalesce(jsonb_agg(
        jsonb_set(candidate, '{record}', pg_temp.convert(candidate->'record')) ORDER BY n), '[]')
    FROM jsonb_array_elements(result->'candidates') WITH ORDINALITY AS list (candidate, n)))
WHERE payload->>'kind' = 'lookup' AND jsonb_typeof(result->'candidates') = 'array';
-- Asking again finds more than these answers have.
DELETE FROM lookup_cache;
