#!/bin/sh
# Disposable stack for concurrent HTTP measurements, with no published ports.
set -eu
cd "$(dirname "$0")/../.."
PLAYWRIGHT_VERSION=$(sed -n 's/.*"@playwright\/test": "\([^"]*\)".*/\1/p' package.json)
E2E_APP_KEY="base64:$(head -c 32 /dev/urandom | base64)"
E2E_USER="$(id -u):$(id -g)"
export PLAYWRIGHT_VERSION E2E_APP_KEY E2E_USER
compose="docker compose -p enan-search-load-$$ -f compose.e2e.yaml"
trap '$compose down --volumes --remove-orphans >/dev/null 2>&1' EXIT
mkdir -p test-results
if [ -n "${SEARCH_LOAD_IMAGE:-}" ]; then
    docker image tag "$SEARCH_LOAD_IMAGE" "enan-search-load-$$-app:latest"
    $compose up -d --no-build --wait app
else
    $compose up -d --build --wait app
fi
previous=0
for size in 1000 10000 100000; do
    $compose exec -T postgres psql -v ON_ERROR_STOP=1 -U enan -d enan <<SQL
INSERT INTO tasks(id,title,search_text,created_by,created_at,updated_at)
SELECT gen_random_uuid(),title,title || chr(10),
    CASE WHEN n % 100 = 0 THEN (SELECT id FROM users WHERE email = 'e2e@example.com') END,
    now(),now()
FROM (SELECT n, CASE WHEN n = 401 THEN 'isolated sentinel' WHEN n % 500 = 0 THEN 'annual budget review'
    WHEN n % 7 = 0 THEN 'training schedule' ELSE 'project ' || n END AS title
    FROM generate_series($previous+1,$size) AS n) AS records;
VACUUM ANALYZE tasks;
SQL
    previous=$size
    for scope in all own; do
        $compose exec -T postgres psql -v ON_ERROR_STOP=1 -U enan -d enan \
            -c "UPDATE users SET role='member', access_scope='$scope' WHERE email='e2e@example.com'"
        echo "Tasks $size visibility $scope"
        $compose run --rm -e SEARCH_LOAD="$scope" playwright search-load.spec.ts --project=desktop --output=/results/search-load
    done
done
