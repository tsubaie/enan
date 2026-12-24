FROM node:26 AS assets
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

FROM rust:1.99-slim-trixie AS chef
RUN cargo install cargo-chef --locked
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# The dependencies are built in a layer of their own, which the CI layer cache keeps until
# Cargo.toml or Cargo.lock change; only the application itself is compiled on each commit.
FROM chef AS server
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
RUN cargo build --release && cp target/release/enan-rust /enan-rust

FROM debian:trixie-slim
WORKDIR /app
# The volume takes its owner from this directory, so the app can write its files without root.
RUN useradd --system --uid 10001 app && mkdir -p storage/app storage/logs && chown -R app:app storage
# The workspace's time zone (ADMIN-B07) uses tzdata; backups and restore use pg_dump/pg_restore.
# pg_dump refuses a server newer than itself and Debian's client is older than the compose files'
# pgvector/pgvector:pg19 (PostgreSQL 19), so the client comes from PostgreSQL's own repository. Keep the two versions together,
# and with the browser journeys' client in .github/workflows/ci.yml.
RUN apt-get update \
    && apt-get install -y --no-install-recommends tzdata ca-certificates curl postgresql-common \
    && /usr/share/postgresql-common/pgdg/apt.postgresql.org.sh -y \
    && apt-get install -y --no-install-recommends postgresql-client-19 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=server /enan-rust ./enan-rust
COPY --from=assets /app/public ./public
COPY resources/views ./resources/views
ENV SERVER_HOST=0.0.0.0 SERVER_PORT=8000
# ADMIN-B54: what /health reports. They change on every commit, so they come after every file layer.
ARG ENAN_VERSION= ENAN_REVISION=
ENV ENAN_VERSION=$ENAN_VERSION ENAN_REVISION=$ENAN_REVISION
EXPOSE 8000
USER app
VOLUME /app/storage
# shortcut: one container runs migrations, the queue worker, the scheduler and the server; split them into
# services once the worker needs its own restarts or scaling. The seed leaves a database that has a member alone.
CMD ["sh", "-c", "./enan-rust migrate --force && ./enan-rust db:seed --force && { ./enan-rust queue:work & ./enan-rust schedule:work & exec ./enan-rust; }"]
