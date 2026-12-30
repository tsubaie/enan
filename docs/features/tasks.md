# Feature: Tasks

**Status:** in progress. Delivered so far (slices 1 to 7): TASKS-B01, TASKS-B02 (the status rule), TASKS-B03, TASKS-B04, TASKS-B06, TASKS-B07, TASKS-B11, TASKS-B12, TASKS-B16, TASKS-B18, TASKS-B19, TASKS-I02, TASKS-I03, with slice 8 (Notes links) TASKS-I06 and TASKS-B22, with slice 6a TASKS-B02a, TASKS-B02b and TASKS-B17, and with slice 6b TASKS-I01, TASKS-I04, TASKS-I05, TASKS-B08 and TASKS-B09. Slice 6 is delivered in two pull requests: 6a is completion, the sidebar count and the refresh; 6b is subtasks and grouping. Slice 7 added the priority and due-day facets of TASKS-B05. Slice 8 reworked the checklist (TASKS-B08): drag by a grip, a menu per line, a progress bar. Slice 9 set status, priority and due date as the record's facts strip (EP-B52). Slice 10 added comments with a thumbs-up and a pin (TASKS-B20, TASKS-B21). The **Slice** column says which pull request delivers each requirement; a requirement is done only when its named test exists and passes.
**Owner:** `src/actions/tasks.rs`, `src/models/task.rs`, `resources/js/pages/tasks`
**Source:** ported from the original Enan app's `docs/features/tasks.md`. Requirement ids are kept. The list and record behaviour is in [entity-pages.md](entity-pages.md).

## Purpose

Capture everything the office must do, keep it in a GTD-style flow, and show what is overdue, due today, and waiting on others.

## Vocabulary

| Field | Values |
|---|---|
| status | `inbox` `next_action` `waiting_on` `someday` `completed` `closed` |
| priority | `low` `medium` `high` `urgent` or none. Rank for sorting: urgent 4, high 3, medium 2, low 1, none 0 |
| band | `overdue` `today` `week` `later` `nodate`, ranked 0 to 4. A completed task has no band |
| subtask | A task with a parent. One level deep only |

## Data model

Table `tasks`, with framework conventions (UUIDv7 key, `created_at`/`updated_at`, `deleted_at`) plus two recorded departures: `revision` for save conflicts and `deleted_op_id` so one delete operation can be undone as a whole.

| Column | Type | Notes |
|---|---|---|
| `id` | uuid | Primary key, UUIDv7 |
| `revision` | integer | Starts at 1; every write is `WHERE id AND revision` and adds 1 |
| `title` | string | Trimmed, 1 to 500 characters |
| `description` | text, nullable | Up to 50,000 characters |
| `status` | string | Default `inbox` |
| `priority` | string, nullable | |
| `due_date` | date, nullable | A calendar day, no time |
| `completed_at` | timestamp, nullable | |
| `parent_id` | uuid, nullable | Self reference; `ON DELETE SET NULL` |
| `sort_order` | integer | Position among siblings. Unique among a parent's live subtasks; top-level tasks are never listed by it, so theirs are not constrained |
| `search_text` | text | Normalised title and description, written by the service |
| `created_by`, `updated_by` | uuid, nullable | Users |
| `deleted_op_id` | uuid, nullable | The delete operation that removed the row |

Tables `task_completions` (the operation: its id, the task it was asked for, who, and when it was undone) and `task_completion_items` (each row it changed, the status that row held, and the revision it was left at) record one completion as one operation.

Table `audit_log` holds one row per delete, restore, completion, undone completion, reopening, promotion, reorder and grouping, and one row per field an update changed, so the record's activity can say what was edited: `actor_id`, `action` (`task.title_changed`, `task.description_changed`, `task.status_changed`, `task.priority_changed`, `task.due_date_changed`, or `task.updated` for a save that changed no value; `task.deleted`, `task.restored`, `task.completed`, `task.completion_undone`, `task.reopened`, `task.promoted`, `task.subtasks_reordered` on the parent, `task.grouped` on the new parent), `subject_id`, and the `reason` given on a delete.

Table `comments` holds the comments of every module (the original's data model keeps them polymorphic): `entity_type` (`task`), `entity_id`, `body`, `created_by` (null once the member is gone), `pinned_at` (null unless pinned), and the timestamps, indexed by `entity_type`, `entity_id`, `created_at`. Table `comment_likes` holds one row per member per comment (`comment_id`, `user_id`, unique together), removed with either.

`owner_id` is a nullable foreign key to `people`, added with the People module ([people.md](people.md)). `committee_id` is a nullable foreign key to `committees`, added with the Committees module ([committees.md](committees.md)): a task is given to an active committee from its record or its create form, and keeps it when the committee is archived or in the trash (COMM-B03, COMM-I03). `source_note_id` came with Notes.

Invariants:

| Id | Rule | Enforced by | Slice |
|---|---|---|---|
| TASKS-I01 | A subtask cannot have subtasks; a task with children cannot become a subtask. A task in the trash takes no new subtasks. | One trigger (on insert, and on update of `parent_id`) and the service (refused as a field error) | 6b |
| TASKS-I02 | No self-parent. | CHECK | 1 |
| TASKS-I03 | `completed_at` is set if and only if `status = completed`. | CHECK | 1 |
| TASKS-I04 | Deleting a parent soft-deletes its live subtasks under the same operation id. Restoring by that id restores exactly those; a subtask deleted earlier stays deleted. A subtask is never restored under a parent that is itself in the trash. | Service | 6b |
| TASKS-I05 | `sort_order` is unique among a parent's live subtasks; a reorder names every live subtask once and rewrites all their positions in one transaction, or changes nothing. Two reorders at once wait their turn, and the last one stands. A subtask restored on its own goes to the end. A position is not something a reader wrote, so a reorder does not move `revision`. The original's index also covered top-level tasks; here it is narrowed to subtasks, because nothing lists top-level tasks by position. | Partial unique index and service | 6b |
| TASKS-I06 | The link to a note survives the note going to the trash (NOTES-I06). The foreign key clears it only if the note row itself is ever deleted. |

## Behaviours

| Id | Requirement | Slice |
|---|---|---|
| TASKS-B01 | **Create.** Title is required. Defaults: status `inbox`, no priority, no date. The form is the record before it exists: the title, the facts strip (status, priority, due date) and the description, in the record's places; the status may be any open one, and `completed` is refused. A new task is appended to the end of its siblings. | 1 |
| TASKS-B02 | **Status.** Any change between the four open statuses is a plain save. Saving `status: completed` is refused (422): completing is its own action. A completed task takes no plain save at all: it is refused as a conflict until it is reopened, and the reload that follows drops the edit, since the record is then read-only (EP-B10). | 3 |
| TASKS-B02a | **Complete.** The record action waits for pending edits before submitting the current revision. List and subtask checkboxes remain available. Completion shows a green checkmark and Undo for eight seconds, pausing while the toast stack is hovered or focused. A successful completion gives a brief burst of color at the control unless reduced motion is enabled. Completing an already completed task is a conflict. With open subtasks it is refused with their count unless forced; forcing completes them too. One operation records every row it changed and what each held before. | 6a |
| TASKS-B02b | **Undo completion** restores every row of that operation to its exact earlier status. It is refused if any of those rows changed since. **Reopen** sets `next_action` and is not an undo. | 6a |
| TASKS-B03 | **Bands** come from one function, `band_of(finished, due_date, today, past_cutoff)`: completed or closed → none; no date → `nodate`; before today, or today at/after 18:00 (6:00 PM) → `overdue`; today before 18:00 → `today`; within the next 7 days → `week`; otherwise `later`. `today` and `18:00` are evaluated in the workspace timezone (`WORKSPACE_TIMEZONE`, default UTC). | 1 |
| TASKS-B04 | **Views.** `inbox`, `next`, `waiting`, `someday` (by status); `today` (due today or earlier, open); `overdue` (due before today, open); `upcoming` (due in the next 7 days); `completed` (completed in the last 90 days; filtered to one committee or one owner, every completion, so the count a committee or person shows is what its link opens); `trash`; `all` (open). Lists show top-level tasks only; counts exclude subtasks. | 2 |
| TASKS-B05 | **Facets.** Priority (`?priority=`), owner (`?owner=<person id>`, out of the assignable people: the tasks given to them, and the tasks that hold an open subtask of theirs) and a single due day (`?due=YYYY-MM-DD`) now. Committee (`?committee=<committee id>`, out of the active committees). Facets combine with AND, with each other and with the view and the search. A value that is not a priority, an id or a day is ignored. | 7 |
| TASKS-B06 | **Search** on title and description through `search_text`, case-folded and with Arabic letter forms normalised. The field is labelled "Search tasks". | 2 |
| TASKS-B07 | **Sort.** Default: band, then due date (none last), then priority (highest first), then newest, then id. Also: `due_date`, `priority`, `title`, `created_at`, `updated_at`, each ending in id. | 2 |
| TASKS-B08 | Tasks, Notes, Committees and People share one checklist surface, row spacing, title style and date pills. People keeps its rows as navigation links. **Subtasks** are created from the record as a checklist with a completion toggle, and can be renamed in place, reordered, made into tasks, and trashed with Undo. Subtasks trashed on their own are listed under the checklist with Restore. A line is dragged to a new place by its grip: it rides the pointer, the lines it passes slide out of its way, and nothing changes place in the page until it is dropped; an order changed any other way glides into place. Its menu holds "Move up", "Move down", "Make a task" and "Move to trash", so dragging is never the only way to reorder; on touch there is no grip, and the menu is the way. The heading shows the checklist's progress as a bar and a count, a line's ring is a size smaller than the task's own, and a new line is typed on the empty line that always ends the open ones (a dashed ring; it says "Add a subtask" only while the checklist is empty), where Enter adds it and keeps the caret. Open lines are all shown and are the ones that are reordered; of the completed lines the first shows under the open ones; the next appears only as a picture of itself, dissolving into the panel under the words "Show more", and the two are one button that opens the rest ("Show less" folds them again); one or two completed lines are simply shown; completed lines keep their slots in the saved order. What is done to a subtask is in its task's activity (EP-B49). A list row shows its checklist's progress. | 6b |
| TASKS-B09 | **Group** creates a parent over 2 or more selected top-level tasks in one transaction, keeping their order. The parent takes the committee the tasks share, and none when they differ. A task that has children or a parent, or is in the trash, is refused with an `ids` error, and the titles ride beside it as the flashed `refused`. The new parent is in the inbox and opens once it is made. | 6b |
| TASKS-B11 | **Trash.** Delete is a soft delete under one operation id. The trash view lists deleted top-level tasks. Restore is by operation id. Selected tasks can be trashed together under one operation, which one Undo restores; a bulk delete does not name revisions, because it loses nothing a reader wrote. | 3, 5 |
| TASKS-B12 | **Concurrency.** Every save and action carries `revision`. A stale one is refused and the reader is offered "Reload and reapply". | 3 |
| TASKS-B16 | **Counts** for every view ship with every list response, with the facets and search applied. | 2 |
| TASKS-B17 | **Sidebar count.** The Tasks entry in the sidebar shows, in red, the number of overdue top-level tasks the reader can see, read aloud as late; hidden at zero. | 6a |
| TASKS-B18 | **Default view.** A list opened without a view shows `today` when it has rows, otherwise `next`. The response names the view it chose. | 2 |
| TASKS-B19 | **Clearing the due date.** A set due date shows a × labelled "Clear date" that saves no date and returns focus to the field. | 3 |
| TASKS-B20 | **Comments.** Any signed-in member comments on a task that is not in the trash: `POST /comments { entity_type: "task", entity_id, body }` (the shared routes, EP-B53), plain text, required, at most 1,000 characters, trimmed. The record lists its comments newest first with each author's name, and says whether the member may comment (`can_comment`, from the policy) (EP-B53). A comment on a trashed task is refused. Comments are not audited: they are content, shown on the record itself. | 10 |
| TASKS-B21 | **Thumbs-up and pin.** A member who may comment gives a comment a thumbs-up once and takes it back (`POST` / `DELETE /comments/{comment}/like`), and pins or unpins it (`POST` / `DELETE /comments/{comment}/pin`). A record holds at most `COMMENTS_MAX_PINNED` pins (one unless set otherwise): pinning one more unpins the oldest pin, so with one the pin simply moves. The record lists pinned comments first, newest first within each group, and each comment's count of thumbs-up and whether the reader gave one. The record a comment sits on is read from the comment itself, and a trashed task refuses both. | 10 |
| TASKS-B22 | **Source note.** A task names at most one note, the one it came out of (NOTES-I05). It is set when the task is added in a note, or by attaching the task to a note, which needs the task to be open, top-level and from no note yet; anything else is refused (422). Detaching clears it. The card shows the note's title, and the record a link to the note; while the note is in the trash both read "Note in trash" and the link opens it there. Linking and unlinking are in the task's History. | 8 |
| TASKS-B23 | **Snooze.** An open top-level task can be snoozed until a future calendar day (`POST /tasks/{task}/snooze` with `{ until, revision }`), keeping its status and `due_date` untouched. While `snoozed_until > today` (in the workspace time zone) the task is hidden from active views, the Home tiles, the sidebar count and due/overdue reminders, and appears under **Snoozed** in the Archive section ordered soonest wake-up first. It wakes automatically once `snoozed_until <= today` or manually via `DELETE /tasks/{task}/snooze`. Completing a snoozed task clears its snooze. Snoozing and waking are audited as `task.snoozed` and `task.unsnoozed`. | Snooze |
| TASKS-B24 | **Close.** An open top-level task that is no longer needed can be closed from the record's menu (`POST /tasks/{task}/closure` with `{ revision }`), setting `status = closed`, `closed_at = now()`, and clearing any snooze. Closed tasks are read-only, kept permanently under **Closed** in Archive (newest closed first), excluded from active views, counts, Home tiles and reminders, and can be reopened to `next_action` via `DELETE /tasks/{task}/closure` (which also backs the 8-second Undo toast). | Close |

| TASKS-B10 | **Owner.** A task is given to one assignable person, or to nobody: `owner_id` on create and on a save, refused unless it names a live person with `is_assignable` (PEOPLE-I03). The list row and the record carry `owner { id, name, full_name, color_hue, initials, deleted }`, and the page carries `assignees`, the people the picker offers. Changing the owner is audited as `task.owner_changed`. A subtask is given to a person and a day the same way: the eye on an open checklist line opens a dialog with its owner and due date, "Make a task" and Move to trash, and the line then shows the due wording and the owner's mark. A person's task counts and assigned tasks include the subtasks given to them; in the person's record a subtask line names its task and opens that task's record. | People |

Deferred with their modules: source notes (B16 in the original), links (B14), AI breakdown (B13), Home summaries. Notifications are in [notifications.md](notifications.md).

## Routes

| Verb | Path | Handler | Slice |
|---|---|---|---|
| GET | `/tasks` | `tasks::index` (list, counts, filters, and `detail` when `?panel=` is set) | 1 |
| POST | `/tasks` | `tasks::store` (with `parent_id` it adds a subtask and goes back to the parent's record) | 1, 6b |
| PATCH | `/tasks/{task}` | `tasks::update` (with `revision`) | 3 |
| DELETE | `/tasks/{task}` | `tasks::destroy` (with `revision`, the operation id the reader's Undo will name, and an optional reason) | 3 |
| POST | `/tasks/{task}/restoration` | `task_restorations::store` (with `revision` and the operation id) | 3 |
| POST | `/tasks/deletions` | `task_deletions::store` (an operation id, an optional reason, and up to 200 task ids; trashes the live ones under that operation) | 5 |
| DELETE | `/tasks/deletions/{op}` | `task_deletions::destroy` (Undo: restores every task that operation removed) | 5 |
| POST | `/tasks/{task}/completion` | `task_completions::store` (with `revision`, the operation id the reader's Undo will name, and `force`). Open subtasks without `force` are refused with a `subtasks` error; their count rides beside it as the flashed `open_subtasks`. | 6a |
| DELETE | `/tasks/{task}/completion` | `task_completions::destroy` (Undo, with the operation id) | 6a |
| POST | `/tasks/{task}/reopening` | `task_reopenings::store` (with `revision`) | 6a |
| POST | `/tasks/{task}/closure` | `task_closures::store` (with `revision`; closes an open top-level task) | Close |
| DELETE | `/tasks/{task}/closure` | `task_closures::destroy` (with `revision`; reopens a closed task) | Close |
| POST | `/tasks/{task}/snooze` | `task_snoozes::store` (with `until` > today and `revision`) | Snooze |
| DELETE | `/tasks/{task}/snooze` | `task_snoozes::destroy` (with `revision`; wakes immediately) | Snooze |
| POST | `/tasks/{task}/promotion` | `task_promotions::store` (with `revision`; a subtask becomes a top-level task) | 6b |
| PUT | `/tasks/{task}/subtask-order` | `task_subtask_orders::update` (the ids of every live subtask, in the new order) | 6b |
| POST | `/tasks/groups` | `task_groups::store` (a title and 2 to 200 task ids; redirects to the new parent's record) | 6b |

Handlers only authorize, validate, call one function of `actions::tasks`, and return a page or a redirect.

## UI

- **Row:** a card. The title (struck through when completed); priority after it for urgent and high only; a muted single-line description excerpt when there is text; a facts line with the due wording (danger ink when late, accent when today), the status unless it is next action or completed, and subtask progress. The completion toggle is the row's leading control, outside the opening button; in the table it has a cell of its own, and while rows are being selected the checkbox takes its place.
- **List:** grouped by band under headings (Overdue in the danger ink, Today in the accent), except in Completed and Trash.
- **Record.** The heading pairs the editable title with Mark complete or Reopen task. Owner, deadline, status, priority, committee and description appear in that order in one shared property sheet. Completion uses a green action, checkmarks and progress bar. Completed titles retain their strikethrough. The checklist shows progress and keeps the add field focused after Enter. Trashed and closed tasks are read-only.
- **TASKS-B04** All task views use cards, including visits from old table links or saved preferences. Sorting remains available in the toolbar or mobile filters. The optional description fits one line below the title, with an ellipsis at roughly 60 characters or sooner on narrow screens. Committee and source note follow the excerpt. Progress, status, high or urgent priority, snooze and owner share a wrapping row with the deadline. Overdue and Today headings have a divider after the count. On wide cards the deadline sits at the trailing edge. Cards with subtasks group status and priority above the deadline and owner. Progress sits at the trailing edge of the status row, left in Arabic and right in English, including on narrow screens. Narrow cards put the facts below the title with the owner last.
- **Create:** the same fields, every control ready.

## Acceptance criteria

- TASKS-A01 A task created with only a title appears in Inbox and All, with counts updated. (en, ar)
- TASKS-A02 A task due today is under Today; after local midnight it is under Overdue within 60 seconds.
- TASKS-A03 Completing a parent with open subtasks is refused with the count; confirming completes all. (en, ar)
- TASKS-A04 Deleting a parent moves it and its subtasks to Trash; restoring brings back exactly those.
- TASKS-A05 Grouping three top-level tasks produces one parent with three ordered subtasks.
- TASKS-A09 Two people editing the same task: the second save gets a conflict and can reapply.

## Tests

- `tests/suite/tasks.rs` (HTTP): guest is redirected; invalid input names the field; each happy path asserts the response and the database.
- `tests/suite/task_views.rs`: each view's rows equal its count; the 90-day reach of Completed; the default view; the default order with missing dates and each chosen sort; Arabic and case-folded search with its counts; twenty rows a page; facets narrow the rows and every count together and leave the sidebar count alone.
- `tests/suite/task_bands.rs`: band boundaries around midnight in two timezones; search-text folding.
- `tests/suite/task_editing.rs`: a save writes only the fields it carries; null clears a field; a stale revision is a conflict; completing is refused, and so is a save over a completed task; delete, the trash and the audit log; restore by operation id and its refusals.
- `tests/suite/task_deletions.rs`: a bulk delete trashes the chosen tasks under one operation and audits each; Undo restores exactly those and leaves an earlier deletion in the trash.
- `tests/suite/task_completions.rs`: completing sets the status and the time; a completed or stale task is a conflict; open subtasks refuse until forced; Undo restores each row's status, is a replay the second time, and is refused once a row changed; reopen lands on next action; every page carries the overdue count (TASKS-B17).
- `tests/suite/task_subtasks.rs`: a subtask joins the end of its parent's checklist and stays out of the list and its counts; a second level is refused by the service and by the trigger; deleting a parent takes its live subtasks and restore brings back exactly those, for one task and for a bulk delete; a subtask restored alone goes to the end and never under a trashed parent; promotion; a reorder rewrites every position or none; grouping keeps the given order and refuses a parent or a subtask.
- `tests/suite/task_owner.rs`: giving a task and taking it back; only a live assignable person; the owner facet; an owner in the trash stays.
- `tests/suite/comments.rs`: the shared comment routes, for a task and for a person.
- `tests/suite/task_queries.rs`: the list page runs the same number of queries however many rows and subtasks it shows, and no more than eight. The view counts are one query; checklist progress is two counts for the whole page.
- JS: the row and its checklist progress, the band headings, the record's fields, the completion toast, the checklist's writes, the group dialog.

## Audit items

- `band_of` has one definition, used by grouping, counts and the record.
- View conditions and counts come from one definition.
- No raw SQL statements outside migrations; `db::raw!` expressions carry bound parameters only.

## Out of scope

Recurring tasks, attachments, time tracking. Editing a comment, replies, and reactions other than the thumbs-up.
