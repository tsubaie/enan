# Enan

Enan, a clear view of your office, ported to [Laravel for Rust](https://laravel.com/rust/docs) with an Inertia, React, TypeScript and Tailwind frontend. The interface is in English and Arabic.

So far the app has the app shell, the home page, sign-in with a password or an emailed one-time code, and the first slices of Tasks: a list with views, counts, search and sort, a record that saves as you edit it, a create form, delete with Undo and a trash, completing with Undo, subtasks as a checklist, grouping tasks under a new parent, keyboard navigation, row selection with bulk actions, and a table layout. `docs/features/` holds the numbered requirements.

## Getting started

You need Rust 1.99 or newer, Node 22.18 or newer, and Docker for the PostgreSQL 19 database (or a server of your own: set `DATABASE_URL` in `.env`). The tests always use role `enan` on `127.0.0.1:5432`, the address in `src/testing.rs`, and that role needs `CREATEDB`.

```sh
cp .env.example .env
npm install
npm run db:up          # PostgreSQL in Docker, on 127.0.0.1:5432
cargo run -- migrate
cargo run -- db:seed   # creates admin@example.local for local use only
cargo run -- db:seed kpis   # optional: a sample scorecard of eight KPIs
npm run dev            # the server, the queue worker and Vite together
```

Sign in with the seeded member's password. Sign-in by emailed code is offered once a mail server is saved in Administration (`/admin/mail`) or set in `.env` with `SMTP_HOST` and `MAIL_FROM` (and the other `SMTP_*` values the server needs); the queue worker must be running for the codes to be sent. To write emails to the log instead, uncomment `MAIL_MAILER=log` in `.env`.

### In Docker

To run a release build in one container. It needs a PostgreSQL server it can reach: set `DATABASE_URL` in `.env` to it (the `postgres` service in `compose.yaml` is the development one).

```sh
docker build -t enan-rust:local .
docker run -d --name enan-rust -p 127.0.0.1:8000:8000 \
    -v "$PWD/.env:/app/.env:ro" -v enan-rust-storage:/app/storage enan-rust:local
```

The container runs as uid 10001, so `.env` must be readable by that user (`chmod o+r .env`). Set `ADMIN_EMAIL` and `ADMIN_PASSWORD` in it first: outside `APP_ENV=local` the seed refuses to make the first member without them. The container migrates on every start, seeds a database that has no member yet, and runs the queue worker beside the server at <http://localhost:8000>.

## Checks

Run these before pushing. CI runs the same checks, but only when started by hand (`gh workflow run CI`):

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
npm run types:check
npm run check
npm run test
npm run build
```

`AGENTS.md` describes the project layout and conventions, and `.agents/skills/` holds the framework guides for agents.

## Architecture

This application's engineering standards and architecture decisions live in the private [enan-architecture](https://github.com/tsubaie/enan-architecture) repository, which is the source of truth for:

- [Rules in brief](https://github.com/tsubaie/enan-architecture/blob/main/AGENTS.md): Rust best practices, error handling, clippy, Tokio, Serde, and module size.
- [Architecture Decision Records](https://github.com/tsubaie/enan-architecture/blob/main/adrs/README.md): the full ADR index, including compilation and caching (incremental builds, sccache, CI caching, LTO).

## License

See [LICENSE.md](LICENSE.md).
