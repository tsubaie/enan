# Feature: Administration

**Status:** in progress. Every requirement of the original is listed under Behaviours as done, partly done or left out. A requirement is done only when its named test exists and passes.
**Owner:** there is no "admin" module. Administration is a permission: each area is its own resource with its own model, actions, handlers and tests, guarded by an administrator-only policy. The pages share a URL prefix (`/admin`), a layout (`resources/js/layouts/AdminLayout.tsx`) and a page folder (`resources/js/pages/admin`), as the original's shell does.
**Source:** ported from the original Enan app's `docs/features/admin.md`. Requirement ids are kept.

## Purpose

What an administrator sets up and looks after: who can sign in and how, the workspace's settings, mail, the AI connection, backups, background jobs and the audit log.

## Vocabulary

| Field | Values |
|---|---|
| role | `admin`, `member` (default) |
| setting owner | `workspace`, or a user id for a member's own preference |
| sign-in method | `password`, `code`, `google`, `passkey` (never available here) |
| audit kind | `sign_in`, `tasks`, `notes`, `people`, `users`, `settings`, `ai`, `maintenance` |
| audit change | `added`, `changed`, `removed` |
| job state | `queued`, `running`, `failed` |

## Data model

Everything but `users` and `people` is made by `2026_12_06_000000_create_workspace_tables`.

| Where | What it holds |
|---|---|
| `users` (in `0001_01_01_000000_create_users_table`) | `users.role`, `is_active`, `revision`, `last_login_at`, `password_changed_at`, `google_id`. `last_login_at` and `password_changed_at` are unused: the original shows neither, so nothing writes them; the audit log has each sign-in and password change. |
| `settings` | `settings` (`key`, `owner`, `value` jsonb, `updated_by`), one row a key and owner. |
| `audit_log` | `audit_log.details` jsonb, and an index on the time. |
| `people` | `people.user_id`, unique. |
| `workspace_setup`, `recovery_tokens` | `workspace_setup` (the setup token's hash, the completed submission) and `recovery_tokens` (hashes of used tokens). |
| `mail_settings` | `mail_settings`, one row, the password encrypted. |
| `ai_credentials` | `ai_credentials`, one row a provider, the key encrypted. |

The registry of settings is `src/support/settings.rs`: `workspace.name`, `workspace.principal_person_id`, `workspace.default_locale`, `workspace.timezone`, `workspace.arabic_numerals`, `workspace.wallpaper`, `retention.trash_days`, `retention.backup_count`, `auth.sign_in_methods`, `ai.model.default`, `ai.model.fast`, `ai.model.transcription`, `ai.enabled_capabilities`, `ai.monthly_budget_micros`, `ai.fallbacks`, `notes.types`, `notes.default_type`, `notes.templates`, `kpis.status_thresholds`, `tasks.default_view`, and a member's own `user.locale`, `user.timezone`, `user.theme`, `user.numerals`.

A backup is a folder under `BACKUP_DIR` (default `storage/app/backups`) holding the database's copy and `manifest.json` (time, size, SHA-256).

**Backup and restore are off since the move to PostgreSQL.** Create backup answers that backups are unavailable and queues nothing, the nightly backup is not scheduled, and `backup:restore` refuses. Both return rebuilt on `pg_dump` and `pg_restore`; listing, download and delete of existing folders still work.

## Behaviours

Status: **done**, **partly** (what is missing), **left out** (why).

### Setup and recovery

- ADMIN-B01 **done.** A workspace with no user sends every sign-in page to `/setup`. The first visit makes a random token, logs `SETUP_TOKEN=…` once and stores only its hash. The form takes the token, the administrator's name, email and password (12 characters or more), the workspace's name, time zone and language, and the principal's name if that is someone else. It makes the administrator, the principal as a person (linked to the administrator unless someone else is named) and the settings in one transaction, and signs the administrator in. A second attempt is refused; the same submission within 15 minutes replays. A database the seeder filled counts as set up.
- ADMIN-B02 **done.** `/recovery` answers 404 unless `RECOVERY_TOKEN` is set. It takes the token, an active administrator's email and a new password, ends that administrator's sessions, and records the token's hash so it works once.
- ADMIN-B22 **done.** Recovery is throttled on the client's address alone, five tries in 15 minutes.

### Sign-in

- ADMIN-B63 **done** (it was already here: the emailed code). It is now refused while the method is off.
- ADMIN-B64 **done.** `/admin/signin` chooses what the login page offers. A method that cannot be served cannot be chosen (a code needs mail, Google needs a client), and at least one servable method stays on. The login page offers exactly what is on, and a request for a method that is off is refused: its page, sending a code and signing in with one.
- ADMIN-B65 **partly.** Sign in with Google uses the framework's social login with the server's `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET`. It never makes an account: a Google account signs in the member whose verified email matches, and is then remembered by its Google id. Missing: saving a client from the page; the page shows the redirect address and whether the server has a client.
- ADMIN-B66 **left out.** Better Auth is the original's library; the framework's own authentication signs people in here.
- ADMIN-B76 **left out.** The framework offers no WebAuthn. The method is listed and can never be ticked.
- ADMIN-B21 **partly.** The framework hashes on a wrong password; equal cost for an unknown address is the framework's behaviour and is not tested here.

### Users

- ADMIN-B03 **partly.** `/admin/users` lists members, adds one with a temporary password shown once, edits the name, the role and whether the member is active, and makes a new temporary password, for anyone but oneself (one's own password changes on the account page). Nobody deactivates their own account (ACCT-B07). A deactivated member is signed out at their next request and is sent no sign-in code. Missing: an administrator seeing and ending another member's sessions one by one (deactivating or resetting a password ends them all). An address another member holds is refused as taken, in those words, and not as malformed.
- ADMIN-B04 **done.** The last active administrator cannot be demoted or deactivated.
- ADMIN-B05 **done** in [account.md](account.md).
- ADMIN-B06 **done.** The edit dialog links a member to one person; a person already linked is refused. A new member is linked at once to the unlinked person in the directory who has the same email, if there is one.

### Settings

- ADMIN-B07 **partly.** Each setting is a plain-language row with the control its value calls for, saved on its own, validated by the registry, audited (a note vocabulary by its key alone), with Reset to default once it differs. The workspace's name, time zone, wallpaper and the tasks' default view take effect at the next request. Until one is saved, the name is the server's `APP_NAME` and the time zone its `WORKSPACE_TIMEZONE`; with no tasks view chosen ("Automatic") the list opens on Today when something is due, else on Next action. Missing: nothing reads `workspace.principal_person_id`, `workspace.default_locale`, `workspace.arabic_numerals`, or a member's `user.timezone` and `user.numerals` yet. They are stored and shown, and change nothing else: the language still comes from the reader's cookie or browser, and dates and digits from the reader's browser. The sign-in code email names the workspace by the saved name.
- ADMIN-B08 **partly.** The note types editor stores `notes.types` and `notes.default_type`. Missing: Notes still reads its types from its own enum, its database check and its page's constants, so a type added here is not yet offered on a note.
- ADMIN-B30 **partly.** The note templates editor stores `notes.templates`. Missing: Notes still offers its two built-in templates.
- ADMIN-B28 **left out.** Tag management waits for NOTES-B21.
- ADMIN-B09 **partly.** The thresholds editor sits under the objectives on `/admin/objectives`, stores `kpis.status_thresholds`, validates the order of each direction on the page and on the server, and shows a worked example. The scorecard reads the saved thresholds. Missing: the count of KPIs that would change status.
- ADMIN-B48 **done** for the trash and the backups: 0 means never. The daily purge deletes tasks, notes, people, committees, KPIs (with their readings and targets) and objectives that outstayed `retention.trash_days`, skips an item something still links to (a person a task, a note or a KPI names), and deletes the comments of what it deleted. Its audit entry counts every kind it deleted. `retention.meeting_files_days` is left out: there are no meeting files.
- ADMIN-B49 **left out.** The framework has no server-timing header.
- ADMIN-B42 **done.** The eight built-in wallpapers; the choice shows at once and on every page.
- ADMIN-B47 **left out.** Uploaded wallpapers need image decoding and a file store that is not here.

### AI

Nothing in this application calls a model yet. These pages store choices for the features that will.

- ADMIN-B23 **done.** OpenRouter is the only provider; the connection test asks `{OPENROUTER_URL}/key` and names the cause of a failure.
- ADMIN-B24 **done.** An administrator saves, replaces and removes the key. It is encrypted at rest and never sent to a page; removing it falls back to the server's `OPENROUTER_API_KEY`.
- ADMIN-B45, ADMIN-B10 **partly.** The page has the connection, the features, the monthly limit and the models. Missing: usage (nothing is used), the fallback switch, and the list of data sent for each feature beyond the transcription notice.
- ADMIN-B25, ADMIN-B27 **partly.** A model is named by its OpenRouter id, validated for shape. Missing: the catalog, eligibility and filtering.
- ADMIN-B26, ADMIN-B29, ADMIN-B11 **left out.** They describe AI jobs, availability for readers and learnings; no AI feature exists yet.

### Email

- ADMIN-B60 **done.** `/admin/mail` saves, replaces and removes the SMTP server. The password is encrypted, never sent to the page, and kept when the field is left empty and the host and user name are unchanged. A saved password or AI key that can no longer be decrypted (the `APP_KEY` changed) does not break the page: it is named as the cause of a failed test message and can be entered again or removed. Without saved settings the server's `SMTP_*` and `MAIL_FROM` are used.
- ADMIN-B61 **done.** Mail goes out through SMTP with STARTTLS (587) or TLS from the start (465). "Send test email" sends to the administrator who asked, always through this server (whatever `MAIL_MAILER` is), and names why it failed. Other mail goes through it while `MAIL_MAILER` is unset, as `.env.example` leaves it.
- ADMIN-B62 **done** for the test message and the sign-in code: each is written in the reader's language.

### Backups and export

- ADMIN-B12 **partly.** The page lists backups, with Create backup (a queued job), Download and Delete. A daily job makes one at 02:30 UTC and keeps the newest `retention.backup_count`; the container runs `schedule:work` beside the queue worker, which is what starts it and the purge. A staging folder a stopped backup left is cleared after an hour. Missing: files (the application stores none), and the schedule shown on the page.
- ADMIN-B44 **done.** A download is checked against its manifest first and is audited. It is a zip of the database and the manifest.
- ADMIN-B13 **partly.** `laravel backup:restore <id> --to <path>` verifies the backup and replaces the database file at the path, with the application stopped: a database that is open (it has a `-shm` file) is refused unless `--force` is passed. The database it replaces is kept beside it as `<path>.replaced`. Missing: maintenance mode.
- ADMIN-B31 **left out.** There are no files to restore.
- ADMIN-B32 **partly.** A backup whose size or checksum disagrees with its manifest is refused. The archive limits do not apply: a backup is not an archive here.
- ADMIN-B33 **left out.** The framework's queue has no abort signal for a running job.
- ADMIN-B46 **partly.** The page says a backup was started and that it appears when it finishes. Missing: live progress and the failure of the last attempt on the page (a failed backup shows on the Jobs page).
- ADMIN-B41 **done.** The restore notice stands above the list.
- ADMIN-B14 **partly.** `GET /admin/export` builds and sends a zip with a manifest and one JSON file a table (users without password hashes, people, tasks, notes and who each names, comments and their likes, committees, objectives, KPIs with their readings and targets, audit log, the workspace's settings and each member's preferences, without secrets). Missing: it is built in the request, not by a queued job, and has no Markdown renders or documents.

### Service guarantees

- ADMIN-B36 **done** by convention: an action changes its rows and writes its audit entry in one transaction.
- ADMIN-B37, ADMIN-B38 **left out.** They describe the original's own queue and API error envelope; the framework's are used as they are.

### Shell

- ADMIN-B19 **done.** The avatar in the header opens the account menu: Account, Administration for an administrator, Sign out.
- ADMIN-B39 **done.** The overview says what needs the administrator (failed jobs in seven days, no backup or none for two days, a failed AI test), then lists the pages by group with one line of state each.
- ADMIN-B40 **done.** The pages are grouped as Workspace, Work and strategy, and Maintenance, in a rail from `lg` and behind a back link below it.
- ADMIN-B43 **done.** Jobs and audit entries are said in words, grouped by day, with a run of reorders as one line.
- ADMIN-B70 **done.** Backups show five and the rest behind Show more; jobs and audit entries twenty-five.
- ADMIN-B71 **partly.** An entry shows what it was done to and its reason. Missing: the before and after of each field, which the modules do not record.
- ADMIN-B72 **done.** Sign-ins and failed sign-ins are recorded with their method, shown only when asked for, and pruned after 30 days.
- ADMIN-B73 **done.** The log is narrowed by what was done and by a span of days, both days included, in the workspace's time zone.

### Jobs and audit

- ADMIN-B15 **partly.** The page lists what waits, what runs and what failed in the last seven days with the error. Retry hands a failed job to the queue's own retry; Cancel removes a waiting job. Missing: jobs that succeeded (the framework keeps none).
- ADMIN-B16 **partly.** The audit log is narrowed by kind, by what was done and by date, a hundred entries at a time: Show more asks for the next hundred. Missing: narrowing by actor.

### Deployment

- ADMIN-B17, ADMIN-B20, ADMIN-B34, ADMIN-B35, ADMIN-B50 to ADMIN-B55 **left out.** They describe the original's own deployment (its proxy handling, headers, database file, fonts, installable app, releases). The framework's defaults stand.
- ADMIN-B18 **partly.** Secrets are never logged by this code and configuration structs redact them in `Debug`. A recursive log redactor is not ported.
- ADMIN-B56 to ADMIN-B59, ADMIN-B67 to ADMIN-B69, ADMIN-B74, ADMIN-B75 **left out.** There is no updater for this application, so there is no Updates page.

## Routes

All under `/admin` need an administrator; a member gets 403.

| Method and path | Handler |
|---|---|
| GET, POST `/setup` | `workspace_setup::create`, `store` |
| GET, POST `/recovery` | `recovery::create`, `store` |
| GET `/auth/google/redirect`, `/auth/google/callback` | `google_sign_ins::create`, `show` |
| GET `/admin` | `admin_overview::show` |
| GET, POST `/admin/users`; PATCH `/admin/users/{user}` | `users::index`, `store`, `update` |
| POST `/admin/users/{user}/password-reset` | `user_password_resets::store` |
| PUT `/admin/users/{user}/person` | `user_people::update` |
| GET, PATCH `/admin/settings` | `settings::index`, `update` |
| GET `/admin/tasks`, `/admin/notes` | `task_settings::show`, `note_settings::show` |
| GET `/admin/objectives` | `objectives::index` (the objectives, then the thresholds) |
| GET, PUT `/admin/signin` | `sign_in_methods::show`, `update` |
| GET, PUT, DELETE `/admin/mail`; POST `/admin/mail/test` | `mail_settings`, `mail_tests::store` |
| GET `/admin/ai`; PUT, DELETE `/admin/ai/key`; POST `/admin/ai/test` | `ai_settings::show`, `ai_credentials`, `ai_connection_tests::store` |
| GET, POST `/admin/backups`; DELETE `/admin/backups/{backup}`; GET `…/download` | `backups`, `backup_downloads::show` |
| GET `/admin/export` | `exports::show` |
| GET `/admin/jobs`; DELETE `/admin/jobs/{job}`; POST `/admin/jobs/{job}/retry` | `jobs`, `job_retries::store` |
| GET `/admin/audit` | `audit_entries::index` |

## UI

Each page is the original's, in `resources/js/pages/admin`: `Overview`, `Settings`, `Ai`, `Users`, `SignIn`, `Mail`, `Tasks`, `Notes`, `Objectives`, `Backups`, `Jobs`, `Audit`; and `auth/Setup`, `auth/Recovery`. A form that is filled in and then sent is Inertia's `<Form>`; a switch or a choice saves on its own.

## Differences from the original

- A member who opens an administration page gets 403, not 404.
- There is no Updates page and no passkeys.
- An audit action is written `subject.done` (`task.completed`), and the page says it in the original's words.
- The Google client is the server's own and is not saved from the page.
- A backup is a folder with the database and a manifest, and its download is a zip; the original's is a tar archive with files.
- The export is a download built in the request, not a queued job.
- A model is typed as an id; there is no catalog.
- The edit dialog of a member also links a person and makes a new temporary password, which the original's requirements ask for and its page does not have.
- "Sign out everywhere else" is on the account page and asks for the password.

## Tests

- `tests/setup_recovery.rs`: ADMIN-B01, B02, B22.
- `tests/admin_users.rs`: ADMIN-B03, B04, B06, and ACCT-B07.
- `tests/login_codes.rs`: ADMIN-B63, and ADMIN-B64 and B03 for a code that is not sent.
- `tests/admin_settings.rs`: ADMIN-B07, B08, B09, B42.
- `tests/admin_sign_in.rs`: ADMIN-B64, B65, B72.
- `tests/admin_mail.rs`: ADMIN-B60, B61.
- `tests/admin_ai.rs`: ADMIN-B23, B24.
- `tests/admin_backups.rs`: ADMIN-B12, B13, B14, B44. The snapshot statement (`VACUUM INTO`) cannot run inside a test's transaction, so it is proved on a database file of the test's own; `create` as a whole (the snapshot of the application's own database, then the prune) is not covered.
- `tests/admin_jobs.rs`: ADMIN-B15, B16, B39.
- `tests/trash_purge.rs`: ADMIN-B48, B72.
- `resources/js/layouts/admin-sections.test.ts`, `resources/js/pages/admin/*.test.ts(x)`: ADMIN-B08, B09, B15, B39, B40, B43, B64, B65, B72, B73.

## Out of scope

- Updates, passkeys, uploaded wallpapers, tag management, AI jobs and learnings, server timing.
- Notes reading its types and templates from the settings.
