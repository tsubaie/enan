#!/bin/sh
# ADMIN-B54: the image does what an install uses it for. It starts on an empty PostgreSQL, migrates
# and seeds itself, reports this commit at /health, and backs up and restores.
#   scripts/build/smoke-image.sh <image> <platform> <revision>
set -eu
image=$1 platform=$2 revision=$3
name=ci-enan-smoke-${GITHUB_RUN_NUMBER:-local}-${GITHUB_RUN_ATTEMPT:-0}-$(echo "$platform" | tr / -)
cleanup() {
  docker rm -f "$name" "$name-db" >/dev/null 2>&1 || true
  docker network rm "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT
docker network create "$name" >/dev/null
docker run -d --name "$name-db" --network "$name" \
  -e POSTGRES_USER=enan -e POSTGRES_DB=enan -e POSTGRES_PASSWORD=smoke pgvector/pgvector:pg19 >/dev/null
# Over TCP: while the database initialises, its temporary server answers on the socket only.
for _ in $(seq 1 60); do
  docker exec "$name-db" psql -h 127.0.0.1 -U enan -d enan -c 'select 1' >/dev/null 2>&1 && break
  sleep 2
done
docker run -d --name "$name" --platform "$platform" --network "$name" -p 127.0.0.1::8000 \
  -e APP_ENV=production -e APP_DEBUG=false -e APP_KEY="base64:$(openssl rand -base64 32)" \
  -e APP_URL=http://localhost:8000 -e DB_CONNECTION=postgres \
  -e DATABASE_URL="postgres://enan:smoke@$name-db/enan" \
  -e SESSION_DRIVER=database -e CACHE_STORE=database -e QUEUE_CONNECTION=database \
  -e ADMIN_EMAIL=smoke@example.com -e ADMIN_PASSWORD=ci-smoke-only-0123456789 "$image" >/dev/null
port=$(docker port "$name" 8000/tcp | head -n 1 | sed 's/.*://')
# Outside local development the app answers only for the host in APP_URL.
health() { curl -sf -H 'Host: localhost:8000' "http://127.0.0.1:$port/health" || true; }
healthy() {
  for _ in $(seq 1 60); do
    body=$(health)
    case "$body" in *'"db":true'*) echo "healthy: $body"; return 0 ;; esac
    sleep 3
  done
  docker logs "$name" | tail -50
  echo "::error::the $platform image did not become healthy"
  return 1
}
healthy
health | grep -q "\"revision\":\"$revision\"" \
  || { echo "::error::/health does not report revision $revision"; exit 1; }
docker exec "$name" ./enan-rust migrate --force
sql() { docker exec "$name-db" psql -h 127.0.0.1 -U enan -d enan -v ON_ERROR_STOP=1 -Atc "$1"; }
test "$(sql "SELECT count(*) FROM pg_extension WHERE extname = 'vector'")" = 1 \
  || { echo "::error::pgvector extension was not enabled on startup"; exit 1; }
backup=$(docker exec "$name" ./enan-rust backup:create | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
test -n "$backup" || { echo "::error::backup:create wrote no backup"; exit 1; }
docker exec "$name" ./enan-rust backup:restore "$backup"
test "$(sql "SELECT count(*) FROM pg_extension WHERE extname = 'vector'")" = 1 \
  || { echo "::error::pgvector extension was not preserved across restore"; exit 1; }
healthy
# ADMIN-B78 / SEARCH-B13: a backup from before a table or pgvector existed restores too, and gets both afterwards.
sql "DROP TABLE oauth_tokens, oauth_grants, oauth_clients; DELETE FROM migrations WHERE migration LIKE '%create_oauth_tables'"
# Remove the entire embedding schema first. Dropping the extension with CASCADE would
# leave tables without their vector columns and prevent CREATE TABLE IF NOT EXISTS from repairing them.
sql "DROP TABLE task_embeddings, note_chunks, person_embeddings, committee_embeddings,
       committee_decision_embeddings, kpi_embeddings, embedding_dirty_records;
     DROP EXTENSION vector;
     DELETE FROM migrations WHERE migration IN
       ('2026_12_24_000000_enable_pgvector_if_available', '2026_12_24_100000_create_embedding_tables')"
older=$(docker exec "$name" ./enan-rust backup:create | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
docker exec "$name" ./enan-rust migrate --force
docker exec "$name" ./enan-rust backup:restore "$older"
test "$(sql "SELECT to_regclass('oauth_tokens') IS NOT NULL")" = t \
  || { echo "::error::the restored backup was not brought up to date"; exit 1; }
test "$(sql "SELECT count(*) FROM pg_extension WHERE extname = 'vector'")" = 1 \
  || { echo "::error::pgvector extension was not re-enabled after restoring an older backup"; exit 1; }
test "$(sql "SELECT count(*) FROM information_schema.columns
             WHERE table_schema = 'public' AND column_name = 'embedding' AND udt_name = 'vector'
               AND table_name IN ('task_embeddings', 'note_chunks', 'person_embeddings',
                                  'committee_embeddings', 'committee_decision_embeddings', 'kpi_embeddings')")" = 6 \
  || { echo "::error::the restored backup is missing vector columns"; exit 1; }
test "$(sql "SELECT to_regclass('embedding_dirty_records') IS NOT NULL")" = t \
  || { echo "::error::the restored backup is missing the embedding queue"; exit 1; }
healthy
docker image inspect "$image" --format 'image size: {{.Size}} bytes'
