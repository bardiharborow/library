ALTER TABLE agents DROP COLUMN display_name;
ALTER TABLE agents DROP COLUMN merged_into;
ALTER TABLE agents DROP COLUMN preferred_name;
DROP FUNCTION agent_display_name;
