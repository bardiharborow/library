-- Used in URLs, which then don't tell how much there is or let anyone guess the rest.
-- The numbers stay for everything inside the database, such as references and order.
ALTER TABLE works ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE instances ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE agents ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE subjects ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE items ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE loans ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE holds ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE digital_files ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE jobs ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
ALTER TABLE app_passwords ADD COLUMN uuid UUID NOT NULL UNIQUE DEFAULT gen_random_uuid();
