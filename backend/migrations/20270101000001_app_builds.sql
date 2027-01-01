-- Finished Android builds reported by Expo (see app_builds.rs); staff download the newest one.
CREATE TABLE app_builds (
    id            uuid PRIMARY KEY,
    version       text NOT NULL,
    build_number  text NOT NULL,
    download_url  text NOT NULL,
    finished_at   timestamptz NOT NULL,
    expires_at    timestamptz NOT NULL
);
CREATE INDEX app_builds_finished_idx ON app_builds (finished_at);

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_app') THEN
        GRANT SELECT, INSERT ON app_builds TO elosung_app;
        REVOKE UPDATE, DELETE ON app_builds FROM elosung_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_readonly') THEN
        GRANT SELECT ON app_builds TO elosung_readonly;
    END IF;
END $$;
