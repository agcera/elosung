# Deployment

For Render and Supabase on free plans instead of your own server, see `docs/deploy-render.md`.

The production stack runs on one Linux server with Docker: Caddy (HTTPS, web app, proxy to the API), the API, PostgreSQL and the backup job. Files: `deploy/docker-compose.prod.yml`, `deploy/Caddyfile`, `deploy/web/Dockerfile`, `backend/Dockerfile`, `deploy/backup/`.

## What the owner provides

- A Linux server with Docker Engine and the Compose plugin, ports 80 and 443 open.
- A domain (for example `app.example.com`) with a DNS A/AAAA record pointing at the server. Caddy obtains and renews the HTTPS certificate itself once DNS resolves.
- A Mailjet account with a validated sender domain, and its API key and secret key (see `docs/email.md`).
- A Cloudflare R2 bucket and an API token limited to it, for backups (see `docs/backup-restore.md`).

## First start

1. Copy the repository to the server.
2. Create `deploy/.env` from `.env.example`. Set:
   - `DOMAIN`, `ACME_EMAIL`;
   - `POSTGRES_PASSWORD`, `ELOSUNG_APP_PASSWORD`, `ELOSUNG_READONLY_PASSWORD` (long random values, for example `openssl rand -base64 32`);
   - `EMAIL_FROM` (an address on the domain validated in Mailjet), `MAILJET_API_KEY`, `MAILJET_SECRET_KEY`;
   - optionally `SENTRY_DSN` (and `SENTRY_ENVIRONMENT`) to send API errors and panics to Sentry. Left empty, nothing is sent. Only the API reports errors; the app does not;
   - `R2_ACCOUNT_ID`, `R2_BUCKET`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`.

   The Compose file sets the database URLs, `APP_BASE_URL`, `COOKIE_SECURE=true`, `TRUST_PROXY=true` and `CORS_ORIGINS` from `DOMAIN`. Keep `deploy/.env` readable only by the deploy user (`chmod 600`).
3. Build and start:

   ```bash
   docker compose -f deploy/docker-compose.prod.yml --env-file deploy/.env up -d --build
   ```

   The database roles are created on the first start of an empty volume. The API applies migrations at start-up as the schema owner, then serves as `elosung_app`.
4. Seed the company data and the first administrator. Edit `backend/seeds/company.json` (contact details, public texts, main store) before building, then run the command below. It prints a one-time activation link (valid 48 hours); there is no default password. Running it again updates the company settings and creates nothing else:

   ```bash
   make prod-seed SEED_ADMIN_EMAIL=admin@example.com SEED_ADMIN_NAME="Full Name"
   ```

5. Check `https://<DOMAIN>/api/v1/health` and sign in on `https://<DOMAIN>`.

## Updates

```bash
git pull
docker compose -f deploy/docker-compose.prod.yml --env-file deploy/.env up -d --build
```

Take a backup first (`docker compose ... exec backup backup.sh once`). Migrations run on API start; they are forward-only.

## Notes

- The API reads the client IP from `X-Forwarded-For` (`TRUST_PROXY=true`), used for sign-in rate limits. Caddy ignores that header from clients and sets it itself, per the Caddy `reverse_proxy` documentation. Putting a CDN or another proxy in front of Caddy changes this; configure Caddy's `trusted_proxies` first.
- PostgreSQL has no published port in production. Use `docker compose ... exec postgres psql -U elosung_migrator elosung` for maintenance.
- The web app is built with `EXPO_PUBLIC_API_URL=https://<DOMAIN>`, so the web and the API share one origin.

## Mobile apps

- Build the Android and iOS apps with `EXPO_PUBLIC_API_URL=https://<DOMAIN>`; the address is fixed at build time.
- Android: the repository builds a debug APK (`pnpm exec expo prebuild`, then `android/gradlew assembleDebug`). A release build needs the owner's upload key and a Google Play developer account; release builds do not allow plain `http://` API addresses.
- iOS: TestFlight and the App Store need the owner's Apple Developer Program membership and signing set up in Xcode or EAS.

## Not yet verified

These files were checked with `docker compose config` and shell syntax checks only. No image has been built and nothing has been deployed to a server.
