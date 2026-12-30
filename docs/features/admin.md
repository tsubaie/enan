# Feature: Administration

**Status:** in progress. Every requirement of the original is listed under Behaviours as done, partly done or left out. A requirement is done only when its named test exists and passes.
**Owner:** there is no "admin" module. Administration is a permission: each area is its own resource with its own model, actions, handlers and tests, guarded by an administrator-only policy. The pages share a URL prefix (`/admin`), a layout (`resources/js/layouts/AdminLayout.tsx`) and a page folder (`resources/js/pages/admin`), as the original's shell does.
**Source:** ported from the original Enan app's `docs/features/admin.md`. Requirement ids are kept.

## Purpose

What an administrator sets up and looks after: who can sign in and how, the workspace's settings, mail, backups, background jobs and the audit log.

## Vocabulary

| Field | Values |
|---|---|
| role | `admin`, `member` (default) |
| setting owner | `workspace`, or a user id for a member's own preference |
| sign-in method | `password`, `code`, `google`, `passkey` (never available here) |
| audit kind | `sign_in`, `tasks`, `notes`, `people`, `users`, `settings`, `maintenance` |
| audit change | `added`, `changed`, `removed` |
| job state | `queued`, `running`, `failed` |

## Data model

Everything but `users` and `people` is made by `2026_12_06_000000_create_workspace_tables`.

| Where | What it holds |
|---|---|
| `users` (in `0001_01_01_000000_create_users_table`) | `users.role`, `is_active`, `revision`, `google_id` (the audit log records each sign-in and password change). |
| `settings` | `settings` (`key`, `owner`, `value` jsonb, `updated_by`), one row a key and owner. |
| `audit_log` | `audit_log.details` jsonb, and an index on the time. |
| `people` | `people.user_id`, unique. |
| `workspace_setup`, `recovery_tokens` | `workspace_setup` (the setup token's hash, the completed submission) and `recovery_tokens` (hashes of used tokens). |
| `mail_settings` | `mail_settings`, one row, the password encrypted. |

The registry of settings is `src/support/settings.rs`: `workspace.name`, `workspace.principal_person_id`, `workspace.default_locale`, `workspace.timezone`, `workspace.arabic_numerals`, `workspace.wallpaper`, `workspace.palette`, `workspace.glow`, `workspace.accent`, `retention.trash_days`, `retention.backup_count`, `auth.sign_in_methods`, `notes.types`, `notes.default_type`, `notes.templates`, `kpis.status_thresholds`, `tasks.default_view`, and a member's own `user.locale`, `user.theme`, `user.numerals`.

A backup is a folder under `BACKUP_DIR` (default `storage/app/backups`) holding the database's copy and `manifest.json` (time, size, SHA-256).

Backups are made with `pg_dump` (ADMIN-B12) and restored with `pg_restore` and `psql` (ADMIN-B78).

## Behaviours

Status: **done**, **partly** (what is missing), **left out** (why).

### Setup and recovery

- ADMIN-B01 **done.** A workspace with no user sends every sign-in page to `/setup`. The first visit makes a random token, logs `SETUP_TOKEN=…` once and stores only its hash. The form takes the token, the administrator's name, email and password (12 characters or more), the workspace's name, time zone and language, and the principal's name if that is someone else. It makes the administrator, the principal as a person (linked to the administrator unless someone else is named) and the settings in one transaction, and signs the administrator in. A second attempt is refused; the same submission within 15 minutes replays. A database the seeder filled counts as set up.
- ADMIN-B02 **done.** `/recovery` answers 404 unless `RECOVERY_TOKEN` is set. It takes the token, an active administrator's email and a new password, ends that administrator's sessions, disconnects their apps (MCP-B11), and records the token's hash so it works once.
- ADMIN-B22 **done.** Recovery is throttled on the client's network alone (an IPv4 address, or an IPv6 `/64`), five tries in 15 minutes.

### Sign-in

- ADMIN-B63 **done** (it was already here: the emailed code). It is now refused while the method is off.
- ADMIN-B64 **done.** `/admin/signin` chooses what the login page offers. A method that cannot be served cannot be chosen (a code needs mail, Google needs a client), and at least one servable method stays on. The login page offers exactly what is on, and a request for a method that is off is refused: its page, sending a code and signing in with one.
- ADMIN-B65 **done.** Sign in with Google uses the framework's social login with dynamic client credentials: an administrator can save a Google OAuth client ID and secret on `/admin/signin` (encrypted at rest, never sent back to the page, audited without the secret, removable, and replacing the server's `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET`), or fall back to the environment variables. The page shows the redirect address and the client's source (`saved`, `environment`, or `none`). It never makes an account: a Google account signs in the member whose verified email matches, and is then remembered by its Google id.
- ADMIN-B66 **left out.** Better Auth is the original's library; the framework's own authentication signs people in here.
- ADMIN-B76 **left out.** The framework offers no WebAuthn. The method is listed and can never be ticked.
- ADMIN-B21 **partly.** The framework hashes on a wrong password; equal cost for an unknown address is the framework's behaviour and is not tested here.

### Users

- ADMIN-B03 **partly.** `/admin/users` lists members, adds one with a temporary password shown once, edits the name, the role and whether the member is active, and makes a new temporary password, for anyone but oneself (one's own password changes on the account page). Nobody deactivates their own account (ACCT-B07). Deactivating a member or making them a new temporary password also disconnects their apps (MCP-B11). A deactivated member is signed out at their next request and is sent no sign-in code. Missing: an administrator seeing and ending another member's sessions one by one (deactivating or resetting a password ends them all). An address another member holds is refused as taken, in those words, and not as malformed.
- ADMIN-B04 **done.** The last active administrator cannot be demoted or deactivated.
- ADMIN-B05 **done** in [account.md](account.md).
- ADMIN-B06 **done.** The edit dialog links a member to one person; a person already linked is refused. Adding a member defaults to linking an unlinked live person with the same email (case-insensitive) or creating a new internal assignable person in the same transaction, and also lets the administrator explicitly link an existing unlinked person (pre-filling name and email) or create an account without a directory profile. From a live unlinked person's record in People, an administrator can also grant workspace access directly (`POST /people/{person}/user`) and receive the one-time temporary password.

### Settings

- ADMIN-B07 **partly.** Each setting is a plain-language row with the control its value calls for, saved on its own, validated by the registry, audited (a note vocabulary by its key alone), with Reset to default once it differs. The workspace's name, time zone (searchable with live UTC offsets), wallpaper, numerals (`workspace.arabic_numerals`, overridable per member via `user.numerals`) and the tasks' default view take effect at the next request, in every process: a save clears the cached settings once it commits. Until one is saved, the name is the server's `APP_NAME` and the time zone its `WORKSPACE_TIMEZONE`; with no tasks view chosen ("Automatic") the list opens on Today when something is due, else on Next action. Missing: nothing reads `workspace.principal_person_id` or `workspace.default_locale` yet. They are stored and shown, and change nothing else: the language still comes from the reader's cookie or browser. The sign-in code email names the workspace by the saved name.
- ADMIN-B08 **partly.** The note types editor stores `notes.types` and `notes.default_type`. Missing: Notes still reads its types from its own enum, its database check and its page's constants, so a type added here is not yet offered on a note.
- ADMIN-B30 **partly.** The note templates editor stores `notes.templates`. Missing: Notes still offers its two built-in templates.
- ADMIN-B28 **left out.** Tag management waits for NOTES-B21.
- ADMIN-B09 **partly.** The thresholds editor sits under the objectives on `/admin/objectives`, stores `kpis.status_thresholds`, validates the order of each direction on the page and on the server, and shows a worked example. The scorecard reads the saved thresholds. Missing: the count of KPIs that would change status.
- ADMIN-B48 **done** for the trash and the backups: 0 means never. The daily purge deletes tasks, notes, people, committees, KPIs (with their readings and targets) objectives and Assistant conversations that outstayed `retention.trash_days`, skips an item something still links to (a person a task, a note or a KPI names), and deletes the comments of what it deleted. Its audit entry counts every kind it deleted. `retention.meeting_files_days` is left out: there are no meeting files.
- ADMIN-B49 **left out.** The framework has no server-timing header.
- ADMIN-B42 **done.** The canvas is part of the theme and stays the same during startup and navigation: solid in the light theme, and graphite with a fixed blue glow at the top end corner in the dark one (solid when the reader asks for reduced transparency). The legacy wallpaper setting is retained for compatibility and audit history. It has no control in Settings and does not affect the theme.
- ADMIN-B80 **done.** Settings, Appearance: an administrator chooses the colours of the dark theme for the whole workspace, Modern (the default, stored as `graphite`) or Classic (near-black blue with a gold marker and no glow). Only colours change; the layout and the light theme are the same under both. With Modern, the highlight colour is one of seven (`workspace.accent`: blue, the default, teal, green, gold, rose, violet or silver; not red, which says overdue), and the buttons, links, icons, chart, voice capture, glow and the glass of record cards, side menus and record panels all take it (Home's cards and panels stay neutral) as it is chosen; and a slider sets the glow from 0% (none) to 150% of its designed strength in steps of 10, and the light on the main buttons' edges follows it: the page shows it while the slider moves, and it is saved when let go. All of them reach every page, the sign-in page included, from the first frame.
- ADMIN-B47 **left out.** Uploaded wallpapers need image decoding and a file store that is not here.

### AI

- ADMIN-B10, ADMIN-B11, ADMIN-B23 to ADMIN-B29 and ADMIN-B45 **removed.** The application has no AI features, connection or settings.

### Email

- ADMIN-B60 **done.** `/admin/mail` saves, replaces and removes the SMTP server. The password is encrypted, never sent to the page, and kept when the field is left empty and the host and user name are unchanged. A saved password or AI key that can no longer be decrypted (the `APP_KEY` changed) does not break the page: it is named as the cause of a failed test message and can be entered again or removed. Without saved settings the server's `SMTP_*` and `MAIL_FROM` are used.
- ADMIN-B61 **done.** Mail goes out through SMTP with STARTTLS (587) or TLS from the start (465). "Send test email" sends to the administrator who asked, always through this server (whatever `MAIL_MAILER` is), and names why it failed. Other mail goes through it while `MAIL_MAILER` is unset, as `.env.example` leaves it.
- ADMIN-B62 **done** for the test message and the sign-in code: each is written in the reader's language, in the layout every email shares ([notifications.md](notifications.md#email)).

### Backups and export

- ADMIN-B12 **done.** Runs `pg_dump --format=custom --no-owner --no-privileges` (with automatic fallback to `docker compose exec -T postgres pg_dump` in development) inside the queued `CreateBackup` job, seals `database.dump` with a SHA-256 manifest, prunes to `retention.backup_count`, and runs nightly at 03:00 UTC. A backup is marked in the cache (`backups:in_progress`) from the moment it is asked for until its run ends, failed or not, so a second Create backup while one is queued or running queues nothing; the mark lapses after an hour if a worker dies mid-backup. Only one backup runs at a time. The nightly run is a unique job (`unique_for` one hour), so it isn't queued while another backup is queued or running, and if it reaches a worker while a backup holds the mark, it stands aside without writing anything. `backup:create` refuses, exiting 1, while a backup is in progress. The page shows a live progress bar while a backup runs, turns green and highlights the newly created row on completion, and downloads verified archives. A nightly run still waiting in the queue does not stop Create backup from queuing its own; the nightly run stands aside while Create backup holds the mark.
- ADMIN-B44 **done.** A download is checked against its manifest first and is audited. It is a zip of the database and the manifest.
- ADMIN-B13 **replaced** by ADMIN-B78.
- ADMIN-B78 **done.** `backup:restore <id>` replaces the database with a verified backup in one transaction, so a restore that fails leaves the data as it was. The backup may come from an older release: the tables added since are created afterwards. If that step fails, the command says so: the data is restored, and running the restore again is safe. Every connected app is disconnected (MCP-B14) and the cache is cleared. While it runs, a restore keeps the database as a script beside the backups; one left by an interrupted restore is deleted by the next backup once it is an hour old.
- ADMIN-B31 **left out.** There are no files to restore.
- ADMIN-B32 **partly.** A backup whose size or checksum disagrees with its manifest is refused. The archive limits do not apply: a backup is not an archive here.
- ADMIN-B33 **left out.** The framework's queue has no abort signal for a running job.
- ADMIN-B46 **partly.** The page says a backup was started and that it appears when it finishes. Missing: live progress and the failure of the last attempt on the page (a failed backup shows on the Jobs page).
- ADMIN-B41 **done.** Restore and scheduled backups "Coming soon" notices stand above the list.
- ADMIN-B14 **partly.** `GET /admin/export` builds and sends a zip with a manifest and one JSON file a table (users without password hashes, people, tasks, notes and who each names, comments and their likes, committees, objectives, KPIs with their readings and targets, audit log, the workspace's settings and each member's preferences, without secrets). Missing: it is built in the request, not by a queued job, and has no Markdown renders or documents.

### Service guarantees

- ADMIN-B36 **done** by convention: an action changes its rows and writes its audit entry in one transaction.
- ADMIN-B81 **done.** An audit entry that refers to another record keeps that record's ID beside its name, so the past can be followed through a rename and two people with one name are told apart. A field that names a record is written with `audit::Changes::reference`, which takes the ID (`{ "from", "to", "from_id", "to_id" }`: task and KPI owner, committee, objective, a task's or a decision's source note, the parent of a promoted task). The records an entry is about besides its subject are under `about` (`{ kind: [{ id, name }] }`: a committee member, a decision, a KPI reading or target, the tasks grouped, the people a note's text gained or lost). `user.person_linked` keeps `person_id` and `from_person_id`. The IDs, `about`, the source note and the parent are for the audit log only: a record's own History leaves them out, since its reader may not be allowed to open them. Entries written before 30 December 2026 have names only and are not filled in, because a guess by name could be wrong. Making a record still writes no entry, so who a record first belonged to is read from the first change's `from_id`, or from the record when it never changed.
- ADMIN-B37, ADMIN-B38 **left out.** They describe the original's own queue and API error envelope; the framework's are used as they are.

### Shell

- ADMIN-B19 **done.** On desktop, the avatar at the foot of the side menu opens the account menu (Account, Administration for an administrator, Sign out, and the language). On mobile (`< lg`), those live inside the floating bottom bar's **More** sheet alongside overflow destinations. The bar is glass: pages and lists run on under it to the foot of the screen, blurred, and keep room for their last row above it. It is solid in the Classic look and for a reader who asks for less transparency. It stands 8 px above the home indicator's area, and an app opened from the Home Screen on iOS fills the screen to its foot.
- ADMIN-B39 **done.** A missing or stale backup offers the same Create backup button as Backups. It queues the job and takes the administrator to Backups after the server accepts the request. The overview places alerts for failed jobs in seven days and missing or stale backups above links to members, jobs, backups and email. Workspace activity totals stay off this page.
- ADMIN-B40 **done.** Administration uses the full available content width with 20 px navigation icons and 44 px navigation rows. The pages are grouped as Workspace (with Notifications, NOTIF-B31), Work and strategy, and Maintenance, in a rail from `lg` and in a compact section picker opening a bottom sheet below `lg`.
- ADMIN-B43 **done.** Jobs and audit entries are said in words, grouped by day, with a run of reorders as one line.
- ADMIN-B70 **done.** Backups show five and the rest behind Show more; jobs and audit entries twenty-five.
- ADMIN-B71 **done.** An entry shows what it was done to, its reason, and before/after field diffs with human-readable labels and translated values.
- ADMIN-B72 **done.** Sign-ins and failed sign-ins are recorded with their method, shown only when asked for, and pruned after 30 days.
- ADMIN-B73 **done.** The log is narrowed by what was done and by a span of days, both days included, in the workspace's time zone.

### Jobs and audit

- ADMIN-B15 **done, differs from the original.** The page counts the jobs the queue holds (queued, delayed, running), then lists what failed in the last seven days and completed background job runs (`CreateBackup`, `PurgeTrash`) from the last thirty days, with execution duration, queue, attempts, actor, and an expandable debug metadata drawer. Retry hands a failed job to the queue's own retry. The original listed each waiting job and could cancel one; that needs the `jobs` table, which a Redis queue does not have, so the counts come from the queue itself whichever driver runs it (#126).
- ADMIN-B16 **partly.** The audit log is narrowed by kind, by what was done and by date, a hundred entries at a time: Show more asks for the next hundred. Missing: narrowing by actor.

### Deployment

- ADMIN-B51 **An install's own Arabic faces.** `FONTS_DIR` (default `storage/app/fonts`) may hold woff2 files named `text-<weight>.woff2` and `display-<weight>.woff2`; when it does, they become the Arabic text and display faces, served by `GET /fonts/<file>` with a generated `faces.css` that every page links. They cover the Arabic block only, so Latin stays in Inter; a weight they lack is drawn in their nearest weight, and only Arabic characters they do not contain fall through to Noto Sans Arabic. Any other file name is not served. With no such files the stylesheet is empty and nothing changes. The repository ships no such fonts; an operator adds files they are licensed to serve.
- ADMIN-B54 **Releases and channels.** `GET /health` is public and reports `db` (whether the database answers; 503 when it does not), `redis` when the queue runs on Redis (whether it answers; it does not change the status), `version` and `revision` (the release and the commit the image was built from, `ENAN_VERSION` and `ENAN_REVISION`). Every commit of main publishes `ghcr.io/tsubaie/enan:<sha>`, labelled with its version and revision, after `scripts/build/smoke-image.sh` started it on an empty database and ran `backup:create` and `backup:restore` in it. `:edge` moves to a commit only after its Gate passed. Versions are calendar versions, `YYYY.M.N`. The Prepare release workflow, run by hand, computes the next one from the date (UTC) and the existing tags, does nothing when nothing merged since the last release, sets `package.json` through a pull request it merges once the Gate passes, and tags the merge commit once its Gate passed. A tag `vYYYY.M.N` on a checked commit of main whose `package.json` says `YYYY.M.N` publishes `:YYYY.M.N`, `:YYYY.M`, `:YYYY` and `:latest` from that same image, together with a linux/arm64 image the release builds and smoke-tests natively first, and creates the GitHub Release (a pre-release gets its own tag only). A stable tag below the highest one already released is refused, so `:latest` never moves backwards. The original's `org.enan.schema` and `org.enan.contract` labels and its migration rollback check (ADMIN-B55) are left out: migrations run forward only, so going back after an update that changed the database means restoring its backup.
- ADMIN-B17, ADMIN-B20, ADMIN-B34, ADMIN-B35, ADMIN-B50, ADMIN-B52, ADMIN-B53, ADMIN-B55 **left out.** They describe the original's own deployment (its proxy handling, headers, database file, installable app, migration rollback). The framework's defaults stand.
- ADMIN-B18 **partly.** Secrets are never logged by this code and configuration structs redact them in `Debug`. A recursive log redactor is not ported.
- ADMIN-B56 **The updater.** The `updater` service of `compose.production.yaml` runs the app's own image with `updater:run` and the Docker socket; the app never touches Docker. At start and then daily (`ENAN_UPDATE_INTERVAL_SECONDS`) it pulls the tag the app container was created from and, when that tag names another image, announces it (`available`). It installs only when asked: it runs `backup:create` in the app container, stops the app, keeps it aside as `<name>-enan-previous`, creates the new container with every setting compose gave the old one and none its image gave it, and waits up to `ENAN_HEALTH_TIMEOUT_SECONDS` (180) for it to run and for its `/health` to report the database and the new image's revision. Then the previous container is removed; otherwise the new one is removed and the previous one renamed back and started, and the status names the step, the error, the new container's last log lines, the backup, and the command that restores it (the database is never restored by itself). A failed backup changes nothing. The updater writes `state.json` before each step, so after a restart it finishes or reverses an update it was in the middle of. When the updater still runs the image it just replaced, it starts a new updater on the new image, which removes the old one and takes its name. After a successful update, and whenever the updater starts, it makes the `voice-worker` service's container again on the image the app runs when it is behind: the new one first, then the old one is stopped with its own grace period. A rolled-back update leaves the worker as it was, and a worker that cannot be moved is logged without undoing the app's update.
- ADMIN-B57 **Check now and Install now.** Administration → Updates leaves the request in `ENAN_UPDATER_DIR/commands` (default `storage/app/updater`, the volume both services share), which the updater reads every five seconds; each request is audited. Install now names the image the administrator saw, and the updater installs nothing else: when the tag moved again, it announces the newer one instead.
- ADMIN-B58 **A new version is announced.** While one waits, an administrator sees a dot on the account mark (and on More on a phone) and beside Administration, which then opens Updates.
- ADMIN-B59 **Progress and the end of an update.** During an install the page asks `GET /admin/updates/status` every 1.5 seconds and shows the step (backup, switch, verify, "Step n of 3") on the same bar as a backup; while the app restarts it says it is reconnecting. When the update this page followed ends, it says so, names the version now running, and offers Reload page, which loads the new version's page. A failed update shows what is described in ADMIN-B56. Without a status the page says the updater is not running and how to start it; with no check for three intervals, that it has stopped.
- ADMIN-B77 **Update history.** Below the current status, administrators can read a dated table of install requests and reported outcomes, newest first, ten at a time. The table stays available without a connected updater. The audit log supplies each request, image ID and administrator. A request alone does not prove that an installation ran. The updater saves each installation, rollback, failed rollback or backup failure in a separate file under `ENAN_UPDATER_DIR/history/` with the time and target image. The last recoverable result in `status.json` is included once. Older outcomes cannot be reconstructed from requests. Checks, container output, errors and restore commands are excluded from the history.
- ADMIN-B79 **What's new.** While a new version waits, the Update available card shows what changed, chosen by the tag the app follows: on `edge`, the titles of the commits between the running and the new revision (newest first, 25 at most); on any other tag, the GitHub releases after the running version up to the new one (10 at most, 50 KB of notes), rendered as notes are (NOTES-B07). Only the updater asks GitHub (`api.github.com`, no redirects, 10 seconds), during a check, about the repository named by the image's `org.opencontainers.image.source` label. A failure never fails the check: the card says the notes are unavailable and links to GitHub, and the next check asks again, as it does while a new release is not published yet. Notes once read are kept while the images stay the same; Check now reads them again and keeps what it had if that fails.
- ADMIN-B67 to ADMIN-B69, ADMIN-B74, ADMIN-B75 **left out.** Automatic installing, the install window, pausing and Try again, history, the updater's own protocol and alerts: an update is installed only by Install now.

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
| GET, POST `/admin/backups`; DELETE `/admin/backups/{backup}`; GET `…/download` | `backups`, `backup_downloads::show` |
| GET `/admin/export` | `exports::show` |
| GET `/admin/jobs`; DELETE `/admin/jobs/{job}`; POST `/admin/jobs/{job}/retry` | `jobs`, `job_retries::store` |
| GET `/admin/audit` | `audit_entries::index` |
| GET, POST `/admin/updates`; GET `/admin/updates/status`; POST `/admin/updates/check` | `updates`, `update_statuses::show`, `update_checks::store` |

## UI

Each page is the original's, in `resources/js/pages/admin`: `Overview`, `Settings`, `Users`, `SignIn`, `Mail`, `Tasks`, `Notes`, `Objectives`, `Backups`, `Jobs`, `Updates`, `Audit`; and `auth/Setup`, `auth/Recovery`. A form that is filled in and then sent is Inertia's `<Form>`; a switch or a choice saves on its own.

## Differences from the original

- A member who opens an administration page gets 403, not 404.
- There are no passkeys. The updater is a command of the app, not a separate Go program, and has no automatic installing (ADMIN-B67 to ADMIN-B69).
- An audit action is written `subject.done` (`task.completed`), and the page says it in the original's words.
- The Google client is the server's own and is not saved from the page.
- A backup is a folder with the database and a manifest, and its download is a zip; the original's is a tar archive with files.
- The export is a download built in the request, not a queued job.
- A model is typed as an id; there is no catalog.
- The edit dialog of a member also links a person and makes a new temporary password, which the original's requirements ask for and its page does not have.
- "Sign out everywhere else" is on the account page and asks for the password.

## Tests

- `tests/suite/setup_recovery.rs`: ADMIN-B01, B02, B22.
- `tests/suite/admin_users.rs`: ADMIN-B03, B04, B06, and ACCT-B07.
- `tests/suite/login_codes.rs`: ADMIN-B63, and ADMIN-B64 and B03 for a code that is not sent.
- `tests/suite/admin_settings.rs`: ADMIN-B07, B08, B09, B42, B80.
- `tests/suite/admin_sign_in.rs`: ADMIN-B64, B65, B72.
- `tests/suite/admin_mail.rs`: ADMIN-B60, B61.
- `tests/suite/admin_backups.rs`: ADMIN-B12, B14, B44, B78. `scripts/build/smoke-image.sh` restores for real, also from a backup older than a table. The snapshot statement (`VACUUM INTO`) cannot run inside a test's transaction, so it is proved on a database file of the test's own; `create` as a whole (the snapshot of the application's own database, then the prune) is not covered.
- `tests/suite/admin_jobs.rs`: ADMIN-B15 (including native `queue::retry` requeue, queue-outage distinction, and worker fail-retry-succeed coverage), B16, B39.
- `tests/suite/sessions.rs` and `resources/js/pages/auth/Login.test.tsx`: framework 5/min per-email+network throttling, JSON 429 vs 422 vs route throttle, cross-network 20/15m budget, inactive/disabled generic responses, IPv6 `/64` grouping, concurrent requests, ADMIN-B72 audit counts, and English/Arabic error mapping.
- `tests/suite/audit_references.rs`: ADMIN-B81. `tests/suite/task_history.rs`: ADMIN-B36 (each task action names the signed-in member, and a change whose entry fails is not made) and TASKS-I05 (two subtasks added at once).
- `tests/suite/send_login_code_job.rs`: ADMIN-B63 through a real mail transport, in English and Arabic.
- `tests/suite/trash_purge.rs`: ADMIN-B48, B72.
- `tests/suite/updater.rs`: ADMIN-B56, B57, B58, B59, B79, against a stand-in for Docker. The real swap is not covered by a test: it was run by hand on a compose project (see the pull request).
- `resources/js/layouts/admin-sections.test.ts`, `resources/js/pages/admin/*.test.ts(x)`: ADMIN-B08, B09, B15, B39, B40, B43, B64, B65, B72, B73, B80.
- `resources/js/layouts/AppShell.test.tsx`: ADMIN-B80 (a saved colour shows without a reload), AI-B21. `e2e/shell.spec.ts`: ADMIN-B19 on a phone.

## Out of scope

- Automatic installing of updates, passkeys, uploaded wallpapers, tag management, server timing.
- Notes reading its types and templates from the settings.
