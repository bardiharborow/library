CREATE TABLE items (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    instance_id BIGINT NOT NULL REFERENCES instances,
    barcode TEXT NOT NULL UNIQUE CHECK (barcode <> ''),
    call_number TEXT NOT NULL DEFAULT '',
    location TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'available'
        CHECK (status IN ('available', 'reference', 'repair', 'missing', 'withdrawn')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ON items (instance_id);

CREATE TABLE loans (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    item_id BIGINT NOT NULL REFERENCES items,
    user_id BIGINT NOT NULL REFERENCES users,
    lent_on DATE NOT NULL,
    due_on DATE NOT NULL,
    renewals INTEGER NOT NULL DEFAULT 0,
    returned_on DATE
);
-- An item can't be lent twice at once, whatever the code does.
CREATE UNIQUE INDEX one_open_loan_per_item ON loans (item_id) WHERE returned_on IS NULL;
CREATE INDEX ON loans (user_id);
CREATE INDEX ON loans (item_id);

-- A request for any copy of an instance. One is set aside when item_id is set.
CREATE TABLE holds (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    instance_id BIGINT NOT NULL REFERENCES instances ON DELETE CASCADE,
    user_id BIGINT NOT NULL REFERENCES users,
    item_id BIGINT REFERENCES items,
    pickup_by DATE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (instance_id, user_id),
    CHECK ((item_id IS NULL) = (pickup_by IS NULL))
);
CREATE UNIQUE INDEX one_hold_per_item ON holds (item_id);
CREATE INDEX ON holds (user_id);
