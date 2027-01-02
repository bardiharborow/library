#!/bin/sh
# Makes what `compose.yaml` needs: random secrets, empty files for the secrets that others give you,
# and a folder for certificates. Run it as root. Running it again never changes an existing secret.
set -eu
cd "$(dirname "$0")"
[ "$(id -u)" = 0 ] || { echo "run this as root, because the files must belong to the users in the containers" >&2; exit 1; }

umask 077
mkdir -p secrets data/caddy
random() { head -c 32 /dev/urandom | base64 | tr -d '\n'; }

[ -s secrets/secret_key ] || random > secrets/secret_key
[ -s secrets/backup_key ] || random > secrets/backup_key
# No characters that mean something in an address
[ -s secrets/db_password ] || random | tr '+/=' 'abc' > secrets/db_password
# The network between them stays on this server.
[ -s secrets/database_url ] || printf 'postgres://library:%s@db/library?sslmode=disable' "$(cat secrets/db_password)" > secrets/database_url

missing=""
for name in oidc_client_secret s3_web_key_id s3_web_secret s3_worker_key_id s3_worker_secret backup_key_id backup_secret; do
    [ -e "secrets/$name" ] || : > "secrets/$name"
    [ -s "secrets/$name" ] || missing="$missing $name"
done

# 65532 is the app's user, and 999 the one of PostgreSQL. Containers see these files as they are here.
chown 65532:65532 secrets/* data/caddy
chown 999:999 secrets/db_password
chmod 400 secrets/*
# The containers' users don't need to list the folder.
chmod 711 secrets data

echo "Keep a copy of secrets/backup_key somewhere else. Nobody can read the backups without it."
if [ -n "$missing" ]; then
    echo "Still empty, in secrets/:$missing"
    exit 1
fi
