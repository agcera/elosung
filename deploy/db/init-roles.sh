#!/usr/bin/env bash
# Creates the least-privilege database roles on first container start.
# elosung_migrator (POSTGRES_USER) owns the schema and runs migrations.
set -euo pipefail

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" \
     -v app_pw="$ELOSUNG_APP_PASSWORD" -v ro_pw="$ELOSUNG_READONLY_PASSWORD" <<'SQL'
CREATE ROLE elosung_app LOGIN PASSWORD :'app_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE;
CREATE ROLE elosung_readonly LOGIN PASSWORD :'ro_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO elosung_app, elosung_readonly;
-- Objects created by future migrations get the same grants automatically.
ALTER DEFAULT PRIVILEGES FOR ROLE elosung_migrator IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO elosung_app;
ALTER DEFAULT PRIVILEGES FOR ROLE elosung_migrator IN SCHEMA public
    GRANT USAGE, SELECT ON SEQUENCES TO elosung_app;
ALTER DEFAULT PRIVILEGES FOR ROLE elosung_migrator IN SCHEMA public
    GRANT SELECT ON TABLES TO elosung_readonly;
SQL
