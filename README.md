<p align="center">
  <img src="public/icon.svg" width="72" height="72" alt="Enan mark: the letter ع shaped as an Arabian horse">
</p>

<h1 align="center">Enan · عِنان</h1>

<p align="center">
  <strong>A self-hosted executive office.</strong><br>
  Tasks, meeting notes, committees, KPIs and the people who own them, on your own server.
</p>

<p align="center">
  <a href="https://enan.ing"><strong>enan.ing</strong></a>
  &nbsp;·&nbsp;
  <a href="#getting-started"><strong>Getting started</strong></a>
  &nbsp;·&nbsp;
  <a href="#بالعربية"><strong>بالعربية</strong></a>
</p>

## What it is

Enan is for an executive and the small office around them. It holds the work that usually ends up spread across email, spreadsheets and someone's notebook: what is due, who owes what, what the board agreed, and which KPIs are slipping.

It runs as one Docker container beside a PostgreSQL database, with no subscription. It is bilingual, English and Arabic, with right-to-left support, and each person picks their own language. It is a responsive web app: phones use it in the browser, and there is nothing to install from a store.

It is written in [Laravel for Rust](https://laravel.com/rust/docs) with an Inertia, React, TypeScript and Tailwind frontend. This is the second Enan. The first was a Next.js app, now kept at [enan-old](https://github.com/tsubaie/enan-old); this one replaced it in December 2026 and follows its behaviour and look.

## What it does

- **Tasks:** views with counts, search and sort, a record that saves as you edit it, subtasks as a checklist, grouping under a parent, completing and deleting with Undo, a trash, keyboard navigation, bulk actions, and card or table layouts.
- **Notes:** meeting notes in Markdown with types, tags, mentions of people, tasks made from a note, archive, and export to PDF and Word.
- **People and committees:** who the office works with, and the work that belongs to each committee.
- **KPIs:** a scorecard by objective with readings, targets per period, and status against thresholds.
- **Comments, activity and notifications:** comments with mentions on any record, a history of what changed, a notification feed, and reminders for due tasks and KPI readings.
- **Account and administration:** sign-in with a password, an emailed one-time code or Google; users, workspace settings, the mail server, backups and restore, the audit log and the job queue.

Every module is still in progress, and some of the first Enan is not here yet: the Home summary, search across modules, voice memos and the AI proposals. `docs/features/` holds the numbered requirements and says which are delivered.

## Getting started

You need Rust 1.99 or newer, Node 22.18 or newer, and Docker for the PostgreSQL 19 database (or a server of your own: set `DATABASE_URL` in `.env`). The tests always use role `enan` on `127.0.0.1:5432`, the address in `src/testing.rs`, and that role needs `CREATEDB`.

```sh
cp .env.example .env
npm install
npm run db:up          # PostgreSQL in Docker, on 127.0.0.1:5432
                       # optional: docker compose up -d --wait redis, and CACHE_STORE=redis_failover
cargo run -- migrate
cargo run -- db:seed   # creates admin@example.local for local use only
cargo run -- db:seed kpis   # optional: a sample scorecard of eight KPIs
npm run dev            # the server, the queue worker and Vite together
```

Sign in with the seeded member's password. Sign-in by emailed code is offered once a mail server is saved in Administration (`/admin/mail`) or set in `.env` with `SMTP_HOST` and `MAIL_FROM` (and the other `SMTP_*` values the server needs); the queue worker must be running for the codes to be sent. To write emails to the log instead, uncomment `MAIL_MAILER=log` in `.env`.

### In Docker

A release build runs in one container. It needs a PostgreSQL server it can reach: set `DATABASE_URL` in `.env` to it (the `postgres` service in `compose.yaml` is the development one).

```sh
docker build -t enan-rust:local .
docker run -d --name enan-rust -p 127.0.0.1:8000:8000 \
    -v "$PWD/.env:/app/.env:ro" -v enan-rust-storage:/app/storage enan-rust:local
```

The container runs as uid 10001, so `.env` must be readable by that user (`chmod o+r .env`). Set `ADMIN_EMAIL` and `ADMIN_PASSWORD` in it first: outside `APP_ENV=local` the seed refuses to make the first member without them. The container migrates on every start, seeds a database that has no member yet, and runs the queue worker beside the server at <http://localhost:8000>.

## Configuration

Every variable is documented in [`.env.example`](.env.example). The ones you are most likely to touch:

| Variable | Default | Purpose |
| --- | --- | --- |
| `APP_KEY` | (required) | The encryption key. Keep it stable and keep a copy with your backups: the saved mail password is encrypted with it. |
| `APP_URL` | `http://localhost:8000` | The browser origin. Outside local development the app answers only requests for this host. |
| `DATABASE_URL` | local PostgreSQL | The PostgreSQL database. |
| `WORKSPACE_TIMEZONE` | `UTC` | When "today" turns for due dates, until an administrator saves a time zone. |
| `ADMIN_EMAIL`, `ADMIN_PASSWORD` | empty | The first member, made on an empty database. Required outside local development. |
| `SMTP_HOST` … | empty | Optional mail server. One saved in **Administration → Mail** takes precedence. |
| `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET` | empty | Sign in with Google. |
| `MCP_ENABLED` | `false` | Starting value of Administration → Claude connector. Lets members connect Claude to their own account, to read what they can see and, when they allow it, to change it. |
| `MCP_READ_ONLY` | `false` | Starting value of its read-only switch: connected apps can only read, whatever their members allowed. |
| `RECOVERY_TOKEN` | empty | A one-time administrator recovery token. Set it, restart, use it at `/recovery`, then remove it. |
| `CACHE_STORE` | `database` | Where sign-in codes, rate limits and settings are cached. `redis_failover` uses Redis at `REDIS_URL` and falls back to the database while Redis is down. |
| `QUEUE_CONNECTION` | `database` | Where queued jobs wait. `redis` keeps them in Redis at `REDIS_URL`; a worker takes each one the moment it is pushed. Failed jobs stay in the database. |
| `BACKUP_DIR` | `storage/app/backups` | Where backups are written. |
| `LOG_LEVEL` | `info` | How much the app logs. With the connector on, use `info,rmcp=warn`: the MCP library otherwise adds lines of its own to every call. |

### Sending email

Enan sends email for sign-in codes and a test message. Set it up in **Administration → Mail** (or with the `SMTP_*` variables). The queue worker must be running for mail to go out.

With Google Workspace or Gmail:

1. Turn on 2-Step Verification for the account that will send (Google Account → Security).
2. Create an app password at <https://myaccount.google.com/apppasswords>, named for example "Enan".
3. In **Administration → Mail**, enter server `smtp.gmail.com`, port `587`, the account's address as user name and as sender, and the 16-character app password.
4. Send the test email. It goes to your own address.

The password is stored encrypted with `APP_KEY`.

### Signing in with Google

Members can sign in with the Google account of their email address. Nobody can sign up this way: only people an administrator has added get in.

1. In [Google Cloud Console](https://console.cloud.google.com/), open **APIs & Services → Credentials**, create an **OAuth client ID** of type **Web application**, and add `https://<your domain>/auth/google/callback` as an authorized redirect URI. (Set up the OAuth consent screen first if asked; the `openid`, `email` and `profile` scopes are enough.)
2. Set `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` and restart.
3. **Administration → Sign-in** chooses which ways in the login page offers: password, a code by email, and Google. If you ever lock yourself out, `RECOVERY_TOKEN` still works.

### Connecting Claude

With the connector on (Administration → Claude connector), each member can connect Claude.ai, Claude Desktop or Claude Code from **Account → Connected apps**, which shows the address to use and the steps. Claude can then read the tasks, notes, committees, KPIs and people that member can see. The member chooses whether it may also create and change tasks and notes and add KPI readings and comments; it never deletes. The audit log shows which changes came through it. `MCP_READ_ONLY=true` stops all changes at once. Claude.ai and Claude Desktop connect from Anthropic's servers, so `APP_URL` must be a public HTTPS address.

## Data and backups

The office lives in the PostgreSQL database. Take backups from **Administration → Backups**, which also runs one every night and keeps the newest 14 by default. To restore one from the command line:

```sh
cargo run -- backup:restore BACKUP_ID      # in the container: ./enan-rust backup:restore BACKUP_ID
```

A restore replaces the database, whichever release the backup is from, clears the cache and disconnects every connected app. If it fails, the database stays as it was. Keep a copy of `APP_KEY` with your backups.

Deleted items wait in the trash, where they can be restored, for 30 days by default (**Administration → Settings**). A nightly job then deletes them for good; set the setting to 0 to keep the trash forever.

## Status

This is a development preview with no supported release. Data formats and screens may still change, so keep backups.

## Checks

Run these before pushing. CI runs the same checks on every pull request and on `main`, builds the container image and smoke-tests it (`scripts/build/smoke-image.sh`), and reports one status, `Gate`:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
npm run types:check
npm run check
npm run test
npm run build
npm run test:e2e:docker   # the browser journeys, entirely in Docker
```

Every commit of `main` that passes the Gate is published as `ghcr.io/tsubaie/enan:edge`. A release is a calendar version, `YYYY.M.N`: run the **Prepare release** workflow by hand and it sets the version, tags it, and the **Release** workflow publishes `:YYYY.M.N`, `:YYYY.M`, `:YYYY` and `:latest` for linux/amd64 and linux/arm64.

### Updates

The `updater` service in `compose.production.yaml` runs the same image with `./enan-rust updater:run` and the Docker socket. It checks the tag the app runs (`ENAN_TAG`) once a day, and **Administration → Updates** shows when a new image is out. **Install now** takes a backup, swaps the container, waits for `/health`, and puts the previous container back if the new one does not come up; the page follows each step and offers to reload when it is done. It replaces only the app's image: changes to `compose.production.yaml`, such as a new database image, are made by hand. Leave the service out to update by hand with `docker compose pull && docker compose up -d`.

### Redis

`compose.production.yaml` runs Redis for the cache and the queue, reached only inside the compose network, with every write on disk within a second and nothing evicted. An install whose compose file predates it keeps both in PostgreSQL. To move one over:

1. In **Administration → Jobs**, wait until nothing is queued, delayed or running. Jobs left in the database queue are not moved.
2. Add the `redis` service, its volume, and the three variables (`REDIS_URL`, `CACHE_STORE`, `QUEUE_CONNECTION`) on `app` and `updater`, as in `compose.production.yaml`.
3. `docker compose up -d`. `/health` then reports `"redis": true`.

### PostgreSQL and `pgvector`

`compose.production.yaml` uses `pgvector/pgvector:pg19` (PostgreSQL 19 with the `pgvector` extension pre-installed) to prepare for semantic search. Existing installations still running stock `postgres:19` continue to update and serve normal lexical search without interruption. To move one over (same PostgreSQL 19 major version and existing data volume):

1. Take a fresh backup in **Administration → Backups** (or `backup:create`).
2. Change the `postgres` service image in your compose file from `postgres:19` to `pgvector/pgvector:pg19`.
3. Run `docker compose pull postgres && docker compose up -d postgres`.
4. Turn on search by meaning in **Administration → AI**. That enables the extension in the existing database (new installs and backup restores enable it automatically).

Keep the new image in the compose file from then on: with stock `postgres:19` the stored vectors cannot be read, and backups fail.

`AGENTS.md` describes the project layout and conventions, and `.agents/skills/` holds the framework guides for agents.

## Architecture

This application's engineering standards and architecture decisions live in the [enan-architecture](https://github.com/tsubaie/enan-architecture) repository, which is private. It is the source of truth for:

- [Rules in brief](https://github.com/tsubaie/enan-architecture/blob/main/AGENTS.md): Rust best practices, error handling, clippy, Tokio, Serde, and module size.
- [Architecture Decision Records](https://github.com/tsubaie/enan-architecture/blob/main/adrs/README.md): the full ADR index, including compilation and caching (incremental builds, sccache, CI caching, LTO).

## Why "Enan"

An _enan_ (عِنان) is a horse's rein, the strap a rider holds to steer. In Arabic, to hold the enan of a matter (بيده عِنانُ الأمر) is to be the one directing it. That is the job of this app: to keep the reins of your office in your hands.

## بالعربية

<div dir="rtl">

**عِنان** مكتب تنفيذي مفتوح المصدر تستضيفه على خادمك. يجمع المهام والأشخاص واللجان وملاحظات الاجتماعات ومؤشرات الأداء في مكان واحد. يعمل بالعربية والإنجليزية، ويدعم الكتابة من اليمين إلى اليسار. يعمل في حاوية Docker واحدة، وتُحفظ بياناته في قاعدة بيانات PostgreSQL.

**لماذا «عِنان»؟** العِنان سيرٌ يمسك به الفارس فرسه ويوجّهه، ومنه قولهم: بيده عِنانُ الأمر، أي تدبيره. وهذا ما صُنع له عِنان: أن يبقى عنانُ مكتبك في يدك.

هذه نسخة تطوير أولية، صُنعت في السعودية. خطوات التشغيل في قسم [Getting started](#getting-started) أعلاه.

</div>

## Security

To report a security problem privately, see [SECURITY.md](SECURITY.md).

## License

MIT; see [LICENSE.md](LICENSE.md). The project started from the Laravel for Rust application skeleton, which is MIT-licensed by Laravel Holdings Inc. The first Enan, [enan-old](https://github.com/tsubaie/enan-old), is under Apache-2.0.
