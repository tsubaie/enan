#!/bin/sh
# The browser journeys (e2e/) against the app built from this checkout, started as the image starts
# it: migrations, seeding with the first administrator from ADMIN_EMAIL, the queue worker, the
# scheduler and the server, in production mode. E2E_DATABASE_URL is emptied first, so its database
# must be named *_e2e. CI runs this in its own job, beside the image build.
#   E2E_DATABASE_URL=postgres://enan@127.0.0.1/enan_e2e [E2E_PORT=8100] scripts/build/e2e.sh [playwright arguments...]
# CACHE_STORE and QUEUE_CONNECTION default to database; CI runs them on Redis (with REDIS_URL).
set -eu
case "${E2E_DATABASE_URL:-}" in
  */*_e2e) ;;
  *) echo "Set E2E_DATABASE_URL to a database named *_e2e: this script empties it." >&2; exit 1 ;;
esac
port=${E2E_PORT:-8000}
export E2E_BASE_URL=http://localhost:$port E2E_EMAIL=e2e@example.com E2E_PASSWORD=e2e-only-0123456789abc
export APP_ENV=production APP_DEBUG=false APP_KEY="base64:$(openssl rand -base64 32)" APP_URL=$E2E_BASE_URL \
  DB_CONNECTION=postgres DATABASE_URL=$E2E_DATABASE_URL SESSION_DRIVER=database \
  CACHE_STORE=${CACHE_STORE:-database} QUEUE_CONNECTION=${QUEUE_CONNECTION:-database} \
  MCP_ENABLED=true ADMIN_EMAIL=$E2E_EMAIL ADMIN_PASSWORD=$E2E_PASSWORD \
  SERVER_HOST=127.0.0.1 SERVER_PORT=$port

npm run build >/dev/null
cargo build --quiet
app=./target/debug/enan-rust
$app migrate:fresh --force >/dev/null
$app db:seed --force >/dev/null

log=$(mktemp)
$app queue:work >>"$log" 2>&1 &
worker=$!
$app schedule:work >>"$log" 2>&1 &
scheduler=$!
$app >>"$log" 2>&1 &
server=$!
trap 'kill $worker $scheduler $server 2>/dev/null || true; rm -f "$log"' EXIT

for _ in $(seq 1 60); do
  curl -sf "$E2E_BASE_URL/health" | grep -q '"db":true' && break
  sleep 1
done
npx playwright test "$@" || { tail -40 "$log"; exit 1; }
