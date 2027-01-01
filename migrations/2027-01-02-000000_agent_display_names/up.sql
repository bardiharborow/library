-- Turns "Austen, Jane" into "Jane Austen". It leaves names alone that it isn't sure about, such as
-- "Elizabeth II, Queen of Great Britain", and a librarian can choose another name.
CREATE FUNCTION agent_display_name(kind TEXT, name TEXT, dates TEXT, preferred TEXT) RETURNS TEXT
LANGUAGE sql IMMUTABLE PARALLEL SAFE
RETURN CASE
    WHEN preferred <> '' THEN preferred
    WHEN kind <> 'person' THEN name
    ELSE rtrim(regexp_replace(
        -- Without the dates, and the full form of initials, such as "(Clive Staples)"
        regexp_replace(
            CASE WHEN dates = '' THEN name ELSE left(name, -length(dates) - 2) END,
            ',? \([^()]*\)$', ''),
        '^([^,]+), (?![[:lower:][:digit:](])'
            '(?!(?:Pope|Saint|Emperor|Empress|Queen|King|Sir|Lord|Lady|Dame)\M)(?!.* of )'
            '([^,]+?)(?:, (Jr\.?|Sr\.?|II|III|IV|2nd|3rd))?$',
        '\2 \1 \3'))
END;

ALTER TABLE agents
    ADD COLUMN preferred_name TEXT NOT NULL DEFAULT '',
    -- A duplicate stays here under its name, so that imports with that name find the right agent.
    -- This is never an agent that is itself merged.
    ADD COLUMN merged_into BIGINT REFERENCES agents CHECK (merged_into <> id);
ALTER TABLE agents ADD COLUMN display_name TEXT NOT NULL GENERATED ALWAYS AS
    (agent_display_name(kind, name, dates, preferred_name)) STORED;
CREATE INDEX ON agents (display_name);
CREATE INDEX ON agents (merged_into);

-- Lets searches find "jane austen" in quotes, like src/catalogue/store.rs does now.
UPDATE work_search
SET document = document || (
    SELECT setweight(to_tsvector('simple', unaccent(string_agg(display_name, ' '))), 'B')
    FROM contributions JOIN agents ON agents.id = agent_id
    WHERE contributions.work_id = work_search.work_id)
WHERE work_id IN (
    SELECT work_id FROM contributions JOIN agents ON agents.id = agent_id
    WHERE display_name <> name);
