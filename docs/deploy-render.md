# Deployment on Render and Supabase

A low-cost alternative to the server setup in `docs/deploy.md`:

- **Render**, free plan: one web service that runs Caddy (web app, security headers, `/api` proxy) and the API in one container. Files: `render.yaml`, `deploy/render/`.
- **Supabase**, free plan: the PostgreSQL database and file storage (S3 protocol).
- **GitHub Actions**: a daily database dump to a private Supabase bucket. File: `.github/workflows/backup.yml`.

## Free-plan limits

- The Render service sleeps after 15 minutes without traffic. The next visit waits about a minute while it starts.
- Debt reminder emails are sent by the running service, hourly from 07:00 Kigali time. While it sleeps nothing is sent; by design the latest missed reminder goes out when a visit wakes it at or after 07:00, or when it stays awake past then (not yet observed on Render). For reminders on time, use an instance that does not sleep.
- Render gives 750 free instance hours a month per workspace; one service running all month uses at most 744.
- Supabase pauses a free project after a week without activity. Data is kept; open the project in the Supabase dashboard to resume it.
- Supabase free storage is 1 GB in total (files and backups together), 50 MB per file, and 500 MB of database.

## 1. Supabase project

1. Create a project. Pick the region closest to the Render region in `render.yaml` (`frankfurt`), for example Frankfurt (`eu-central-1`). Keep the database password.
2. **Turn off the Data API** (Project Settings → Data API). The app talks to the database only through its own API; Supabase's auto-generated REST API would otherwise serve the tables to anyone with the public project key.
3. Connection details: open **Connect** and copy the **Session pooler** connection (IPv4, port 5432). Render cannot reach the direct connection, which is IPv6 on the free plan. Do not use the transaction pooler (port 6543): the API uses prepared statements.
4. Create the database roles, once, from a machine with `psql` (PostgreSQL 15 or newer). Use the session pooler host and the `postgres` user it shows:

   ```bash
   PGHOST=<pooler host> PGPORT=5432 PGSSLMODE=require \
   POSTGRES_USER=postgres.<project-ref> POSTGRES_DB=postgres SCHEMA_OWNER=postgres \
   ELOSUNG_APP_PASSWORD=<long random value> ELOSUNG_READONLY_PASSWORD=<long random value> \
   PGPASSWORD=<database password> bash deploy/db/init-roles.sh
   ```

   It creates `elosung_app` and `elosung_readonly`, and removes the grants Supabase gives its Data API roles (`anon`, `authenticated`) on the `public` schema.
5. Storage: create two **private** buckets, for example `elosung-files` and `elosung-backups`. Under Storage → Settings → S3, copy the endpoint (`https://<project-ref>.storage.supabase.co/storage/v1/s3`) and the region, and create an access key pair. The secret is shown once. These keys reach all buckets of the project; keep them server-side only.

## 2. Render service

1. In Render, choose **New → Blueprint** and select this repository. Render reads `render.yaml` and asks for the values marked `sync: false`.
2. Enter:
   - `EXPO_PUBLIC_API_URL`, `APP_BASE_URL`, `CORS_ORIGINS`: the public address, for example `https://elosung.onrender.com` (or your own domain, see below). The web app is built with this address.
   - `MIGRATION_DATABASE_URL`: `postgresql://postgres.<project-ref>:<database password>@<pooler host>:5432/postgres?sslmode=require`
   - `DATABASE_URL`: the same, with user `elosung_app.<project-ref>` and the `elosung_app` password.
   - `STORAGE_ENDPOINT`, `STORAGE_REGION`, `STORAGE_ACCESS_KEY_ID`, `STORAGE_SECRET_ACCESS_KEY`, `STORAGE_BUCKET` (the files bucket).
   - `EMAIL_FROM`, `MAILJET_API_KEY`, `MAILJET_SECRET_KEY` (see `docs/email.md`); optionally `SENTRY_DSN`.
3. Deploy. The API applies migrations at start-up as the schema owner, then serves as `elosung_app`. `autoDeploy` is off; deploy each update from the Render dashboard (**Manual Deploy**).
4. Check `https://<address>/api/v1/health`.

## 3. Company data and first administrator

The free plan has no shell on the service, so run the seed from your own machine against Supabase. Put the same variables as on Render into `deploy/render.env` (ignored by git, `chmod 600`), edit `backend/seeds/company.json`, then:

```bash
set -a; . deploy/render.env; set +a
cd backend && cargo run --release -- seed prod
```

Set `SEED_ADMIN_EMAIL` and `SEED_ADMIN_NAME` first. It prints a one-time activation link (valid 48 hours). The address in the link comes from `APP_BASE_URL`.

## 4. Backups

In the GitHub repository, add these **secrets**:

| Secret | Value |
|---|---|
| `BACKUP_PGHOST`, `BACKUP_PGPORT` | Session pooler host, `5432` |
| `BACKUP_PGUSER`, `BACKUP_PGPASSWORD` | `postgres.<project-ref>` and the database password (the read-only role cannot read sign-in sessions, so it cannot make a complete dump) |
| `BACKUP_S3_ENDPOINT`, `BACKUP_S3_REGION` | Supabase S3 endpoint and region |
| `BACKUP_S3_ACCESS_KEY_ID`, `BACKUP_S3_SECRET_ACCESS_KEY` | The Supabase S3 key pair |
| `BACKUP_BUCKET` | The backups bucket |

Then add the repository **variable** `BACKUP_ENABLED` = `true` (and optionally `BACKUP_KEEP_DAYS`, default 14). The job runs daily at 01:30 UTC; run it once by hand under Actions → Database backup → Run workflow. Restore as described in `docs/backup-restore.md`.

Backups are kept in the same Supabase project as the database, so they do not protect against losing the project itself. Download a dump now and then, or point the job at a second provider.

## Own domain

Add the domain under the Render service's **Settings → Custom Domains**, follow the DNS steps there, then change `EXPO_PUBLIC_API_URL`, `APP_BASE_URL` and `CORS_ORIGINS` to it and deploy again (the web app is rebuilt with the new address).

## Notes

- Render's edge passes a client-supplied `X-Forwarded-For` through unchanged. `deploy/render/Caddyfile` therefore forwards the edge's `CF-Connecting-IP` header to the API as the client IP, used for sign-in rate limits.
- The mobile apps are built with `EXPO_PUBLIC_API_URL` set to the same public address.

## Not yet verified

- The combined image (`deploy/render/Dockerfile`) has not been built yet, and nothing has been deployed to Render or connected to Supabase. `deploy/db/init-roles.sh` and the migrations were run against a local PostgreSQL that imitates Supabase's roles and default grants (a non-superuser owner, `anon`, `authenticated`).
- That Supabase's pooler accepts the custom role as `elosung_app.<project-ref>`, that the API's S3 client works with Supabase's endpoint, and that Render passes the `EXPO_PUBLIC_API_URL` variable to the Docker build: check each on the first deploy (sign in, upload a product image).
- That Render's edge sends `CF-Connecting-IP`. After the first sign-ins, the audit log should show the visitors' own IP addresses. If it shows `127.0.0.1` for everyone, the header is missing and all visitors share one sign-in rate limit; fix the Caddyfile before going live.
