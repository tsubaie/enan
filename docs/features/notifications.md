# Feature: Notifications

**Status:** delivered: NOTIF-I01 to NOTIF-I03, NOTIF-B01 to NOTIF-B21, NOTIF-B30 to NOTIF-B34, with KPIS-B30 (the reminder itself).
**Owner:** `src/actions/notifications.rs`, `src/actions/reminders.rs`, `src/models/notification.rs`, `src/events/mod.rs`, `src/listeners/notifications.rs`, `src/jobs/send_task_reminders.rs`, `src/jobs/send_kpi_reminders.rs`, `src/jobs/purge_notifications.rs`, `src/notifications.rs`, `resources/views/mail/notice.html`, `resources/js/components/NotificationList.tsx`, `resources/js/pages/admin/Notifications.tsx`, `resources/js/pages/notifications`, the bell in `resources/js/layouts/AppShell.tsx`
**Source:** ported from the original Enan app's `docs/features/notifications.md` and its ADR 0022. The requirement ids are this port's own: the original's numbering covers kinds this app does not have.

## Purpose

A member learns, inside the app, of what was done that concerns them and of what is due: a task given to them, a mention, a KPI that went off target, a date that arrived. The feed is stored for each member and asked for by the browser. An administrator chooses, for each kind, whether it shows in the app and whether it is also emailed. Nothing is pushed.

## Vocabulary

| Field | Values |
|---|---|
| kind | `task.assigned`, `task.due_today`, `task.overdue`, `task.snooze_ended`, `note.mentioned`, `comment.mentioned`, `kpi.off_target`, `kpi.reading_due` |
| subject_type | `task`, `note`, `kpi`, `person` |
| kind filter | `all` (default), `tasks`, `notes`, `kpis`, `comments` |

## Data model

### `notifications`

| Column | Type | Notes |
|---|---|---|
| `id` | uuid | primary key (UUID v7) |
| `user_id` | uuid | to `users`, deleted with the member |
| `kind` | string | one of the kinds |
| `subject_type`, `subject_id` | string, uuid | the record the line is about; no foreign key |
| `actor_id` | uuid | nullable, to `users`, null on delete; empty for a reminder |
| `read_at` | timestamp | nullable; empty is unread |
| `created_at`, `updated_at` | timestamp | `created_at` is when the news last happened |

Index `(user_id, read_at, created_at)`. Unique `(user_id, kind, subject_id)` where `read_at` is null.

## Invariants

| ID | Rule |
|---|---|
| NOTIF-I01 | A line belongs to one member. A change that concerns several members writes a line for each. |
| NOTIF-I02 | A member has at most one unread line of a kind about a record. |
| NOTIF-I03 | A member reads and changes only their own lines. No route takes a user id, and another member's line answers 404. |

## Behaviours

| ID | Behaviour |
|---|---|
| NOTIF-B01 | **Who is told.** People are told through the member they are linked to (ADMIN-B06). A person with no member, a person in the trash and a deactivated member get nothing. |
| NOTIF-B02 | **Never of one's own doing.** Whoever made the change gets no line for it. |
| NOTIF-B03 | **Repeats.** News that repeats while its line is unread brings that line to the top with the new actor; it does not add a line. Once the line is read, the same news is a new line. |
| NOTIF-B04 | **The bell** in the header shows how many lines are unread: nothing at zero, `99+` above 99. The bell stays beside the account in the top bar at every width, including when navigation is collapsed. The number is asked for again every 60 seconds and when the window regains focus. |
| NOTIF-B05 | **Opening a line** marks it read and opens its record, in one request. |
| NOTIF-B06 | **A record in the trash.** Its lines are neither shown nor counted, and return if the record is restored. The title shown is the record's name now. A member who loses direct access to the record no longer sees its notification in the feed, bell or counts. Opening that line returns 404. |
| NOTIF-B07 | **The bell's list** shows ten lines, unread first, then newest first, read from the server each time the bell is opened, with "Mark all as read" and a link to the page. |
| NOTIF-B08 | **Mark all as read** reads every unread line of the member's; on the page with a kind chosen, those of that kind. |
| NOTIF-B09 | **The page** `/notifications` lists the newest hundred lines, twenty at a time with "Show more". It is reached from the bell and, on a phone, from "More". |
| NOTIF-B10 | **Kind filter** narrows the page's list and its total. The bell's number is not narrowed. |
| NOTIF-B11 | **Unread filter** lists unread lines only. Both filters are kept in the address. |
| NOTIF-B12 | **A reading clears a KPI's reminder.** When a reading is added or one of a date is overwritten, the KPI's unread `kpi.reading_due` lines are read for everyone. A `kpi.off_target` line stays while the KPI is off target, and is read for everyone when a reading or a target takes it out of that status. |
| NOTIF-B13 | **Retention.** Nightly at 03:15 UTC a read line is deleted 30 days after it was read, and an unread one 180 days after it was written. |
| NOTIF-B14 | **`task.assigned`**: a task or subtask is created with an owner, or its owner changes to someone else. Clearing the owner tells nobody. |
| NOTIF-B15 | **`note.mentioned`**: a note's content comes to mention someone it did not mention before (NOTES-B08). |
| NOTIF-B16 | **`comment.mentioned`**: a comment names people the way a note does (`@` and the whole name). The line is about the record commented on, so several comments on one record are one unread line. |
| NOTIF-B17 | **`kpi.off_target`**: a reading added, overwritten or deleted, or a change of targets, moves a KPI from any other status to off target; its owner is told with a red off-target indicator and a text label. |
| NOTIF-B18 | **`task.due_today`**: from 04:00 in the workspace's time zone, the owner of an open task due that day is told, once. The run repeats each hour for the rest of the day and writes nothing more, so an hour the scheduler missed is caught up. A run is not queued while one is waiting or running. |
| NOTIF-B19 | **`task.overdue`**: in the same run, the owner of an open task up to 30 days late is told once, not again each morning it stays late. A task given to someone else while late tells its new owner too. A run that was missed is caught up by the next. |
| NOTIF-B20 | While the bell's newest lines are read, the popover shows three placeholder lines in their shape, and a changed filter on the notifications page shows the feed's placeholder lines until the new lines arrive (EP-B56). |
| NOTIF-B21 | **`task.snooze_ended`**: in the morning task reminder run (`SendTaskReminders`), an open top-level task whose `snoozed_until <= today` notifies its owner and whoever snoozed it once, then clears `snoozed_until` and `snoozed_by`. While snoozed, a task emits neither `task.due_today` nor `task.overdue`. |
| NOTIF-B30 | **Channels**: the workspace setting `notifications.channels` names every kind with `in_app` and `email`, each yes or no. With nothing saved, every kind shows in the app, and `task.assigned`, `note.mentioned` and `comment.mentioned` (the kinds that ask a member to act) are also emailed. A value that leaves a kind out, names an unknown one or is not yes or no for both is refused. |
| NOTIF-B31 | **The Notifications page** `/admin/notifications`, in Administration's Workspace group, lists the kinds with a switch for the app and one for email. A switch saves the whole setting at once through `PATCH /admin/settings`, so it is audited as every setting is (ADMIN-B07). It is an administrator's; the page says when no mail server is set up. |
| NOTIF-B32 | **A kind kept out of the app** is still written, as read, so the reminders still know it was sent and send it once; it is neither listed nor counted in the bell or on the notifications page. Brought back into the app, its lines show as read. |
| NOTIF-B33 | **Email**: when a new line is written for a member and its kind is emailed, a `Notified` notification is queued to them through the framework's mail channel, after the change is saved. A line brought to the top again (NOTIF-B03) sends nothing. The email is in the member's own language (`user.locale`, else the workspace's), from the workspace's mail server and name, and says what happened, names the record, and opens it where NOTIF-B05 does, with the link written out below the button and a line saying why it was sent. Recipients must have direct access to the record when the email is queued, including for email-only kinds. A record in the trash is not emailed, and nothing is emailed while no mail can go out, by the rule the sign-in code follows (a server saved or given, or another `MAIL_MAILER`): the line is still written. |
| NOTIF-B34 | **What an email shows**, top to bottom, on white with hairline rules and no boxes: the app's mark and the workspace's name; a short label naming the kind, coloured as the bell colours it (overdue red; due today and off target amber; the rest green); the record's name as the headline; what happened and who did it (a reminder names no one); one sentence saying what to do; and a dark button that opens it. Below a rule come the link written out on its own line, why it was sent, and a link to the app. The inbox shows that sentence beside the subject. The text body says the same without the hidden preview line or the link twice. |
| KPIS-B30 | **`kpi.reading_due`**: in a run at the same hour, the owner of a live KPI with reminders on and no reading dated in the current period is told once a period. A run is not queued while one is waiting or running. |

## How a line is written

A change dispatches a domain event inside its transaction (`TaskAssigned`, `NoteMentioned`, `CommentMentioned`, `KpiWentOffTarget`, `KpiLeftOffTarget`, `KpiReadingRecorded`), and a listener writes the lines after the commit (ADR 0096). A change that rolls back tells nobody. If a listener fails after the commit, the change stands, the failure is logged and its line is lost; whoever made the change is not shown an error. The reminders are not reactions to a change: their jobs write lines directly, and running one twice writes nothing more.

## Routes

| Route | Handler |
|---|---|
| `GET /notifications?unread=&kind=` | `notifications::index` |
| `POST /notifications/{notification}/read` | `notification_reads::store` |
| `POST /notifications/read-all` (`kind` optional) | `notification_read_all::store` |
| `GET /admin/notifications` | `notification_settings::show` |

Every page also carries `nav.notifications` (the unread number) and, only when asked for, `notices` (the bell's ten lines).

## Differences from the original

- **Lines are written after the commit by a listener**, not inside the change's transaction (ADR 0096 over the original's ADR 0022).
- **`comment.mentioned` is new.** The original has no mentions in comments.
- **`note.mentioned` follows the note's content**, since participants here are the people the content mentions (NOTES-B08).
- **No `job.finished` and no `update.*` kinds:** this app has no AI jobs and no updater.
- **No stored payload.** The actor's name and the record's title are read when the feed is shown.
- **`task.due_today` is skipped when already told that day**, since this scheduler has no once-a-slot key.
- **The task reminders skip a deactivated member**, as the KPI reminders do; the original's did not.
- **A deleted reading and a change of targets are followed too**; the original watched only a reading added or changed.
- **Only a write that takes a KPI out of off target reads its `kpi.off_target` line**; the original read it on any reading, so a second bad reading could hide the notice from an owner who had not seen it.
- **Marking a line read twice is not an error**; the original answered 404.

## Email

Every email of the app extends `resources/views/mail/base.html`, which puts the workspace's mark and name in the header and a link to the app in the footer. The framework's frame and components are copied to `resources/views/vendor/laravel/mail/` (keep their file names: the framework uses a copy in place of its own) so that:

- an email carries its reader's `lang` and `dir`, and Arabic reads right to left;
- it is drawn in the app's colours, light only (as Gmail shows it): white, hairline rules, no boxes or shadows;
- a view may pass `preheader`, the line an inbox shows beside the subject;
- the button is a styled link (no image), at least 44 px tall and full width on a phone;
- the fonts are ones Gmail and Outlook have, Arabic included, since they ignore web fonts.

Beside the framework's `button`, `panel`, `table`, `subcopy`, `header` and `footer`, the copy adds `eyebrow(label, tone, dir)`: the kind's label above the headline. The header shows `public/mail/logo.png` (the mark, white on green, as a PNG since mail apps do not show SVG) beside the workspace's name; `MAIL_LOGO_URL` replaces it. Each email also has a plain-text body made from the same view (`mail_text` is true there).

## Tests

`tests/suite/notifications.rs` (the feed, its routes and each trigger through its own endpoint), `tests/suite/notification_jobs.rs` (the two reminder jobs and the purge, each run twice), `tests/suite/notification_channels.rs` (NOTIF-B30 to NOTIF-B34), `resources/js/components/NotificationList.test.tsx`, `resources/js/pages/admin/Notifications.test.tsx`.

## Out of scope

Email, push and live sockets; per-member preferences; digests; marking a line unread; a bottom sheet for the bell on touch devices; telling an owner in the KPI record whether a reminder will reach them (the hint there still says no owner has a login).
