-- Opaque access tokens live on the session row, so revoking a session revokes access immediately.
ALTER TABLE auth_sessions
    ADD COLUMN access_token_hash text,
    ADD COLUMN access_expires_at timestamptz,
    ADD CONSTRAINT auth_sessions_access_pair CHECK ((access_token_hash IS NULL) = (access_expires_at IS NULL));

CREATE UNIQUE INDEX auth_sessions_access_token_key ON auth_sessions (access_token_hash)
    WHERE access_token_hash IS NOT NULL;

-- The audit trigger already strips refresh_token_hash and token_hash; also strip the access hash.
CREATE OR REPLACE FUNCTION audit_row() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
DECLARE
    redact text[] := ARRAY['password_hash', 'refresh_token_hash', 'access_token_hash', 'token_hash',
                           'request_hash', 'response_body'];
    o jsonb;
    n jsonb;
    actor text := nullif(current_setting('app.actor_id', true), '');
    ip text := nullif(current_setting('app.ip', true), '');
BEGIN
    IF TG_OP <> 'INSERT' THEN o := to_jsonb(OLD) - redact; END IF;
    IF TG_OP <> 'DELETE' THEN n := to_jsonb(NEW) - redact; END IF;
    IF TG_OP = 'UPDATE' AND o = n THEN
        RETURN NULL;
    END IF;
    INSERT INTO audit_log (actor_id, db_user, action, table_name, row_id, old_values, new_values, ip_address, request_id)
    VALUES (actor::uuid, session_user, TG_OP, TG_TABLE_NAME,
            coalesce(n ->> 'id', o ->> 'id', n ->> 'key', o ->> 'key'),
            o, n, ip::inet, nullif(current_setting('app.request_id', true), ''));
    RETURN NULL;
END $$;
