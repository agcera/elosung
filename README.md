# E,Losung Ltd — inventory, sales and customer management

| Path | What |
|---|---|
| `backend/` | Rust API (Axum, SQLx) and PostgreSQL migrations |
| `app/` | Expo (React Native + TypeScript) app for web, Android and iOS |
| `deploy/` | Docker Compose (development and production), Caddy, backup job, database role setup |
| `docs/` | Deployment, backup/restore, email setup, requirements checklist, translation checklist |
| `.agents/plans/` | Implementation plan and database design |

## Prerequisites

- Rust (stable) with `rustfmt` and `clippy`
- Node.js 24 and pnpm (`npm install -g corepack@latest && corepack enable`; older corepack cannot run pnpm 12; the version is pinned in `app/package.json`)
- Docker (OrbStack or Docker Desktop)

## Local development

1. Copy `.env.example` to `deploy/.env` and `backend/.env`, then set your own passwords.
2. Start PostgreSQL and the mail catcher:

   ```bash
   docker compose -f deploy/docker-compose.yml --env-file deploy/.env up -d
   ```

   Mailpit's inbox is at http://localhost:8025.
3. Run the API, applying migrations as the schema owner:

   ```bash
   cd backend && set -a && . ./.env && set +a && RUN_MIGRATIONS=true cargo run
   ```

   Health check: `GET http://localhost:8080/api/v1/health`.
4. Create the first administrator. It prints a one-time activation link (valid 48 hours) where the password is set; no default password exists:

   ```bash
   cd backend && set -a && . ./.env && set +a && cargo run -- bootstrap-admin admin@example.com "Full Name"
   ```

   Further staff accounts are created by an admin in the app; each receives an activation email.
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
- `auth_api.rs`, `stock_api.rs`, `proforma_api.rs`, `sales_api.rs`, `reports_api.rs`, `site_api.rs`: API behaviour.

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

End-to-end (web, Playwright, `app/e2e/`): signed-out pages, admin screens at desktop and phone sizes, and one business day across every role (`flows.spec.ts`: purchase and transfer, sale, invoice and payment, proforma, proforma to invoice, customer portal). The flows read invitation links from a local SMTP sink. Start the sink and point the API at it (`EMAIL_PROVIDER=smtp`, `SMTP_HOST=127.0.0.1`, `SMTP_PORT=1025`, `SMTP_TLS=none`), start the API and `pnpm exec expo start --web --port 8081`, install the browser once with `pnpm exec playwright install --only-shell chromium`, then:

```bash
cd app
node e2e/smtp-sink.mjs e2e-mail.log &
E2E_ADMIN_EMAIL=<admin email> E2E_ADMIN_PASSWORD=<password> E2E_MAIL_LOG=e2e-mail.log pnpm exec playwright test
```

Without the admin variables only the signed-out tests run; without `E2E_MAIL_LOG` the flows are skipped. The flows add uniquely named stores, products, staff and customers on every run, so use a development database. Only failed sign-ins count toward the limit (per 15 minutes: 10 per account from one IP address, 100 per IP address; 30 per account from addresses it has never signed in from, so the owner's usual connection is never blocked; IPv6 addresses count per /64). `E2E_BASE_URL` and `E2E_API_URL` point the tests at other addresses.

CI (`.github/workflows/ci.yml`) runs all of the above: backend tests with coverage, app checks with coverage, and the end-to-end suite against a fresh database with a throwaway admin.

## Database

All business rules are enforced by PostgreSQL itself (constraints, triggers and an append-only audit log). They hold even for changes made directly in the database. See `.agents/plans/2026-12-12-database-design.md`.

There are three database roles:
- `elosung_migrator` owns the schema and runs migrations.
- `elosung_app` is what the running API uses. It cannot modify the audit log or the stock ledger.
- `elosung_readonly` is for reporting and backups.

## Production

See `docs/deploy.md` (server, domain, first start, updates, mobile builds), `docs/backup-restore.md` and `docs/email.md`. `docs/requirements-checklist.md` maps the brief to what is built and tested.
