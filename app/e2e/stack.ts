/// <reference types="node" />
// Starts a throwaway stack for one Playwright run and removes it afterwards: a fresh database,
// the mail sink, the API and the Expo web server, with an activated admin and one public product.
// Database and storage settings come from the environment, else from backend/.env.
import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { existsSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

export const ports = { api: 18080, web: 18081, smtp: 11025 };
export const apiOrigin = `http://localhost:${ports.api}`;
export const webOrigin = `http://localhost:${ports.web}`;

const root = resolve(__dirname, '../..');
const backend = join(root, 'backend');

function dotenv(path: string): Record<string, string> {
  if (!existsSync(path)) return {};
  const out: Record<string, string> = {};
  for (const line of readFileSync(path, 'utf8').split('\n')) {
    const m = line.match(/^\s*([A-Z0-9_]+)\s*=\s*(.*?)\s*$/);
    if (m && m[2] !== '') out[m[1]] = m[2].replace(/^(['"])(.*)\1$/, '$2');
  }
  return out;
}

function setting(file: Record<string, string>, name: string): string {
  const v = process.env[name] || file[name];
  if (!v) throw new Error(`${name} is not set: add it to backend/.env (see .env.example)`);
  return v;
}

function withDatabase(url: string, db: string): string {
  const u = new URL(url);
  u.pathname = `/${db}`;
  return u.toString();
}

const ident = (name: string) => `"${name.replace(/"/g, '""')}"`;

function psql(url: string, sql: string) {
  execFileSync('psql', ['-v', 'ON_ERROR_STOP=1', '-qAt', url, '-c', sql], { stdio: ['ignore', 'pipe', 'inherit'] });
}

function start(cmd: string, args: string[], opts: { cwd: string; env: NodeJS.ProcessEnv; log: string }): ChildProcess {
  const out = openSync(opts.log, 'a');
  return spawn(cmd, args, { cwd: opts.cwd, env: opts.env, stdio: ['ignore', out, out], detached: true });
}

async function waitFor(url: string, seconds: number, what: string) {
  for (let i = 0; i < seconds; i++) {
    try {
      const res = await fetch(url);
      if (res.ok) return res;
    } catch {}
    await new Promise((r) => setTimeout(r, 1000));
  }
  throw new Error(`${what} did not start within ${seconds}s`);
}

async function json(res: Response) {
  if (!res.ok) throw new Error(`${res.url}: ${res.status} ${await res.text()}`);
  return res.json();
}

export default async function globalSetup() {
  const file = dotenv(join(backend, '.env'));
  const ownerUrl = setting(file, 'MIGRATION_DATABASE_URL');
  const appUrl = setting(file, 'DATABASE_URL');
  const db = `elosung_e2e_${randomBytes(4).toString('hex')}`;
  const dir = mkdtempSync(join(tmpdir(), 'elosung-e2e-'));
  const mailLog = join(dir, 'mail.log');
  writeFileSync(mailLog, '');
  const procs: ChildProcess[] = [];

  const teardown = async () => {
    for (const p of procs) {
      try {
        process.kill(-p.pid!, 'SIGTERM');
      } catch {}
    }
    await new Promise((r) => setTimeout(r, 500));
    try {
      psql(ownerUrl, `DROP DATABASE IF EXISTS ${db} WITH (FORCE)`);
    } catch (e) {
      console.error(`could not drop ${db}:`, e);
    }
    if (!process.env.E2E_KEEP_LOGS) rmSync(dir, { recursive: true, force: true });
    else console.log(`e2e logs kept in ${dir}`);
  };

  try {
    psql(ownerUrl, `CREATE DATABASE ${db}`);
    const owner = ident(decodeURIComponent(new URL(ownerUrl).username));
    const app = ident(decodeURIComponent(new URL(appUrl).username));
    // Same grants as deploy/db/init-roles.sh when the API connects as a separate role.
    if (app !== owner) {
      psql(
        withDatabase(ownerUrl, db),
        `REVOKE CREATE ON SCHEMA public FROM PUBLIC;
         GRANT USAGE ON SCHEMA public TO ${app};
         ALTER DEFAULT PRIVILEGES FOR ROLE ${owner} IN SCHEMA public GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO ${app};
         ALTER DEFAULT PRIVILEGES FOR ROLE ${owner} IN SCHEMA public GRANT USAGE, SELECT ON SEQUENCES TO ${app};`,
      );
    }

    const env: NodeJS.ProcessEnv = {
      ...process.env,
      MIGRATION_DATABASE_URL: withDatabase(ownerUrl, db),
      DATABASE_URL: withDatabase(appUrl, db),
      RUN_MIGRATIONS: 'true',
      BIND_ADDR: `127.0.0.1:${ports.api}`,
      APP_BASE_URL: webOrigin,
      CORS_ORIGINS: webOrigin,
      COOKIE_SECURE: 'false',
      TRUST_PROXY: 'false',
      EMAIL_PROVIDER: 'smtp',
      SMTP_HOST: '127.0.0.1',
      SMTP_PORT: String(ports.smtp),
      SMTP_TLS: 'none',
      EMAIL_FROM: 'no-reply@example.test',
      STORAGE_ENDPOINT: setting(file, 'STORAGE_ENDPOINT'),
      STORAGE_BUCKET: setting(file, 'STORAGE_BUCKET'),
      STORAGE_ACCESS_KEY_ID: setting(file, 'STORAGE_ACCESS_KEY_ID'),
      STORAGE_SECRET_ACCESS_KEY: setting(file, 'STORAGE_SECRET_ACCESS_KEY'),
      STORAGE_REGION: process.env.STORAGE_REGION || file.STORAGE_REGION || 'auto',
      SENTRY_DSN: '',
      EXPO_WEBHOOK_SECRET: randomBytes(18).toString('base64url'),
      EXPO_PUBLIC_API_URL: apiOrigin,
      CI: '1',
    };

    procs.push(start('node', [join(__dirname, 'smtp-sink.mjs'), mailLog, String(ports.smtp)], { cwd: dir, env, log: join(dir, 'smtp.log') }));
    execFileSync('cargo', ['build', '--quiet'], { cwd: backend, env, stdio: 'inherit' });
    const bin = join(backend, 'target/debug/elosung-api');
    procs.push(start(bin, [], { cwd: backend, env, log: join(dir, 'api.log') }));
    procs.push(start('pnpm', ['exec', 'expo', 'start', '--web', '--port', String(ports.web)], { cwd: join(root, 'app'), env, log: join(dir, 'web.log') }));
    await waitFor(`${apiOrigin}/api/v1/health`, 120, 'the API');

    const email = `admin-${randomBytes(4).toString('hex')}@example.test`;
    const password = randomBytes(18).toString('base64url');
    const printed = execFileSync(bin, ['seed', 'prod'], {
      cwd: backend,
      env: { ...env, SEED_ADMIN_EMAIL: email, SEED_ADMIN_NAME: 'E2E Admin' },
      encoding: 'utf8',
    });
    const token = printed.match(/token=([A-Za-z0-9_-]+)/)?.[1];
    if (!token) throw new Error('seed prod printed no activation link');
    const api = `${apiOrigin}/api/v1`;
    const post = (path: string, body: unknown, auth?: string) =>
      fetch(`${api}${path}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', ...(auth ? { Authorization: `Bearer ${auth}` } : {}) },
        body: JSON.stringify(body),
      });
    const activated = await post('/auth/activate', { token, password });
    if (!activated.ok) throw new Error(`activation failed: ${activated.status}`);
    const session = await json(await post('/auth/login', { identifier: email, password, client: 'mobile' }));
    const category = await json(await post('/categories', { name_en: 'Electrical', name_rw: 'Amashanyarazi' }, session.access_token));
    await json(
      await post(
        '/products',
        { category_id: category.id, name_en: 'Socket', name_rw: 'Soketi', unit: 'pc', price: '3000' },
        session.access_token,
      ),
    );

    // Builds the web bundle once so the first test does not wait for it.
    const index = await (await waitFor(`${webOrigin}/`, 240, 'the web app')).text();
    const bundle = index.match(/src="(\/[^"]*\.bundle[^"]*)"/)?.[1];
    if (bundle) await waitFor(`${webOrigin}${bundle}`, 600, 'the web bundle');

    process.env.E2E_ADMIN_EMAIL = email;
    process.env.E2E_ADMIN_PASSWORD = password;
    process.env.E2E_MAIL_LOG = mailLog;
    process.env.E2E_API_URL = apiOrigin;
    process.env.E2E_EXPO_WEBHOOK_SECRET = env.EXPO_WEBHOOK_SECRET;
  } catch (e) {
    console.error(`e2e stack failed; logs in ${dir}`);
    process.env.E2E_KEEP_LOGS = '1';
    await teardown();
    throw e;
  }
  return teardown;
}
