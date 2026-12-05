FROM node:26 AS assets
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

FROM rust:1.99-slim-trixie AS server
WORKDIR /app
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/root/.cache/cargo \
    --mount=type=cache,target=/app/target \
    cargo build --release && cp target/release/enan-rust /enan-rust

FROM debian:trixie-slim
WORKDIR /app
COPY --from=server /enan-rust ./enan-rust
COPY --from=assets /app/public ./public
COPY resources/views ./resources/views
ENV SERVER_HOST=0.0.0.0 SERVER_PORT=8000
EXPOSE 8000
VOLUME /app/storage
# shortcut: one container runs migrations, the queue worker and the server; split them into
# services once the worker needs its own restarts or scaling. The seed runs only on a new database.
CMD ["sh", "-c", "mkdir -p storage/app storage/logs; [ -f storage/app/database.sqlite ] || fresh=1; ./enan-rust migrate && { [ -z \"$fresh\" ] || ./enan-rust db:seed; } && { ./enan-rust queue:work & exec ./enan-rust; }"]
