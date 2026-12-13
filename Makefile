# Everyday commands. Needs GNU make (macOS and Linux have it; on Windows use Git Bash,
# MSYS2, `choco install make` or `winget install GnuWin32.Make`).
# Settings come from backend/.env (copy .env.example there and to deploy/.env first).
# Values in .env must not contain `$`; make would treat it as a variable.

-include backend/.env
export

COMPOSE      = docker compose -f deploy/docker-compose.yml --env-file deploy/.env
COMPOSE_PROD = docker compose -f deploy/docker-compose.prod.yml --env-file deploy/.env
# sqlx tests create throwaway databases, so they run as the schema owner.
TEST_DATABASE_URL ?= $(MIGRATION_DATABASE_URL)

.DEFAULT_GOAL := help
.PHONY: help install up down logs api api-watch migrate db-reset seed-dev seed-prod web test test-backend test-app e2e e2e-browser \
	lint fmt coverage audit check prod-config prod-up prod-down prod-seed

help:
	@echo Local services
	@echo - make up - start PostgreSQL, object storage and Mailpit
	@echo - make down - stop them, keeping data
	@echo - make logs - follow their logs
	@echo Run
	@echo - make install - install app packages
	@echo - make api - run the API and apply migrations
	@echo - make api-watch - same, restarting on backend changes, needs watchexec
	@echo - make migrate - apply migrations only
	@echo - make db-reset - erase the local database and re-apply migrations, development only
	@echo - make seed-dev - company data plus sample data, empty database only
	@echo - make seed-prod SEED_ADMIN_EMAIL=... - company data and the first admin
	@echo - make web - run the web app on port 8081
	@echo Checks
	@echo - make test - backend and app tests
	@echo - make test-backend - backend tests, as TEST_DATABASE_URL or the schema owner
	@echo - make test-app - app type check, lint and unit tests
	@echo - make e2e - browser tests on a throwaway stack, needs make up and psql
	@echo - make e2e-browser - install the browser for e2e, once
	@echo - make lint - rustfmt check and clippy
	@echo - make fmt - format Rust code
	@echo - make coverage - backend and app coverage
	@echo - make audit - dependency advisories
	@echo - make check - lint, then all tests
	@echo Production, settings in deploy/.env
	@echo - make prod-config - validate the production Compose file
	@echo - make prod-up - build and start production
	@echo - make prod-down - stop production
	@echo - make prod-seed SEED_ADMIN_EMAIL=... SEED_ADMIN_NAME=... - company data and the first admin

install:
	cd app && pnpm install --frozen-lockfile

up:
	$(COMPOSE) up -d

down:
	$(COMPOSE) down

logs:
	$(COMPOSE) logs -f

api: export RUN_MIGRATIONS = true
api:
	cd backend && cargo run

api-watch: export RUN_MIGRATIONS = true
api-watch:
	cd backend && watchexec --restart --watch api/src --watch migrations --watch seeds --exts rs,sql,json -- cargo run

migrate:
	cd backend && cargo run -- migrate

db-reset:
	cd backend && cargo run -- reset

seed-dev:
	cd backend && cargo run -- seed dev

seed-prod:
	$(if $(SEED_ADMIN_EMAIL),,$(error usage: make seed-prod SEED_ADMIN_EMAIL=you@example.com SEED_ADMIN_NAME="Full Name"))
	cd backend && cargo run -- seed prod

web:
	cd app && pnpm exec expo start --web --port 8081

test:
	$(MAKE) -j2 --no-print-directory test-backend test-app

test-backend: export DATABASE_URL = $(TEST_DATABASE_URL)
test-backend:
	cd backend && cargo test

test-app:
	cd app && pnpm exec tsc --noEmit
	cd app && pnpm exec expo lint
	cd app && pnpm test

e2e:
	cd app && pnpm exec playwright test

e2e-browser:
	cd app && pnpm exec playwright install --only-shell chromium

lint:
	cd backend && cargo fmt --check
	cd backend && cargo clippy --all-targets -- -D warnings

fmt:
	cd backend && cargo fmt

coverage: export DATABASE_URL = $(TEST_DATABASE_URL)
coverage:
	cd backend && cargo llvm-cov --summary-only
	cd app && pnpm test:coverage

audit:
	cd backend && cargo audit
	cd app && pnpm audit --prod --audit-level high

check: lint test

prod-config:
	$(COMPOSE_PROD) config -q

prod-up:
	$(COMPOSE_PROD) up -d --build

prod-down:
	$(COMPOSE_PROD) down

prod-seed:
	$(if $(SEED_ADMIN_EMAIL),,$(error usage: make prod-seed SEED_ADMIN_EMAIL=you@example.com SEED_ADMIN_NAME="Full Name"))
	$(COMPOSE_PROD) exec -e SEED_ADMIN_EMAIL=$(SEED_ADMIN_EMAIL) -e SEED_ADMIN_NAME="$(or $(SEED_ADMIN_NAME),Administrator)" api elosung-api seed prod
