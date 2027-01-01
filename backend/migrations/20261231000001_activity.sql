-- Who is using the app and what they do in it. Kept for a limited time (see activity.rs) and not
-- copied into audit_log, which records data changes for good.

-- One stretch of use by one user in one running copy of the app (a browser tab or a phone).
CREATE TABLE app_visits (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    app_id        uuid NOT NULL,
    user_id       uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    platform      text NOT NULL CONSTRAINT app_visits_platform CHECK (platform IN ('web', 'ios', 'android')),
    screen        text NOT NULL,
    ip_address    inet,
    user_agent    text,
    started_at    timestamptz NOT NULL DEFAULT clock_timestamp(),
    last_seen_at  timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT app_visits_seen_after_start CHECK (last_seen_at >= started_at)
);
CREATE INDEX app_visits_app_idx ON app_visits (app_id, user_id);
CREATE INDEX app_visits_last_seen_idx ON app_visits (last_seen_at);

-- SCREEN: a screen was opened. APP_ERROR: the app failed. REQUEST: the API changed something for the
-- user or refused to; `detail` is then the route with its parameter names, not their values.
CREATE TABLE activity_log (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    occurred_at  timestamptz NOT NULL DEFAULT clock_timestamp(),
    user_id      uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    kind         text NOT NULL CONSTRAINT activity_log_kind CHECK (kind IN ('SCREEN', 'APP_ERROR', 'REQUEST')),
    screen       text,
    detail       text,
    method       text,
    status       smallint,
    duration_ms  integer,
    ip_address   inet,
    CONSTRAINT activity_log_request_fields CHECK (
        num_nonnulls(method, status, duration_ms) = CASE WHEN kind = 'REQUEST' THEN 3 ELSE 0 END)
);
CREATE INDEX activity_log_occurred_idx ON activity_log (occurred_at);
CREATE INDEX activity_log_user_idx ON activity_log (user_id);

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_app') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON app_visits TO elosung_app;
        GRANT SELECT, INSERT, DELETE ON activity_log TO elosung_app;
        REVOKE UPDATE ON activity_log FROM elosung_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_readonly') THEN
        GRANT SELECT ON app_visits, activity_log TO elosung_readonly;
    END IF;
END $$;
