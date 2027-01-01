# Backup and restore

## Supabase database (Ansible deployment)

`.github/workflows/backup.yml` dumps the database every day at 01:30 UTC to a private bucket. In the GitHub repository, add these **secrets**:

| Secret | Value |
|---|---|
| `BACKUP_PGHOST`, `BACKUP_PGPORT` | Session pooler host, `5432` |
| `BACKUP_PGUSER`, `BACKUP_PGPASSWORD` | `postgres.<project-ref>` and the database password (the read-only role cannot read sign-in sessions, so it cannot make a complete dump) |
| `BACKUP_S3_ENDPOINT`, `BACKUP_S3_REGION` | Supabase S3 endpoint and region |
| `BACKUP_S3_ACCESS_KEY_ID`, `BACKUP_S3_SECRET_ACCESS_KEY` | The Supabase S3 key pair |
| `BACKUP_BUCKET` | The backups bucket |

Then add the repository **variable** `BACKUP_ENABLED` = `true` (and optionally `BACKUP_KEEP_DAYS`, default 14), and run the job once by hand under Actions → Database backup → Run workflow. Change the secrets whenever the app moves to another Supabase project.

Backups are kept in the same Supabase project as the database, so they do not protect against losing the project itself. Download a dump now and then, or point the job at a second provider. Uploaded files are not in the dumps.

The rest of this page is about the whole stack on its own server.

## How backups run

The `backup` service (`deploy/backup/`) runs `pg_dump -Fc` every `BACKUP_INTERVAL_HOURS` (default 24) and uploads the file to `r2:$R2_BUCKET/elosung-<UTC time>.dump`. Dumps older than `BACKUP_KEEP_DAYS` (default 30) are deleted from the bucket. Product pictures and other uploaded files are in the S3 storage, not in the dumps.

It connects as `elosung_migrator`, the schema owner: the read-only role cannot read sign-in sessions and tokens, so it cannot make a complete dump.

## R2 setup (owner)

1. In Cloudflare, create an R2 bucket (for example `elosung-backups`).
2. Create an R2 API token with Object Read & Write limited to that bucket.
3. Put the account ID, bucket name, access key ID and secret in `deploy/.env` (`R2_*`).

The job sets `no_check_bucket`, because a token limited to one bucket cannot check that the bucket exists (Cloudflare's rclone guide).

## Commands

Run from the repository root; `C` stands for `docker compose -f deploy/docker-compose.prod.yml --env-file deploy/.env`.

- Back up now: `C exec backup backup.sh once`
- List backups: `C exec backup sh -c 'rclone lsf r2:$BACKUP_BUCKET'`
- Logs: `C logs backup`

## Monthly restore drill

```bash
C exec backup restore-drill.sh
```

It downloads the newest dump (or the one named as an argument), restores it into a scratch database `elosung_restore_drill`, prints row counts for users, products, sales, payments, stock movements and the audit log, then drops the scratch database. Compare the counts with the live system and note the date.

## Restoring production

1. Stop the API: `C stop api caddy`.
2. Download the dump: `C exec backup sh -c 'rclone copyto r2:$BACKUP_BUCKET/<name> /tmp/restore.dump'`.
3. Recreate the database and restore:

   ```bash
   C exec backup sh -c 'dropdb elosung && createdb elosung && pg_restore --exit-on-error -d elosung /tmp/restore.dump'
   ```

   Ownership and grants come from the dump; the roles already exist in the server.
4. Start again: `C start api caddy`, then check `/api/v1/health` and sign in.

## Not yet verified

The scripts have passed a shell syntax check only. No backup, upload or restore has been confirmed against a real bucket or database, including the GitHub job for Supabase.
