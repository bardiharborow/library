-- Common details as ordinary columns. These views only read: storage is unchanged.
-- A text column shows the first value by position; literal holds any others, along
-- with languages and datatypes. Columns that end in s are arrays of every value.

CREATE FUNCTION first_literal(resource bigint, wanted literal_property) RETURNS text
LANGUAGE sql STABLE PARALLEL SAFE
    RETURN (
        SELECT value FROM literal WHERE resource_id = resource AND property = wanted
        ORDER BY position, id LIMIT 1
    );

-- What to call a resource: its label, or else its code, or else its IRI.
CREATE FUNCTION resource_name(resource bigint) RETURNS text
LANGUAGE sql STABLE PARALLEL SAFE
    RETURN COALESCE(
        first_literal(resource, 'rdfs:label'),
        first_literal(resource, 'code'),
        (SELECT iri FROM resource AS r WHERE r.id = resource)
    );

-- One row per title of a resource.
CREATE VIEW title_detail AS
SELECT
    link.subject_id AS resource_id,
    link.object_id AS title_id,
    ARRAY(
        SELECT class FROM resource_class WHERE resource_id = link.object_id ORDER BY class
    ) AS classes,
    first_literal(link.object_id, 'mainTitle') AS main_title,
    first_literal(link.object_id, 'subtitle') AS subtitle,
    first_literal(link.object_id, 'partNumber') AS part_number,
    first_literal(link.object_id, 'partName') AS part_name,
    first_literal(link.object_id, 'rdfs:label') AS label
FROM resource_title AS link;

-- One row per identifier of a resource. Check statuses: a cancelled or invalid
-- identifier is listed too. Shelf marks are in item_shelf_mark instead.
CREATE VIEW identifier_detail AS
SELECT
    link.subject_id AS resource_id,
    link.object_id AS identifier_id,
    ARRAY(
        SELECT class FROM resource_class WHERE resource_id = link.object_id ORDER BY class
    ) AS classes,
    first_literal(link.object_id, 'rdf:value') AS value,
    first_literal(link.object_id, 'qualifier') AS qualifier,
    ARRAY(
        SELECT name FROM (
            SELECT resource_name(object_id) AS name FROM resource_source WHERE subject_id = link.object_id
        ) AS named WHERE name IS NOT NULL ORDER BY name
    ) AS sources,
    ARRAY(
        SELECT name FROM (
            SELECT resource_name(object_id) AS name FROM resource_status WHERE subject_id = link.object_id
        ) AS named WHERE name IS NOT NULL ORDER BY name
    ) AS statuses
FROM resource_identified_by AS link;

-- One row per agent of each contribution, or one without an agent if none is stated.
CREATE VIEW contribution_detail AS
SELECT
    link.subject_id AS resource_id,
    link.object_id AS contribution_id,
    ARRAY(
        SELECT class FROM resource_class WHERE resource_id = link.object_id ORDER BY class
    ) AS classes,
    agent.object_id AS agent_id,
    resource_name(agent.object_id) AS agent_name,
    ARRAY(
        SELECT name FROM (
            SELECT resource_name(object_id) AS name FROM contribution_role WHERE subject_id = link.object_id
        ) AS named WHERE name IS NOT NULL ORDER BY name
    ) AS roles
FROM resource_contribution AS link
LEFT JOIN resource_agent AS agent ON agent.subject_id = link.object_id;

-- One row per publication, printing, distribution and so on of an instance.
CREATE VIEW provision_activity_detail AS
SELECT
    link.subject_id AS resource_id,
    link.object_id AS provision_activity_id,
    ARRAY(
        SELECT class FROM resource_class WHERE resource_id = link.object_id ORDER BY class
    ) AS classes,
    first_literal(link.object_id, 'date') AS date,
    ARRAY(
        SELECT name FROM (
            SELECT resource_name(object_id) AS name FROM resource_place WHERE subject_id = link.object_id
        ) AS named WHERE name IS NOT NULL ORDER BY name
    ) AS places,
    ARRAY(
        SELECT name FROM (
            SELECT resource_name(object_id) AS name FROM resource_agent WHERE subject_id = link.object_id
        ) AS named WHERE name IS NOT NULL ORDER BY name
    ) AS agents
FROM instance_provision_activity AS link;
