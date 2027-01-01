# E,Losung Ltd — inventory, sales and customer management

| Path | What |
|---|---|
| `backend/` | Rust API (Axum, SQLx) and PostgreSQL migrations |
| `app/` | Expo (React Native + TypeScript) app for web, Android and iOS |
| `deploy/` | Docker Compose (development and production), Caddy, backup job, database role setup, Render image (`deploy/render/`, with `render.yaml`) |
| `docs/` | Deployment, backup/restore, email setup, requirements checklist, translation checklist |
| `.agents/plans/` | Implementation plan and database design |

## Prerequisites

- Rust (stable) with `rustfmt` and `clippy`
- Node.js 24 and pnpm (`npm install -g corepack@latest && corepack enable`; older corepack cannot run pnpm 12; the version is pinned in `app/package.json`)
- Docker (OrbStack or Docker Desktop)

## Local development

Run `make` to list the shortcuts in the root `Makefile` (`make up`, `make api`, `make web`, `make test`, `make e2e`, and more). They read settings from `backend/.env`. GNU make is built into macOS and Linux; on Windows install it (for example `winget install GnuWin32.Make`) or use Git Bash. The steps below are the same commands written out.

1. Copy `.env.example` to `deploy/.env` and `backend/.env`, then set your own passwords.
2. Start PostgreSQL, object storage (S3-compatible SeaweedFS, which creates the bucket and key from `STORAGE_*`) and the mail catcher. Every port is bound to 127.0.0.1:

   ```bash
   docker compose -f deploy/docker-compose.yml --env-file deploy/.env up -d
   ```

   Mailpit's inbox is at http://localhost:8025. Product images, attachments and issued invoice and proforma PDFs are kept in the storage bucket, not the database.
3. Apply migrations and fill the database. `make seed-dev` loads the company data from `backend/seeds/company.json` and adds sample stores, products, stock, staff of every role, customers, sales, payments, proformas, expenses and quote requests, all made through the API. It prints the accounts and one password for all of them (set `SEED_DEV_PASSWORD` to choose it). It runs once, on an empty database, and refuses when `COOKIE_SECURE=true`. `make db-reset` erases the local database (all tables and data) and re-applies migrations so you can seed again; it also refuses when `COOKIE_SECURE=true`. Files already in the storage bucket are left in place. For only the company data and an admin activation link, use `make seed-prod SEED_ADMIN_EMAIL=you@example.com`:

   ```bash
   make migrate
   ```

   ```bash
   make seed-dev
   ```

4. Run the API:

   ```bash
   make api
   ```

   To rebuild and restart on every backend change, install `watchexec` once (`cargo install --locked watchexec-cli@2.9.1`) and run `make api-watch` instead.

   Health check: `GET http://localhost:8080/api/v1/health`. Further staff accounts are created by an admin in the app; each receives an activation email.
5. Run the app:

   ```bash
   cd app && pnpm install && EXPO_PUBLIC_API_URL=http://localhost:8080 pnpm web
   ```

   `EXPO_PUBLIC_API_URL` is the API origin (without `/api/v1`) and is built into the app; it defaults to `http://localhost:8080`. The web app must run on an origin listed in `CORS_ORIGINS`.

## Tests

Backend tests (`backend/api/tests/`) create throwaway databases, so `DATABASE_URL` must point at a server where that user can create databases (for example the Compose `postgres` superuser). They use an in-memory mailer; set `PDF_SAMPLE_DIR` to keep the rendered sample PDFs.

- `db_checks.rs`: every CHECK constraint is broken once and must be refused by name; fails if a new constraint has no case.
- `db_triggers.rs`: every error a trigger can raise, every role check inside triggers, and every blocked change on append-only tables; fails if a migration adds a `RAISE` or role check without a case.
- `db_rules.rs`: stock, ledger, posting, discount, payment and audit rules as whole scenarios.
- `roles_api.rs`: every API route against every role and no sign-in; fails if a route has no row.
- `activity_api.rs`, `auth_api.rs`, `stock_api.rs`, `proforma_api.rs`, `sales_api.rs`, `reports_api.rs`, `site_api.rs`: API behaviour.

```bash
cd backend && DATABASE_URL=postgres://elosung_migrator:<password>@localhost:5432/postgres cargo test
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo llvm-cov --summary-only   # coverage; needs cargo-llvm-cov and the llvm-tools-preview component
```

App (jest: helpers, shared components, and the sale, payment, proforma, purchase and product forms against a fake API):

```bash
cd app && pnpm exec tsc --noEmit && pnpm exec expo lint && pnpm test && pnpm exec expo export --platform web
pnpm test:coverage   # writes app/coverage/
```

End-to-end (web, Playwright, `app/e2e/`): signed-out pages, admin screens at desktop and phone sizes, and one business day across every role (`flows.spec.ts`: purchase with an attached file, transfer, sale, invoice and payment, proforma, proforma to invoice, customer portal). Each run starts its own stack (`e2e/stack.ts`): a new database next to the one in `backend/.env`, the API on port 18080, an SMTP sink, the web app on port 18081, and an admin with a random password; it removes the database when the run ends. It needs `MIGRATION_DATABASE_URL`, `DATABASE_URL` and `STORAGE_*` in `backend/.env` (or the environment), the Compose services running, and `psql` on the path. Install the browser once, then run:

```bash
cd app && pnpm exec playwright install --only-shell chromium
```

```bash
cd app && pnpm exec playwright test
```

Set `E2E_KEEP_LOGS=1` to keep the API, web and mail logs. Files uploaded during a run stay in the development bucket. Only failed sign-ins count toward the limit (per 15 minutes: 10 per account from one IP address, 100 per IP address; 30 per account from addresses it has never signed in from, so the owner's usual connection is never blocked; IPv6 addresses count per /64).

CI (`.github/workflows/ci.yml`) runs all of the above: backend tests with coverage, app checks with coverage, and the end-to-end suite against a fresh database with a throwaway admin.

## Database

All business rules are enforced by PostgreSQL itself (constraints, triggers and an append-only audit log). They hold even for changes made directly in the database. See `.agents/plans/2026-12-12-database-design.md`.

There are three database roles:
- `elosung_migrator` owns the schema and runs migrations.
- `elosung_app` is what the running API uses. It cannot modify the audit log or the stock ledger.
- `elosung_readonly` is for reporting and backups.

## Production

See `docs/deploy.md` (server, domain, first start, updates, mobile builds) or `docs/deploy-render.md` (Render and Supabase, free plans), `docs/backup-restore.md` and `docs/email.md`. `docs/requirements-checklist.md` maps the brief to what is built and tested.
