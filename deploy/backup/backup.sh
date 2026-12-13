#!/bin/sh
# Dumps the database every BACKUP_INTERVAL_HOURS to r2:$BACKUP_BUCKET and deletes dumps older than BACKUP_KEEP_DAYS.
# Run once with `backup.sh once`.
set -eu

run() {
  name="elosung-$(date -u +%Y%m%dT%H%M%SZ).dump"
  file="/tmp/$name"
  pg_dump -Fc -f "$file"
  rclone copyto "$file" "r2:$BACKUP_BUCKET/$name"
  rm -f "$file"
  rclone delete "r2:$BACKUP_BUCKET" --min-age "${BACKUP_KEEP_DAYS}d" --include "elosung-*.dump"
  echo "$(date -u +%FT%TZ) backup ok: $name"
}

if [ "${1:-}" = "once" ]; then
  run
  exit 0
fi

while true; do
  run || echo "$(date -u +%FT%TZ) backup FAILED" >&2
  sleep $((BACKUP_INTERVAL_HOURS * 3600))
done
