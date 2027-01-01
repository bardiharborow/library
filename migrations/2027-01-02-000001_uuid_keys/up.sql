-- Makes the UUIDs, which URLs already used, the only keys. The previous version of the app can't use
-- these tables, so its requests fail until it is replaced.

-- The numbers also kept things in order. Rows that were added together have the same time, so this
-- moves them apart by a microsecond each. clock_timestamp() does so for new rows.
DO $$
DECLARE name TEXT;
BEGIN
    FOREACH name IN ARRAY ARRAY[
        'works', 'instances', 'items', 'holds', 'digital_files', 'app_passwords', 'jobs']
    LOOP
        EXECUTE format(
            'UPDATE %1$I AS t SET created_at = t.created_at + later.by * interval ''1 microsecond''
            FROM (SELECT id, row_number() OVER (PARTITION BY created_at ORDER BY id) - 1 AS by
                FROM %1$I) AS later
            WHERE later.id = t.id AND later.by > 0', name);
        EXECUTE format(
            'ALTER TABLE %I ALTER COLUMN created_at SET DEFAULT clock_timestamp()', name);
    END LOOP;
END $$;

-- Lists that a librarian put in order, such as the authors of a work
ALTER TABLE contributions ADD COLUMN position INTEGER;
UPDATE contributions AS t SET position = n FROM (
    SELECT id, row_number() OVER (PARTITION BY work_id ORDER BY id) - 1 AS n FROM contributions
) AS numbered WHERE numbered.id = t.id;
ALTER TABLE contributions ALTER COLUMN position SET NOT NULL;
ALTER TABLE work_subjects ADD COLUMN position INTEGER;
UPDATE work_subjects AS t SET position = n FROM (
    SELECT id, row_number() OVER (PARTITION BY work_id ORDER BY id) - 1 AS n FROM work_subjects
) AS numbered WHERE numbered.id = t.id;
ALTER TABLE work_subjects ALTER COLUMN position SET NOT NULL;
ALTER TABLE identifiers ADD COLUMN position INTEGER;
UPDATE identifiers AS t SET position = n FROM (
    SELECT id, row_number() OVER (PARTITION BY instance_id ORDER BY id) - 1 AS n FROM identifiers
) AS numbered WHERE numbered.id = t.id;
ALTER TABLE identifiers ALTER COLUMN position SET NOT NULL;

-- Jobs for something that was deleted have nothing left to do or show.
DELETE FROM jobs
WHERE (jsonb_typeof(payload->'instance_id') = 'number' AND NOT EXISTS (
        SELECT FROM instances WHERE id = (payload->>'instance_id')::bigint))
    OR (jsonb_typeof(payload->'work_id') = 'number' AND NOT EXISTS (
        SELECT FROM works WHERE id = (payload->>'work_id')::bigint));
UPDATE jobs SET payload = jsonb_set(payload, '{instance_id}', to_jsonb(instances.uuid))
FROM instances
WHERE jsonb_typeof(payload->'instance_id') = 'number'
    AND instances.id = (payload->>'instance_id')::bigint;
UPDATE jobs SET payload = jsonb_set(payload, '{work_id}', to_jsonb(works.uuid))
FROM works
WHERE jsonb_typeof(payload->'work_id') = 'number' AND works.id = (payload->>'work_id')::bigint;
-- Imports list what they added. Instances that were deleted since still count.
UPDATE jobs SET result = jsonb_set(result, '{added}', (
    SELECT coalesce(jsonb_agg(coalesce(instances.uuid, gen_random_uuid()) ORDER BY n), '[]')
    FROM jsonb_array_elements_text(result->'added') WITH ORDINALITY AS added (number, n)
    LEFT JOIN instances ON instances.id = number::bigint))
WHERE payload->>'kind' = 'import' AND jsonb_typeof(result->'added') = 'array';

ALTER TABLE users ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE identifiers ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE contributions ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE work_subjects ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE source_records ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();

-- Replaces every reference. Dropping a column also drops its constraints and indexes.
CREATE TEMP TABLE links (source TEXT, name TEXT, target TEXT, required BOOLEAN) ON COMMIT DROP;
INSERT INTO links VALUES
    ('instances', 'work_id', 'works', true),
    ('instances', 'cover_id', 'covers', false),
    ('identifiers', 'instance_id', 'instances', true),
    ('agents', 'merged_into', 'agents', false),
    ('contributions', 'work_id', 'works', true),
    ('contributions', 'agent_id', 'agents', true),
    ('work_subjects', 'work_id', 'works', true),
    ('work_subjects', 'subject_id', 'subjects', true),
    ('source_records', 'instance_id', 'instances', true),
    ('work_search', 'work_id', 'works', true),
    ('sessions', 'user_id', 'users', true),
    ('app_passwords', 'user_id', 'users', true),
    ('items', 'instance_id', 'instances', true),
    ('loans', 'item_id', 'items', true),
    ('loans', 'user_id', 'users', true),
    ('holds', 'instance_id', 'instances', true),
    ('holds', 'user_id', 'users', true),
    ('holds', 'item_id', 'items', false),
    ('digital_files', 'instance_id', 'instances', false),
    ('digital_files', 'cover_id', 'covers', false);
DO $$
DECLARE
    link RECORD;
    name TEXT;
BEGIN
    FOR link IN SELECT * FROM links LOOP
        EXECUTE format('ALTER TABLE %I ADD COLUMN new_%s UUID', link.source, link.name);
        EXECUTE format('UPDATE %1$I AS t SET new_%2$s = other.uuid FROM %3$I AS other
            WHERE other.id = t.%2$I', link.source, link.name, link.target);
    END LOOP;
    FOR link IN SELECT * FROM links LOOP
        EXECUTE format('ALTER TABLE %I DROP COLUMN %I', link.source, link.name);
        EXECUTE format('ALTER TABLE %I RENAME COLUMN new_%s TO %I',
            link.source, link.name, link.name);
        IF link.required THEN
            EXECUTE format('ALTER TABLE %I ALTER COLUMN %I SET NOT NULL', link.source, link.name);
        END IF;
    END LOOP;
    FOREACH name IN ARRAY ARRAY[
        'works', 'instances', 'identifiers', 'agents', 'contributions', 'subjects',
        'work_subjects', 'source_records', 'users', 'app_passwords', 'jobs', 'items', 'loans',
        'holds', 'digital_files', 'covers']
    LOOP
        EXECUTE format('ALTER TABLE %I DROP COLUMN id', name);
        EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I', name, name || '_uuid_key');
        EXECUTE format('ALTER TABLE %I RENAME COLUMN uuid TO id', name);
        EXECUTE format('ALTER TABLE %I ADD PRIMARY KEY (id)', name);
    END LOOP;
END $$;

ALTER TABLE instances
    ADD FOREIGN KEY (work_id) REFERENCES works,
    ADD FOREIGN KEY (cover_id) REFERENCES covers ON DELETE SET NULL;
CREATE INDEX ON instances (work_id);
CREATE INDEX ON instances (cover_id);
ALTER TABLE identifiers
    ADD FOREIGN KEY (instance_id) REFERENCES instances ON DELETE CASCADE,
    ADD UNIQUE (instance_id, scheme, value);
ALTER TABLE agents
    ADD FOREIGN KEY (merged_into) REFERENCES agents,
    ADD CHECK (merged_into <> id);
CREATE INDEX ON agents (merged_into);
ALTER TABLE contributions
    ADD FOREIGN KEY (work_id) REFERENCES works ON DELETE CASCADE,
    ADD FOREIGN KEY (agent_id) REFERENCES agents,
    ADD UNIQUE (work_id, agent_id, role);
CREATE INDEX ON contributions (agent_id);
ALTER TABLE work_subjects
    ADD FOREIGN KEY (work_id) REFERENCES works ON DELETE CASCADE,
    ADD FOREIGN KEY (subject_id) REFERENCES subjects,
    ADD UNIQUE (work_id, subject_id);
CREATE INDEX ON work_subjects (subject_id);
ALTER TABLE source_records
    ADD FOREIGN KEY (instance_id) REFERENCES instances ON DELETE CASCADE,
    ADD UNIQUE (instance_id, source, source_key);
ALTER TABLE work_search
    ADD PRIMARY KEY (work_id),
    ADD FOREIGN KEY (work_id) REFERENCES works ON DELETE CASCADE;
ALTER TABLE sessions ADD FOREIGN KEY (user_id) REFERENCES users ON DELETE CASCADE;
CREATE INDEX ON sessions (user_id);
ALTER TABLE app_passwords ADD FOREIGN KEY (user_id) REFERENCES users ON DELETE CASCADE;
CREATE INDEX ON app_passwords (user_id);
ALTER TABLE items ADD FOREIGN KEY (instance_id) REFERENCES instances;
CREATE INDEX ON items (instance_id);
ALTER TABLE loans
    ADD FOREIGN KEY (item_id) REFERENCES items,
    ADD FOREIGN KEY (user_id) REFERENCES users;
CREATE UNIQUE INDEX one_open_loan_per_item ON loans (item_id) WHERE returned_on IS NULL;
CREATE INDEX ON loans (user_id);
CREATE INDEX ON loans (item_id);
ALTER TABLE holds
    ADD FOREIGN KEY (instance_id) REFERENCES instances ON DELETE CASCADE,
    ADD FOREIGN KEY (user_id) REFERENCES users,
    ADD FOREIGN KEY (item_id) REFERENCES items,
    ADD UNIQUE (instance_id, user_id),
    ADD CHECK ((item_id IS NULL) = (pickup_by IS NULL));
CREATE UNIQUE INDEX one_hold_per_item ON holds (item_id);
CREATE INDEX ON holds (user_id);
ALTER TABLE digital_files
    ADD FOREIGN KEY (instance_id) REFERENCES instances ON DELETE SET NULL,
    ADD FOREIGN KEY (cover_id) REFERENCES covers ON DELETE SET NULL;
CREATE INDEX ON digital_files (instance_id);
CREATE INDEX ON digital_files (cover_id);
