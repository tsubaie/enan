# Feature: People

**Status:** in progress. Delivered in one pull request: PEOPLE-I01, PEOPLE-I03, PEOPLE-I05, PEOPLE-B01, PEOPLE-B02, PEOPLE-B03 (assigned tasks, and the notes that mention the person), PEOPLE-B07, PEOPLE-B10, PEOPLE-B11, PEOPLE-B12, PEOPLE-B14, PEOPLE-B15, with TASKS-B10 and the owner facet of TASKS-B05. A requirement is done only when its named test exists and passes. What waits for other modules is under [Out of scope](#out-of-scope).
**Owner:** `src/actions/people.rs`, `src/models/person.rs`, `resources/js/pages/people`
**Source:** ported from the original Enan app's `docs/features/people.md`. Requirement ids are kept; PEOPLE-B14 and PEOPLE-B15 are new here. The list and record behaviour is in [entity-pages.md](entity-pages.md).

## Purpose

People are the single identity for humans in the workspace: task owners now, and later meeting attendees, requesters, subjects of notes, and the principal. Not a CRM.

## Vocabulary

| Field | Values |
|---|---|
| kind | `internal`, `external` (default) |
| view | `all` (default), `assignable`, `internal`, `external`, `trash` |

## Data model

Table `people` (migration `2026_12_06_000001_create_people_table`):

| Column | Type | Notes |
|---|---|---|
| `id` | uuid | primary key |
| `revision` | integer | starts at 1, rises with every write (ADR 0095) |
| `full_name` | string(500) | required |
| `display_name`, `honorific`, `organization`, `role_title`, `email`, `phone` | string(500) | nullable |
| `kind` | string | `internal` or `external`, checked |
| `notes` | text | nullable, plain text |
| `tags` | jsonb | an array of at most five names, default `[]` |
| `is_assignable` | boolean | default false |
| `color_hue` | integer | nullable, 0 to 359 |
| `initials` | string | at most two letters, nullable |
| `search_text` | text | the folded name on the first line, then display name, organization, role title and email |
| `created_by`, `updated_by` | uuid | users, null on delete |
| `deleted_at`, `deleted_op_id` | | soft delete and the operation that did it |

Indexes: `(deleted_at, kind)`, `(lower(full_name), id)`, the directory's order, and a trigram index on `search_text` for search.

Table `tasks` has `owner_id`, a nullable foreign key to `people` that is set to null if the person's row is ever removed.

Invariants:

| Id | Rule | Enforced by |
|---|---|---|
| PEOPLE-I01 | `full_name` is required. A name that a live person already has, compared as search folds it (case, hamza forms, diacritics and the spaces around it), is refused with the error `duplicate` on `full_name` until the request carries `confirm_duplicate`. The check and the insert share one transaction. | `actions::people::create` |
| PEOPLE-I03 | Only a live person with `is_assignable` can be given a task. A task already owned keeps its owner when the flag is switched off. | `exists(Person::id, filter = Person::assignable())` on `NewTask` and `EditTask` |
| PEOPLE-I05 | Deleting a person leaves `tasks.owner_id` alone: the task shows "name (in trash)" until the person is restored or the task is given to someone else. | `actions::people::delete`, `Owner.deleted` |

## Behaviours

| Id | Requirement |
|---|---|
| PEOPLE-B01 | **Create.** A name; kind, `external` unless chosen; whether tasks can be given to them. Notes can be written at once. The record opens as soon as the person exists, and every other field is typed there. |
| PEOPLE-B02 | **List.** Cards ordered by name without case. Each row carries `open_tasks` and `late_tasks`: the live tasks and subtasks the person owns that are not completed, and how many of those were due before the workspace's today, counted in the list's own query. Views `all`, `assignable`, `internal`, `external`, `trash`, each with its count. Facets: one tag (`?tag=`), one organization (`?organization=`); they narrow the rows and the counts. Search (`?q=`) reads name, display name, organization, role title and email, folded as task search is (TASKS-B06). Each row also carries `note_count`, the live notes that mention the person (NOTES-B15), shown on the card when there are any. A wide card shows its facts in two lines at its end: open and late tasks with the kind beside the name, then the note count and tags; a narrow card keeps one wrapping row with the kind last. |
| PEOPLE-B03 | **Record.** The name as the heading beside the initials; the properties as two strips of four facts, the same strip a task's record leads with (organization, role, kind, assignment; then display name, honorific, email, phone); the tags under them; notes; for administrators, a Workspace access section showing the linked account status (with a link to Admin → Users) or a **Grant access** action (`POST /people/{person}/user`) when the live person has no account yet (ADMIN-B06); the first five open tasks the person owns, the most pressing first, each opening its task, with a link to the task list filtered to this owner and, when they have any, a link to their completed tasks in its Completed view (the section shows for a person with only completed tasks too); comments; the shared footer with History. Under the assigned tasks, a Notes section lists the latest five notes that mention the person and links to all of them (NOTES-B15). |
| PEOPLE-B07 | **Delete.** Runs on the press through the shared behaviour (EP-B36): the panel closes and a toast reads "Person moved to trash" with Undo, which restores by the deletion's operation id. Several people are trashed together from the list under one operation (EP-B21). |
| PEOPLE-B10 | **Tags.** The record edits tags with the shared tag field: chips with the remove button inside, an input whose list offers the tags in use on live people (most used first) without the ones already on the person, an "Add" row for a new name, at most five tags of at most 50 characters. At five the input gives its place (the keyboard moves to the last tag's remove button), on the same row, to a mark in the accent colour reading "5 of 5 tags"; removing a tag brings the input back. The server trims them and keeps the first spelling of a tag sent twice in different case. |
| PEOPLE-B11 | **Kind.** Chosen with a segmented control, both values in view, in the record and in the create form. In the record the other value saves on the press. Choosing `internal`, in the form or in the record, also ticks the assignment box, which can then be cleared; choosing `external` leaves the box as it is. |
| PEOPLE-B12 | **Editing.** The name is the heading and is edited in place; an empty name shows "Enter a name before leaving this field." and is not saved. Every other field saves on its own when left, carrying only itself and the revision; an empty value clears the field; an address that is not an email is refused under its field; a stale revision is a conflict the reader can reapply (EP-B12). |
| PEOPLE-B15 | **Mark.** A person's initials mark has a colour of its own: one of twelve hues, worked out from the name until someone chooses. In the record the mark is a button that opens a field for its letters (at most two; left empty they are the name's own again) and the twelve hues; leaving the field saves `initials`, a press on a hue saves `color_hue`, and the list, the table and the record take it. A task shows its owner's mark, in that colour, beside the owner's name on its card and in the table. A person in the trash keeps their colour and cannot change it. |
| PEOPLE-B14 | **Comments.** A person who is not in the trash takes comments, a thumbs-up and a pin exactly as a task does (TASKS-B20, TASKS-B21, EP-B53). |

## Routes

| Verb | Path | Handler |
|---|---|---|
| GET | `/people` | `people::index` (list, counts, filters, the tags and organizations in use, and `detail` when `?panel=` is set) |
| POST | `/people` | `people::store` (redirects to the new person's record) |
| PATCH | `/people/{person}` | `people::update` (with `revision`) |
| DELETE | `/people/{person}` | `people::destroy` (with `revision` and the operation id the reader's Undo will name) |
| POST | `/people/{person}/restoration` | `person_restorations::store` (with `revision` and the operation id) |
| POST | `/people/deletions` | `person_deletions::store` (an operation id and up to 200 ids) |
| DELETE | `/people/deletions/{op}` | `person_deletions::destroy` (Undo) |

Comments use the shared routes in [entity-pages.md](entity-pages.md) (EP-B53) with `entity_type` `person`.

## UI

- **Row:** the initials circle (the first letter of the first two words, PEOPLE-A06), the name, the role title as a muted fact under the name (free-text notes stay in the record), then the open tasks ("No open tasks" when none) and the late ones in the danger ink. The first two tags (from 640 px) and the kind close the card as chips.
- **Order:** the directory has one order, by name, so the list offers no sort control.
- **Table:** name with initials, organization, role, kind, open tasks.
- **Record:** as PEOPLE-B03. An empty property shows a faint "Add…". An address and a phone number run left to right in either language.
- **Create:** the name, the kind, the assignment box. A name already in the directory says so under the field with a "Create another person" button beside it; there is no dialog.
- **Task owner:** on a task's record and create form the owner is the fourth fact of the strip, a dropdown of assignable people led by "Unassigned". On a card and in the table the owner is their name, not initials alone.

## Differences from the original

- A duplicate name is confirmed in the form, not in a dialog.
- The create form asks for three things, not eleven.
- A task card names its owner in words. The original's initials-only avatar, and the popover that reveals the name behind it (PEOPLE-B09), are not ported.
- People take comments (PEOPLE-B14); the original's do not.
- No JSON API: the page receives its data as Inertia props.

## Acceptance criteria

- PEOPLE-A01 Creating an assignable person makes them selectable as a task owner; assigning them shows the task in their record. (en, ar)
- PEOPLE-A05 Creating a person with an existing name asks for confirmation and does not create a duplicate until confirmed. (en, ar)
- PEOPLE-A06 Arabic names render correct initials. (ar)

## Tests

- `tests/suite/people.rs`: guest is redirected; the directory's order; the workload counts on a card and in the record; create with its defaults, its choices and its refusals; a duplicate name and its confirmation.
- `tests/suite/people_views.rs`: each view's rows equal its count; search in both scripts; tag and organization facets on rows and counts; the tags and organizations the page names.
- `tests/suite/person_editing.rs`: guest is redirected; a save writes only what it carries; an empty name, a bad address and a stale revision are refused; tags keep their first spelling and stop at five; delete, restore by operation, and what each audits; bulk delete and its Undo.
- `tests/suite/task_owner.rs`: a task is given and taken back, with its audit entries; only a live assignable person can be given one; the owner facet; a trashed owner stays on the task.
- `tests/suite/comments.rs`: comments, thumbs-up and pin on a task and on a person through the shared routes; a kind that takes no comments, or a record that does not exist, is a 404.
- JS: initials in both scripts, the tag field, the create form and its duplicate path, the person card.

## Audit items

- The view conditions and the counts come from one definition (`in_view`).
- One raw statement, the tag list, because the query builder cannot read from `jsonb_array_elements_text`. It carries no input. Everything else is the query builder with bound `db::raw!` expressions.
- A save is audited by what it changed, one action a field (`person.name_changed`, `person.kind_changed`, `person.tags_changed`, `person.mark_changed` and so on), so History names the edit; a save that changed nothing writes no entry.
- The audit log is written only through `actions::audit::record`, inside the transaction of the change (ADR 0096).

## Out of scope

Waiting for the module or the capability each needs:

- **Roles on users:** linking a person to a member (`user_id`, PEOPLE-I02), login by address (PEOPLE-B13), merge and unmerge (PEOPLE-B04).
- **Notes and meetings:** the notes count on a card, the Notes and Meetings sections of the record, the next meeting date and its sort.
- **Links:** the Context section.
- **Workspace settings:** the principal and its protection (PEOPLE-I04).
- **Global search:** the people provider.
- **A markdown field:** a person's notes stay plain text. The Markdown field now exists (`components/markdown`, NOTES-B07) and is used by a note's content only.
- A search box in the owner picker once more than ten people are assignable.
