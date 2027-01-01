# Feature: Mobile API

**Status:** in progress. MOBILE-B01 to MOBILE-B33 are delivered. Writing notes, KPIs and people, recordings and push follow.
**Owner:** `src/routes/api.rs`, `src/actions/{mobile,idempotency}.rs`, `src/models/mobile.rs`, `src/http/api_document.rs`, `src/support/json_schema.rs`, `docs/api/v1.json`, `scripts/build/api-breaking.sh`, `src/http/handlers/{workspace,app_authorizations,app_tokens,devices,device_browsers,device_phones,account_phones,me,assignees,api_home,api_tasks,api_task_completions,api_task_reopenings,api_task_restorations,api_task_promotions,api_notes,api_kpis,api_committees,api_decisions,api_people,api_notifications,api_notification_reads,api_notification_read_all}.rs`, `src/http/middleware/{workspace,mobile}.rs`, `resources/js/pages/app`
**Decisions:** ADR 0077 (the versioned API and its tokens), ADR 0100 (offline edits and push).

## Purpose

The Enan app for phones works with a member's own installation. It asks for what the web pages ask for, through the same rules, and answers in JSON under `/api/v1`. The web's own JSON requests (the Assistant and the voice uploads) use the same addresses.

## Data model

| Table | Holds |
|---|---|
| `personal_access_tokens` | The framework's own table: a member, the device's name, the SHA-256 digest of the token, what it may do, and when it was last used. |
| `app_sign_in_codes` | The codes on their way from the browser to the app: the member, the SHA-256 digest, the challenge and the end time. |
| `idempotency_keys` | The edits that phones made: the member, the edit's own ID, the SHA-256 digest of the request, and the record (the member themselves for "read all"). |

## Behaviours

- MOBILE-B01 **Finding the installation.** `GET /api/v1/workspace`, signed out, says that the address is an Enan, the workspace's name, the release, the API's version and whether setup is complete. It says nothing about the members. 60 calls a minute.
- MOBILE-B02 **The API's version** is a number, raised by one when something is added that the app has to ask for, so the app can say that a server is too old.
- MOBILE-B03 **Tokens** start with `enan_` and open the API only with the `mobile` scope. They never open a page. Without a valid token the answer is 401; without the scope it is 403.
- MOBILE-B04 **The web keeps its session** on the same addresses, with the same protection against requests from another site.
- MOBILE-B05 **A deactivated member** gets 401 at the next request.
- MOBILE-B06 **Every signed-in call** follows the workspace's settings, its time zone among them (ADMIN-B07), and counts towards 600 calls a minute for each member. The addresses with a stricter limit keep it.
- MOBILE-B07 **Signing in** happens in the phone's own browser, at `/app/authorize`. A guest signs in there in any way the workspace offers, with two-factor when it is on, and returns to the question. The page names the member and offers **Continue**, **Use another account** and **Cancel**. It never continues by itself.
- MOBILE-B08 **The request** needs an S256 challenge, a `state` and the callback `enan://sign-in`, which is fixed in the server. Any other request is told to the member and never sent anywhere.
- MOBILE-B09 **The code** is random, kept only as a digest, lasts a minute, works once and belongs to one member and one challenge. `POST /api/v1/tokens` exchanges it with its verifier and the device's name. Every failure gives the same answer, `errors.code = ["code_invalid"]`, and any use spends the code. 20 calls a minute.
- MOBILE-B10 **The browser** is signed out again when the member signed in only for the app. That holds when they close the page and start again from the app. A browser that was already signed in stays so.
- MOBILE-B11 **The end of access.** Signing out in the app ends that phone. A new password and "Sign out everywhere else" end every other device, from the web or from a phone. An administrator's password reset, recovery, deactivation and a restored backup end them all. The password and the phones change together or not at all, and a code asked for with the old password is not given. A request that came in before a reset cannot bring the old password back.
- MOBILE-B12 **The audit log** has the sign-in, and names "Enan mobile" beside the member for what a phone changes.
- MOBILE-B13 **Devices.** Account lists phones beside browsers, with the name, the last use and a way to sign one out, on the web and at `/api/v1/devices`. A phone with no connection learns that it was signed out when it next goes online, and Account says so.
- MOBILE-B14 **Unused phones** are signed out after 90 days, nightly at 03:45 UTC. Each use starts the 90 days again.
- MOBILE-B15 **Me.** `GET /api/v1/me` has the member, the person they are linked to, whether they see the whole workspace and may administer it, whether AI and the Assistant are on for them, and the workspace's name, time zone, today's date and the hour from which today's tasks are late. A phone without a connection works out "today" and "overdue" from these.
- MOBILE-B16 **Home.** `GET /api/v1/home` is the web's Home (HOME-B01) with today's `date` and `week_tasks`: the tasks behind the counts of the week, the nearest first and at most 100. The count of each day says when there are more.
- MOBILE-B17 **Reading tasks.** `GET /api/v1/tasks` takes the filters of the web's list and gives a page, the count of every view and the view that was used. `GET /api/v1/tasks/{task}` is the web's record. `GET /api/v1/assignees` has the people a task can be given to. What a member may not see is missing, or 404.
- MOBILE-B18 **Editing a task.** `PATCH /api/v1/tasks/{task}` changes the fields that are sent. Every change answers with the task as it is now, its new `revision` with it. An edit made on an older revision changes nothing and gets `errors.revision = ["conflict"]`. For a field that is refused, `errors` has its name, and the app has its own words.
- MOBILE-B19 **Completing.** `POST` and `DELETE /api/v1/tasks/{task}/completion` complete and undo, by the `op` of the completion. With open subtasks the answer is 422 with `errors.subtasks = ["rule_violation"]` and `open_subtasks`, how many there are; `force` completes them too. `POST /api/v1/tasks/{task}/reopening` reopens.
- MOBILE-B20 **An edit sent twice happens once.** Every change of a record needs an `Idempotency-Key`, a UUID that the phone gives the edit; without one the answer is `errors.idempotency_key = ["required"]`. The first request does the work. Another with the same key does nothing and answers with the record as it is now, though its input may no longer be allowed. The key is saved in the transaction of the change, so one that was refused can be used again, and of two at the same moment one waits for the other. It belongs to one member and one request: with a different one the answer is `["reused"]`. Keys are deleted after 90 days, nightly.
- MOBILE-B21 **The document.** `docs/api/v1.json` is the OpenAPI 3.1 document of what the app calls. It is made from the types that the handlers take and answer with, by `laravel api:document`, and never edited by hand. A test fails when it is out of date, when an address is missing from it, or when an answer is not as it says. The addresses that only the web calls, the Assistant's and the voice uploads', are not in it yet: they join it when the app uses them.
- MOBILE-B22 **No breaking changes.** The app on a phone is not updated together with the server. CI compares the document with the one before the change and fails when an app written for the old one could break: an address, a field of an answer or its type that changes or goes, an answer's list of values that grows, or an input that asks for more. Such a change needs `/api/v2` (ADR 0077). Something new that is added passes. `scripts/build/api-breaking.sh` does the same on a developer's machine.
- MOBILE-B23 **Notes.** `GET /api/v1/notes` and `GET /api/v1/notes/{note}` are the web's list and record. The lists of MOBILE-B23 to B25 and B27 each take the filters of the web's list and give today's date, the view that was used, the count of every view and a page. Each task of a note has its due date, its owner and how late it is.
- MOBILE-B24 **KPIs.** `GET /api/v1/kpis` and `GET /api/v1/kpis/{kpi}`, with the readings, the targets and the periods.
- MOBILE-B25 **Committees.** `GET /api/v1/committees` and `GET /api/v1/committees/{committee}`, with the members, the decisions, the open tasks and the notes.
- MOBILE-B26 **Decisions.** `GET /api/v1/decisions/{committee_decision}` is one decision by its own ID, with its committee. It is hidden with its committee, and 404 once the committee no longer lists it. `PATCH` takes the `revision` and the `status`, and nothing else of the decision. Who may change the committee may change it; for a member who only reads the committee it is 403.
- MOBILE-B27 **People.** `GET /api/v1/people` and `GET /api/v1/people/{person}`. Each task of a person has its `revision`, status, priority and how far its subtasks are, so the app can complete it from there.
- MOBILE-B28 **Notifications.** `GET /api/v1/notifications` is the member's own feed (NOTIF-B09), at most 100 lines and not in pages, with the filters `kind` and `unread`. `unread` in the answer counts every unread line, whatever the filter. Each line has the `subject_type` and the `subject_id` of the record it is about. A month of AI spending (`ai_budget`) is not a record, so its ID opens nothing.
- MOBILE-B29 **Reading notifications.** `POST /api/v1/notifications/{notification}/read` and `POST /api/v1/notifications/read-all`, for all or for one `kind`, answer with how many are still unread. They need an `Idempotency-Key` like every edit, so "read all" that is sent again leaves alone what arrived in between.
- MOBILE-B30 **Hidden records.** For every record and every change, one that the member may not see gets the same 404 as one that does not exist, also when the request has no `Idempotency-Key` or is not valid. It is in no list and no count, and no notification names it. The people's directory is open to every member, but a person's tasks and notes are only those the member may see.
- MOBILE-B31 **Making a task.** `POST /api/v1/tasks` makes a task, or a subtask when it has a `parent_id`, and answers with it. The key is saved with the ID of the new task, so the same request sent again makes nothing and gets that task (MOBILE-B20).
- MOBILE-B32 **Deleting and restoring.** `DELETE /api/v1/tasks/{task}` moves a task and its subtasks to the trash under the `op` that the phone gives, and `POST /api/v1/tasks/{task}/restoration` with that `op` brings back what it removed. A subtask has the same addresses as a task. Only the creator, or a member who sees the whole workspace, may do either.
- MOBILE-B33 **A subtask of its own.** `POST /api/v1/tasks/{task}/promotion` makes a subtask a task.

## Tests

- `tests/suite/mobile_api.rs`: MOBILE-B01, B03 to B06. The limits are the framework's `Throttle`, which is not tested here.
- `tests/suite/mobile_sign_in.rs`: MOBILE-B07 to B14. `tests/suite/admin_backups.rs`: MOBILE-B11 for a restore. `tests/suite/setup_recovery.rs`: MOBILE-B11 for recovery.
- `resources/js/pages/app/Authorize.test.tsx`: MOBILE-B07, B08. `resources/js/pages/account/Index.test.tsx`: MOBILE-B13.
- `e2e/mobile-sign-in.spec.ts`: MOBILE-B07 and B09 in a browser.
- `tests/suite/mobile_tasks.rs`: MOBILE-B15 to B20. A test has one database connection, so two sends at the same moment are not tested there.
- `tests/suite/mobile_entities.rs`: MOBILE-B23 to B33.
- `tests/suite/mobile_contract.rs`: MOBILE-B21. MOBILE-B22 is the **API contract** job in CI.
