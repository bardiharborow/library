-- What the identity provider said about someone, and the right to ask again.
CREATE TABLE grants (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- Encrypted. Missing if the provider doesn't support silent renewal.
    refresh_token bytea,
    -- For signing out at the provider. Encrypted.
    id_token bytea,
    -- The session at the provider, which it names when someone signs out there.
    provider_session text,
    -- Exactly as the provider sent them, so that a new policy applies at once.
    groups text[] NOT NULL,
    evidence_at timestamptz NOT NULL,
    -- When to try again after the provider didn't answer
    retry_at timestamptz NOT NULL DEFAULT '-infinity',
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX grants_user_idx ON grants (user_id);

CREATE TABLE sessions (
    token_hash bytea PRIMARY KEY,
    grant_id uuid NOT NULL REFERENCES grants (id) ON DELETE CASCADE,
    -- The same for the whole session, unlike the token
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    -- Still accepted for a minute, for requests that were already on their way
    previous_hash bytea UNIQUE,
    -- Whether the browser has received the current token. Until then, the previous one works too.
    confirmed boolean NOT NULL DEFAULT false,
    rotated_at timestamptz NOT NULL DEFAULT now(),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL
);
CREATE INDEX sessions_grant_idx ON sessions (grant_id);

CREATE TABLE devices (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    grant_id uuid REFERENCES grants (id) ON DELETE SET NULL,
    name text NOT NULL,
    username text NOT NULL UNIQUE,
    secret_hash bytea NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    revoked_at timestamptz
);
CREATE INDEX devices_user_idx ON devices (user_id);
CREATE INDEX devices_grant_idx ON devices (grant_id);

-- Failed attempts to use a device credential, by device or address
CREATE TABLE failed_attempts (
    key text NOT NULL,
    at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX failed_attempts_idx ON failed_attempts (key, at);

-- What changed, by whom. No secrets, and nothing about what anyone reads.
CREATE TABLE audit (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    at timestamptz NOT NULL DEFAULT now(),
    actor uuid REFERENCES users (id) ON DELETE SET NULL,
    -- Security events are kept for less time than changes by staff.
    category text NOT NULL CHECK (category IN ('change', 'security')),
    action text NOT NULL,
    subject text NOT NULL DEFAULT '',
    detail jsonb NOT NULL DEFAULT '{}',
    correlation_id text NOT NULL DEFAULT ''
);
CREATE INDEX audit_at_idx ON audit (at);
CREATE INDEX audit_subject_idx ON audit (subject, at);

-- Requests that must have an effect only once
CREATE TABLE idempotency_keys (
    actor uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    route text NOT NULL,
    key text NOT NULL,
    digest bytea NOT NULL,
    -- Missing while the first request runs
    status smallint,
    location text,
    etag text,
    content_type text,
    -- The page's content security policy, which its script needs
    policy text,
    body bytea,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (actor, route, key)
);
CREATE INDEX idempotency_keys_created_idx ON idempotency_keys (created_at);

CREATE TABLE settings (
    key text PRIMARY KEY,
    value jsonb NOT NULL,
    updated_by uuid REFERENCES users (id) ON DELETE SET NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
