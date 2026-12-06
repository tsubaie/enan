#!/bin/sh
# The browser journeys (e2e/) against an image, as an install runs it: an empty PostgreSQL, the
# image's own migrations and seeding, and the first administrator from ADMIN_EMAIL. The app listens
# on localhost (port E2E_PORT, 8000 by default) because, outside local development, it answers only
# for the host in APP_URL.
#   [E2E_PORT=8100] scripts/build/e2e-image.sh <image> [playwright arguments...]
set -eu
image=$1
shift
name=enan-e2e-${GITHUB_RUN_NUMBER:-local}-${GITHUB_RUN_ATTEMPT:-0}
port=${E2E_PORT:-8000}
export E2E_BASE_URL=http://localhost:$port E2E_EMAIL=e2e@example.com E2E_PASSWORD=e2e-only-0123456789abc
cleanup() {
  docker rm -f "$name" "$name-db" >/dev/null 2>&1 || true
  docker network rm "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT
docker network create "$name" >/dev/null
docker run -d --name "$name-db" --network "$name" \
  -e POSTGRES_USER=enan -e POSTGRES_DB=enan -e POSTGRES_PASSWORD=e2e postgres:19 >/dev/null
for _ in $(seq 1 60); do
  docker exec "$name-db" psql -h 127.0.0.1 -U enan -d enan -c 'select 1' >/dev/null 2>&1 && break
  sleep 2
done
docker run -d --name "$name" --network "$name" -p 127.0.0.1:$port:8000 \
  -e APP_ENV=production -e APP_DEBUG=false -e APP_KEY="base64:$(openssl rand -base64 32)" \
  -e APP_URL="$E2E_BASE_URL" -e DB_CONNECTION=postgres \
  -e DATABASE_URL="postgres://enan:e2e@$name-db/enan" \
  -e SESSION_DRIVER=database -e CACHE_STORE=database -e QUEUE_CONNECTION=database \
  -e ADMIN_EMAIL="$E2E_EMAIL" -e ADMIN_PASSWORD="$E2E_PASSWORD" "$image" >/dev/null
for _ in $(seq 1 60); do
  curl -sf "$E2E_BASE_URL/health" | grep -q '"db":true' && break
  sleep 2
done
npx playwright test "$@" || { docker logs "$name" 2>&1 | tail -40; exit 1; }
