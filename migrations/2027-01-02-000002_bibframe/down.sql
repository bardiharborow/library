-- Loses what the old tables have no place for, such as relations and all but the first of a list.
ALTER TABLE works
    ADD COLUMN language TEXT NOT NULL DEFAULT '',
    ADD COLUMN lcc TEXT NOT NULL DEFAULT '',
    ADD COLUMN ddc TEXT NOT NULL DEFAULT '';
UPDATE works SET title = full_title WHERE title <> full_title;
UPDATE works SET
    language = coalesce(languages[1], ''),
    lcc = coalesce((SELECT rtrim(class || ' ' || item) FROM classifications
        WHERE work_id = works.id AND scheme = 'lcc' ORDER BY position LIMIT 1), ''),
    ddc = coalesce((SELECT class FROM classifications
        WHERE work_id = works.id AND scheme = 'ddc' ORDER BY position LIMIT 1), ''),
    sources = (sources - ARRAY['languages', 'part_number', 'part_name',
            'variant_titles', 'hub', 'contents', 'relations'])
        || jsonb_strip_nulls(jsonb_build_object('language', sources->'languages'));
UPDATE works SET sources = sources
    || CASE WHEN lcc = '' THEN '{}' ELSE jsonb_build_object('lcc', classes.source) END
    || CASE WHEN ddc = '' THEN '{}' ELSE jsonb_build_object('ddc', classes.source) END
FROM (SELECT id, sources->'classifications' AS source FROM works) AS classes
WHERE classes.id = works.id AND classes.source IS NOT NULL;
UPDATE works SET sources = sources - 'classifications';

ALTER TABLE instances
    ADD COLUMN publisher TEXT NOT NULL DEFAULT '',
    ADD COLUMN place TEXT NOT NULL DEFAULT '',
    ADD COLUMN published TEXT NOT NULL DEFAULT '',
    ADD COLUMN carrier TEXT NOT NULL DEFAULT '',
    ADD COLUMN series TEXT NOT NULL DEFAULT '';
UPDATE instances SET publisher = p.agent, place = p.place, published = p.date
FROM (SELECT DISTINCT ON (instance_id) * FROM provision_activities WHERE kind = 'publication'
    ORDER BY instance_id, position) AS p
WHERE p.instance_id = instances.id;
UPDATE instances SET
    carrier = coalesce(carriers[1], ''),
    series = coalesce((SELECT s.title || CASE WHEN number = '' THEN '' ELSE ' ; ' || number END
        FROM instance_series JOIN series AS s ON s.id = series_id
        WHERE instance_id = instances.id ORDER BY position LIMIT 1), ''),
    sources = (sources - ARRAY['carriers', 'edition_title', 'edition_subtitle',
            'edition_contributors', 'copyright', 'provisions'])
        || jsonb_strip_nulls(jsonb_build_object('carrier', sources->'carriers'));

-- People who contributed to one instance now contribute to the work.
DROP INDEX one_primary_contribution_per_work;
DELETE FROM contributions AS extra USING contributions AS kept
WHERE extra.work_id = kept.work_id AND extra.agent_id = kept.agent_id AND extra.role = kept.role
    AND extra.instance_id IS NOT NULL
    AND (kept.instance_id IS NULL OR kept.id < extra.id);
ALTER TABLE contributions
    DROP CONSTRAINT contributions_work_id_instance_id_agent_id_role_key,
    DROP COLUMN instance_id, DROP COLUMN is_primary,
    ADD UNIQUE (work_id, agent_id, role);
ALTER TABLE instances DROP CONSTRAINT instances_id_work_id_key;

DROP TABLE relations, classifications, provision_activities, instance_series, series;
ALTER TABLE works
    DROP COLUMN full_title, DROP COLUMN part_number, DROP COLUMN part_name,
    DROP COLUMN variant_titles, DROP COLUMN languages, DROP COLUMN contents, DROP COLUMN hub_id;
DROP TABLE hubs;
ALTER TABLE instances
    DROP COLUMN title, DROP COLUMN subtitle, DROP COLUMN copyright, DROP COLUMN carriers;
ALTER TABLE identifiers DROP COLUMN qualifier, DROP COLUMN invalid;

-- The same kind and name could already exist, so this joins those that only differed in kind.
UPDATE work_subjects SET subject_id = kept.id
FROM subjects AS extra
JOIN (SELECT DISTINCT ON (scheme, term) * FROM subjects ORDER BY scheme, term, id) AS kept
    USING (scheme, term)
WHERE extra.id = work_subjects.subject_id AND kept.id <> extra.id
    AND NOT EXISTS (SELECT FROM work_subjects AS other
        JOIN subjects AS same ON same.id = other.subject_id
        WHERE other.work_id = work_subjects.work_id AND same.scheme = extra.scheme
            AND same.term = extra.term AND other.id <> work_subjects.id);
DELETE FROM work_subjects USING subjects AS extra
WHERE extra.id = subject_id AND EXISTS (SELECT FROM work_subjects AS other
    JOIN subjects AS same ON same.id = other.subject_id
    WHERE other.work_id = work_subjects.work_id AND same.scheme = extra.scheme
        AND same.term = extra.term AND other.id < work_subjects.id);
UPDATE work_subjects SET subject_id = kept.id
FROM subjects AS extra
JOIN (SELECT DISTINCT ON (scheme, term) * FROM subjects ORDER BY scheme, term, id) AS kept
    USING (scheme, term)
WHERE extra.id = work_subjects.subject_id AND kept.id <> extra.id;
DELETE FROM subjects AS extra USING subjects AS kept
WHERE extra.scheme = kept.scheme AND extra.term = kept.term AND kept.id < extra.id;
ALTER TABLE subjects DROP COLUMN kind, ADD UNIQUE (scheme, term);

UPDATE agents SET kind = 'organization', name = name || ' (' || kind || ')'
WHERE kind IN ('family', 'jurisdiction') AND EXISTS (SELECT FROM agents AS other
    WHERE other.kind = 'organization' AND other.name = agents.name);
UPDATE agents SET kind = 'organization' WHERE kind IN ('family', 'jurisdiction');
ALTER TABLE agents
    DROP CONSTRAINT agents_kind_check,
    ADD CHECK (kind IN ('person', 'organization', 'meeting'));

-- These are made again by another lookup, or by a scan.
DELETE FROM jobs WHERE payload->>'kind' = 'lookup';
DELETE FROM lookup_cache;
UPDATE digital_files SET candidate = NULL, version = '' WHERE candidate IS NOT NULL;
