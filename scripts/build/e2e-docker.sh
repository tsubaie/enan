#!/bin/sh
# The browser journeys entirely in Docker (compose.e2e.yaml): the image built from this checkout, on
# an empty database and Redis, and Playwright at the version package.json names. Failure traces and
# screenshots land in test-results/e2e/. Nothing is installed on the machine.
#   scripts/build/e2e-docker.sh [playwright arguments...]
set -eu
cd "$(dirname "$0")/../.."
PLAYWRIGHT_VERSION=$(sed -n 's/.*"@playwright\/test": "\([^"]*\)".*/\1/p' package.json)
E2E_APP_KEY="base64:$(head -c 32 /dev/urandom | base64)"
E2E_USER="$(id -u):$(id -g)"
export PLAYWRIGHT_VERSION E2E_APP_KEY E2E_USER
compose="docker compose -f compose.e2e.yaml"
trap '$compose down --volumes --remove-orphans >/dev/null 2>&1' EXIT

mkdir -p test-results
$compose build app
$compose run --rm playwright "$@" || { $compose logs app | tail -60; exit 1; }
