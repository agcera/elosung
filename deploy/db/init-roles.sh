#!/usr/bin/env bash
# Creates the least-privilege database roles: on first container start (Compose), or once by hand
# against a hosted database (Supabase, see docs/deploy-render.md).
# SCHEMA_OWNER (default POSTGRES_USER) owns the schema and runs migrations.
set -euo pipefail

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" \
     -v app_pw="$ELOSUNG_APP_PASSWORD" -v ro_pw="$ELOSUNG_READONLY_PASSWORD" \
     -v owner="${SCHEMA_OWNER:-$POSTGRES_USER}" <<'SQL'
CREATE ROLE elosung_app LOGIN PASSWORD :'app_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE;
CREATE ROLE elosung_readonly LOGIN PASSWORD :'ro_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO elosung_app, elosung_readonly;
-- Objects created by future migrations get the same grants automatically.
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO elosung_app;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA public
    GRANT USAGE, SELECT ON SEQUENCES TO elosung_app;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA public
    GRANT SELECT ON TABLES TO elosung_readonly;

-- Supabase grants new public tables to its Data API roles; this app never uses that API.
SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'anon') AS has_data_api \gset
\if :has_data_api
REVOKE ALL ON ALL TABLES IN SCHEMA public FROM anon, authenticated;
REVOKE ALL ON ALL SEQUENCES IN SCHEMA public FROM anon, authenticated;
REVOKE ALL ON ALL FUNCTIONS IN SCHEMA public FROM anon, authenticated;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA public REVOKE ALL ON TABLES FROM anon, authenticated;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA public REVOKE ALL ON SEQUENCES FROM anon, authenticated;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA public REVOKE ALL ON FUNCTIONS FROM anon, authenticated;
\endif
SQL
