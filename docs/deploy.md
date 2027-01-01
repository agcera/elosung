# Deployment

Two ways to run it: with Ansible on a server you already have (first section), or as a whole stack on its own server (second section).

## With Ansible, behind Cloudflare

`deploy/ansible/site.yml` runs the web app (Caddy) and the API in Docker containers on a Linux server, and reaches them through a Cloudflare tunnel, so no port is opened. The database stays on Supabase and files in the S3 storage set in the settings. The server can be shared: this stack has its own folder (`/opt/elosung`), Compose project (`elosung`), port (`127.0.0.1:8090`), tunnel (`/etc/cloudflared/elosung.yml`) and service (`cloudflared-elosung`).

You need Ansible and Docker on your machine, SSH access as root with a key, and a domain whose DNS is on Cloudflare.

### Supabase project

1. Create a project and keep the database password.
2. **Turn off the Data API** (Project Settings → Data API). The app talks to the database only through its own API; Supabase's auto-generated REST API would otherwise answer anyone with the public project key.
3. Connection details: open **Connect** and copy the **Session pooler** connection (port 5432). Do not use the transaction pooler (port 6543): the API uses prepared statements.
4. Create the database roles, once, before the first deploy, from a machine with `psql` (PostgreSQL 15 or newer):

   ```bash
   PGHOST=<pooler host> PGPORT=5432 PGSSLMODE=require \
   POSTGRES_USER=postgres.<project-ref> POSTGRES_DB=postgres SCHEMA_OWNER=postgres \
   ELOSUNG_APP_PASSWORD=<long random value> ELOSUNG_READONLY_PASSWORD=<long random value> \
   PGPASSWORD=<database password> bash deploy/db/init-roles.sh
   ```

   It creates `elosung_app` and `elosung_readonly`, and removes the grants Supabase gives its Data API roles (`anon`, `authenticated`) on the `public` schema. `database_url` uses `elosung_app.<project-ref>`, `migration_database_url` uses `postgres.<project-ref>`.
5. Storage: create a **private** bucket for files and another for backups. Under Storage → Settings → S3, copy the endpoint and the region, and create an access key pair. These keys reach all buckets of the project; keep them server-side only.

The free plan pauses a project after a week without activity (open it in the dashboard to resume it) and holds 500 MB of database and 1 GB of files. Daily backups: `docs/backup-restore.md`.

### Deploy

1. Copy `deploy/ansible/inventory/production.example.yml` to `production.yml` and `deploy/ansible/group_vars/all.example.yml` to `all.yml`, fill them in and run `chmod 600 deploy/ansible/group_vars/all.yml`. Both are ignored by git.
2. Create the Cloudflare API token (My Profile → API Tokens → Custom token) with Zone → Zone → Read, Zone → DNS → Edit and Account → Cloudflare Tunnel → Edit, limited to this zone and account.
3. Deploy; run the same command for every update:

   ```bash
   ansible-playbook -i deploy/ansible/inventory/production.yml deploy/ansible/site.yml
   ```

Only `main` is deployed. Before it builds anything, the playbook stops unless you are on `main`, have no uncommitted files, and are on the latest commit of `main` on GitHub. In an emergency, skip these three checks for one run by adding `-e skip_main_check=true`; whatever is in your folder then goes live. The checks prevent mistakes; they do not stop someone with SSH access from deploying another way.

The images are built on your machine and sent over SSH, because compiling the API would take the memory of a small server. The API applies new migrations when it starts. An older version of the API refuses to start on a database with newer migrations, so stop any other copy that uses the same database.

A machine that looked the domain up before the first deploy can remember for a while that it had no address. The site then works elsewhere but not there; on a Mac, `sudo dscacheutil -flushcache; sudo killall -HUP mDNSResponder` clears it.

Create the company data and the first administrator once: edit `backend/seeds/company.json` before deploying, then run this on the server. It prints a one-time activation link (valid 48 hours):

```bash
cd /opt/elosung && docker compose run --rm -e SEED_ADMIN_EMAIL=admin@example.com -e SEED_ADMIN_NAME="Full Name" api seed prod
```

`deploy/ansible/teardown.yml`, run the same way, removes the containers, logs, tunnel and DNS record. The database and stored files are not touched.

### Security

- Containers run as unprivileged users with a read-only filesystem, no Linux capabilities, `no-new-privileges`, and memory and process limits. Only the API container gets the secrets (`/opt/elosung/api.env`, readable by root only).
- Visitors on `http://` are redirected to `https://`.
- Caddy listens on the server's own loopback address. Visitors only reach it through Cloudflare, which gives the real visitor address in `CF-Connecting-IP`.

### Logs and telemetry

| What | Where | Kept |
|---|---|---|
| Who is online, users per 30 seconds, minute, hour, day, week and month, and what each user did (screens, actions, refusals, app errors) | In the app: Settings → Activity, admins only | Entries 90 days, visits 13 months |
| Who changed which record | In the app: Settings → Audit log | For good |
| Every web request, signed in or not: `/opt/elosung/logs/caddy/access.log`, one JSON line each. `request.client_ip` is the visitor; sign-in headers, cookies and link tokens are left out | Server | A file is closed at 50 MB and deleted 90 days later, at most 20 files |
| API requests with route, status, time taken and user, and API errors: `docker logs elosung-api-1` | Server | Until the next deploy, at most 100 MB |
| Network bytes per container: `/opt/elosung/logs/netstats.jsonl`, every 5 minutes. Counters add up from the container's start | Server | 90 days |
| Processor and memory of the whole server: `sar -u`, `sar -r` | Server | As set in `/etc/sysstat/sysstat` |

## Whole stack on its own server

This stack runs on one Linux server with Docker: Caddy (HTTPS, web app, proxy to the API), the API, PostgreSQL and the backup job. Files: `deploy/docker-compose.prod.yml`, `deploy/Caddyfile`, `deploy/web/Dockerfile`, `backend/Dockerfile`, `deploy/backup/`.

### What the owner provides

- A Linux server with Docker Engine and the Compose plugin, ports 80 and 443 open.
- A domain (for example `app.example.com`) with a DNS A/AAAA record pointing at the server. Caddy obtains and renews the HTTPS certificate itself once DNS resolves.
- A Mailjet account with a validated sender domain, and its API key and secret key (see `docs/email.md`).
- A Cloudflare R2 bucket and an API token limited to it, for backups (see `docs/backup-restore.md`).

### First start

1. Copy the repository to the server.
2. Create `deploy/.env` from `.env.example`. Set:
   - `DOMAIN`, `ACME_EMAIL`;
   - `POSTGRES_PASSWORD`, `ELOSUNG_APP_PASSWORD`, `ELOSUNG_READONLY_PASSWORD` (long random values, for example `openssl rand -base64 32`);
   - `EMAIL_FROM` (an address on the domain validated in Mailjet), `MAILJET_API_KEY`, `MAILJET_SECRET_KEY`;
   - optionally `SENTRY_DSN` (and `SENTRY_ENVIRONMENT`) to send API errors and panics to Sentry. Left empty, nothing is sent. Only the API reports errors; the app does not;
   - optionally `EXPO_WEBHOOK_SECRET`, to offer Android builds to staff (see "Mobile apps");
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

### Updates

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

- Android: when a push to `main` changes `app/` and every check passes, GitHub starts a build at Expo (`android` job in `.github/workflows/ci.yml`, settings in `app/eas.json`). Expo reports the finished APK to `POST /api/v1/app-builds/expo`, and admins, store managers and marketers download the newest one from their dashboard. Customers and visitors do not see it, but anyone who is given the link can open it.
- The link stops working when Expo deletes the file; the dashboard then says so. To build again without a change, run the CI workflow on `main` from the GitHub Actions page. Do the same when a push that changed `app/` failed its checks and the fix was outside `app/`: that fix alone starts no build.
- When `packageManager` in `app/package.json` changes, set the same pnpm version in `app/eas.json`. Do not turn on `corepack` there: with a fixed Node version, Expo then fails to install pnpm.
- The API address `https://elosung.rw` is fixed in `app/eas.json`. Release builds do not allow plain `http://` addresses.
- For a debug APK on your own machine, run `pnpm exec expo prebuild`, then `android/gradlew assembleDebug`.
- Build the iOS app with `EXPO_PUBLIC_API_URL=https://<DOMAIN>`; the address is fixed at build time.
- iOS: TestFlight and the App Store need the owner's Apple Developer Program membership and signing set up in Xcode or EAS.

### Android build setup (once)

Do this before the first push to `main` that includes `app/eas.json`; until then the `android` job fails.

1. Create an account on [expo.dev](https://expo.dev).
2. Sign in, link the project and make the first build. Answer yes when asked to create an Android keystore: Expo keeps it, and every later build must be signed with it to install over the previous one.

   ```bash
   cd app
   npx eas-cli@28.5.0 login
   npx eas-cli@28.5.0 init
   npx eas-cli@28.5.0 build --platform android --profile production
   ```

   `init` writes the project id to `app/app.json`; commit it.
3. Create an access token on expo.dev (Account settings → Access tokens) and save it in GitHub as the repository secret `EXPO_TOKEN` (Settings → Secrets and variables → Actions).
4. Generate a secret with `openssl rand -hex 32`, set it as `expo_webhook_secret` in `deploy/ansible/group_vars/all.yml` and deploy.
5. Create the webhook; it asks for the secret from step 4:

   ```bash
   cd app
   npx eas-cli@28.5.0 webhook:create --event BUILD --url https://elosung.rw/api/v1/app-builds/expo
   ```

Builds finished before step 5 are not reported. Run the CI workflow on `main` once to get the first one on the dashboard.

## Website as an installed app

People can install the website from the browser: "Install app" in Chrome and Edge, or Share → "Add to Home Screen" on an iPhone. It opens without browser bars on the dashboard, or on sign-in when signed out. It updates with each deploy and needs a connection. Name, colours and icons: `app/public/manifest.json`; the icons are made from `app/assets/icon.png`.

## Search engines

- `app/public/robots.txt` and `app/public/sitemap.xml` list the three public pages. Add a new public page to the sitemap, to `PAGE_PATHS` in `app/src/public/PublicShell.tsx` and to the `@unlisted` line in `deploy/Caddyfile` and `deploy/ansible/templates/Caddyfile.j2`; Caddy marks every other page `noindex`.
- Each public page has its own title and description (`site.pages` in `app/src/i18n/`). Link previews use the fixed text in `app/public/index.html`.
- To have Google read the site, add `elosung.rw` in [Google Search Console](https://search.google.com/search-console) and submit `https://elosung.rw/sitemap.xml`.

## Not yet verified

- `deploy/ansible/teardown.yml` has passed a syntax check only.
- Installing the website as an app passed Chrome's own check on a local copy; it has not been tried on a phone or in Edge.
- GitHub started a build at Expo and the live site accepted Expo's report of it (2027-01-01); downloading from the dashboard and installing on a phone have not been confirmed.
- Sentry accepts the key from the Ansible server; no real error from the live API has been seen in Sentry yet.
- On the Ansible server, uploading a picture to Supabase storage and sending an email have not been tried yet.
- The whole stack (`deploy/docker-compose.prod.yml`) was checked with `docker compose config` and shell syntax checks only. Its two images build; it has not been deployed.
