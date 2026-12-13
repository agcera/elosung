#!/bin/sh
# Local S3-compatible storage (SeaweedFS): one access key from the environment, one private
# bucket, no admin UI. Development only; production uses a private R2 bucket.
set -eu

: "${STORAGE_ACCESS_KEY_ID:?set STORAGE_ACCESS_KEY_ID}"
: "${STORAGE_SECRET_ACCESS_KEY:?set STORAGE_SECRET_ACCESS_KEY}"
: "${STORAGE_BUCKET:?set STORAGE_BUCKET}"
case "$STORAGE_ACCESS_KEY_ID$STORAGE_SECRET_ACCESS_KEY$STORAGE_BUCKET" in
    *[!A-Za-z0-9._-]*) echo "storage keys and bucket may only use letters, digits, . _ -" >&2; exit 1 ;;
esac

umask 077
printf '{"identities":[{"name":"api","credentials":[{"accessKey":"%s","secretKey":"%s"}],"actions":["Read","Write","List","Tagging"]}]}' \
    "$STORAGE_ACCESS_KEY_ID" "$STORAGE_SECRET_ACCESS_KEY" > /tmp/s3.json
chown seaweed:seaweed /tmp/s3.json

# Creates the bucket once the server answers; a bucket that already exists is left alone.
(
    until echo "s3.bucket.list" | weed shell 2>/dev/null | grep -qw "$STORAGE_BUCKET" \
        || echo "s3.bucket.create -name $STORAGE_BUCKET" | weed shell 2>/dev/null | grep -q "created bucket"; do
        sleep 1
    done
) &

exec /entrypoint.sh mini -dir=/data -s3.config=/tmp/s3.json -admin.ui=false -admin.allowInsecureBind=false
