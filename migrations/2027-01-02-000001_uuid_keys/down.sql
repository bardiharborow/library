-- Numbers the rows again, in the same order as before but without the gaps.
CREATE TEMP TABLE numbered (name TEXT, sort TEXT) ON COMMIT DROP;
INSERT INTO numbered VALUES
    ('works', 'created_at, id'),
    ('instances', 'created_at, id'),
    ('identifiers', 'instance_id, position'),
    ('agents', 'id'),
    ('contributions', 'work_id, position'),
    ('subjects', 'id'),
    ('work_subjects', 'work_id, position'),
    ('source_records', 'fetched_at, id'),
    ('users', 'created_at, id'),
    ('app_passwords', 'created_at, id'),
    ('jobs', 'created_at, id'),
    ('items', 'created_at, id'),
    ('loans', 'lent_on, id'),
    ('holds', 'created_at, id'),
    ('digital_files', 'created_at, id'),
    ('covers', 'created_at, id');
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
    item RECORD;
    link RECORD;
    next BIGINT;
BEGIN
    FOR item IN SELECT * FROM numbered LOOP
        EXECUTE format('ALTER TABLE %I ADD COLUMN number BIGINT', item.name);
        EXECUTE format('UPDATE %1$I AS t SET number = n FROM (
                SELECT id, row_number() OVER (ORDER BY %2$s) AS n FROM %1$I) AS other
            WHERE other.id = t.id', item.name, item.sort);
    END LOOP;

    DELETE FROM jobs
    WHERE (jsonb_typeof(payload->'instance_id') = 'string' AND NOT EXISTS (
            SELECT FROM instances WHERE id = (payload->>'instance_id')::uuid))
        OR (jsonb_typeof(payload->'work_id') = 'string' AND NOT EXISTS (
            SELECT FROM works WHERE id = (payload->>'work_id')::uuid));
    UPDATE jobs SET payload = jsonb_set(payload, '{instance_id}', to_jsonb(instances.number))
    FROM instances
    WHERE jsonb_typeof(payload->'instance_id') = 'string'
        AND instances.id = (payload->>'instance_id')::uuid;
    UPDATE jobs SET payload = jsonb_set(payload, '{work_id}', to_jsonb(works.number))
    FROM works
    WHERE jsonb_typeof(payload->'work_id') = 'string' AND works.id = (payload->>'work_id')::uuid;
    UPDATE jobs SET result = jsonb_set(result, '{added}', (
        SELECT coalesce(jsonb_agg(coalesce(instances.number, 0) ORDER BY n), '[]')
        FROM jsonb_array_elements_text(result->'added') WITH ORDINALITY AS added (uuid, n)
        LEFT JOIN instances ON instances.id = added.uuid::uuid))
    WHERE payload->>'kind' = 'import' AND jsonb_typeof(result->'added') = 'array';

    FOR link IN SELECT * FROM links LOOP
        EXECUTE format('ALTER TABLE %I ADD COLUMN new_%s BIGINT', link.source, link.name);
        EXECUTE format('UPDATE %1$I AS t SET new_%2$s = other.number FROM %3$I AS other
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
    FOR item IN SELECT * FROM numbered LOOP
        EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I', item.name, item.name || '_pkey');
        EXECUTE format('ALTER TABLE %I RENAME COLUMN id TO uuid', item.name);
        EXECUTE format('ALTER TABLE %I ADD UNIQUE (uuid)', item.name);
        EXECUTE format('ALTER TABLE %I RENAME COLUMN number TO id', item.name);
        EXECUTE format('ALTER TABLE %I ADD PRIMARY KEY (id)', item.name);
        EXECUTE format('SELECT coalesce(max(id), 0) + 1 FROM %I', item.name) INTO next;
        EXECUTE format('ALTER TABLE %I ALTER COLUMN id
            ADD GENERATED ALWAYS AS IDENTITY (START WITH %s)', item.name, next);
    END LOOP;
END $$;

ALTER TABLE users DROP COLUMN uuid;
ALTER TABLE identifiers DROP COLUMN uuid, DROP COLUMN position;
ALTER TABLE contributions DROP COLUMN uuid, DROP COLUMN position;
ALTER TABLE work_subjects DROP COLUMN uuid, DROP COLUMN position;
ALTER TABLE source_records DROP COLUMN uuid;
ALTER TABLE works ALTER COLUMN created_at SET DEFAULT now();
ALTER TABLE instances ALTER COLUMN created_at SET DEFAULT now();
ALTER TABLE items ALTER COLUMN created_at SET DEFAULT now();
ALTER TABLE holds ALTER COLUMN created_at SET DEFAULT now();
ALTER TABLE digital_files ALTER COLUMN created_at SET DEFAULT now();
ALTER TABLE app_passwords ALTER COLUMN created_at SET DEFAULT now();
ALTER TABLE jobs ALTER COLUMN created_at SET DEFAULT now();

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
