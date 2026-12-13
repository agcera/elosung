#!/bin/sh
# Restores the newest dump into a scratch database, prints row counts, then drops it.
# Usage: docker compose -f deploy/docker-compose.prod.yml exec backup restore-drill.sh [dump-name]
set -eu

name="${1:-$(rclone lsf "r2:$BACKUP_BUCKET" --include "elosung-*.dump" | sort | tail -n 1)}"
[ -n "$name" ] || { echo "no dumps in r2:$BACKUP_BUCKET" >&2; exit 1; }
file="/tmp/$name"
db="elosung_restore_drill"

rclone copyto "r2:$BACKUP_BUCKET/$name" "$file"
dropdb --if-exists "$db"
createdb "$db"
trap 'dropdb --if-exists "$db"; rm -f "$file"' EXIT
pg_restore --no-owner --exit-on-error -d "$db" "$file"
echo "restored $name"
psql -d "$db" -At -c "
  SELECT 'users', count(*) FROM users
  UNION ALL SELECT 'products', count(*) FROM products
  UNION ALL SELECT 'sales', count(*) FROM sales
  UNION ALL SELECT 'payments', count(*) FROM payments
  UNION ALL SELECT 'stock_movements', count(*) FROM stock_movements
  UNION ALL SELECT 'audit_log', count(*) FROM audit_log"
