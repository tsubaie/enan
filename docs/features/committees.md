# Feature: Committees

**Status:** in progress. Delivered in one pull request: COMM-I01, COMM-I02, COMM-I03, COMM-B01, COMM-B02, COMM-B03 (tasks, notes and activity; meetings and links wait for their modules), COMM-B04 (archive, delete, restore, and the reorder endpoint with the manual order), COMM-B05, with the committee on tasks and notes (picker, facet, card and column). A requirement is done only when its named test exists and passes. What waits for other modules is under [Out of scope](#out-of-scope).
**Owner:** `src/actions/committees.rs`, `src/models/committee.rs`, `resources/js/pages/committees`
**Source:** ported from the original Enan app's `docs/features/committees.md`. Requirement ids are kept. The list and record behaviour is in [entity-pages.md](entity-pages.md).

## Purpose

Boards, councils and committees are standing bodies that generate notes and actions. Each has one page with its open work and its history.

## Vocabulary

| Field | Values |
|---|---|
| scope | `internal` (default), `external` |
| status | `active` (default), `archived` |
| view | `active` (default), `all`, `overdue`, `today`, `open`, `completed`, `archived`, `trash` |
| sort | the module's own (name), `name`, `status`, `open_tasks`, `manual` |
| member role | `chair`, `vice_chair`, `secretary`, `member` (default), `observer` |
| decision status | `pending_implementation` (default), `implemented`, `deferred`, `superseded` |

## Data model

Table `committees` (migration `2026_12_06_000002_create_committees_table`):

| Column | Type | Notes |
|---|---|---|
| `id` | uuid | primary key |
| `revision` | integer | starts at 1; every write adds one (ADR 0095) |
| `name` | string(500) | required |
| `description` | text, nullable | plain text for now, as a task's is |
| `ownership` | string(500), nullable | who the committee belongs to |
| `scope` | string | check: `internal`, `external` |
| `status` | string | check: `active`, `archived` |
| `sort_order` | integer | the manual order; a new committee goes last |
| `search_text` | text | the folded name, a line break, then the folded description and ownership |
| `created_by`, `updated_by` | uuid, nullable | users |
| `deleted_op_id`, `deleted_at` | | the trash |

Indexes: `(status, deleted_at)`; unique on `lower(name)` where `deleted_at` is null.

`tasks.committee_id` and `notes.committee_id` are nullable foreign keys to `committees`, each indexed.

Table `committee_members` (migrations `2026_12_08_000002_create_committee_members_table`, `2026_12_08_000003_committee_members_free_text`):

| Column | Type | Notes |
|---|---|---|
| `id` | uuid | primary key |
| `revision` | integer | starts at 1; every write adds one |
| `committee_id` | uuid | foreign key to `committees`, cascade on delete |
| `name` | string(500) | required free-text member name |
| `role` | string | check: `chair`, `vice_chair`, `secretary`, `member`, `observer` |
| `sort_order` | integer | default 0 |
| `created_by`, `updated_by` | uuid, nullable | users |
| `deleted_op_id`, `deleted_at` | | soft delete and committee trash preservation |

Indexes: unique on `(committee_id, lower(name))` where `deleted_at` is null; partial index on `committee_id` where `deleted_at` is null.

Table `committee_decisions` (migration `2026_12_08_000004_create_committee_decisions_table`):

| Column | Type | Notes |
|---|---|---|
| `id` | uuid | primary key |
| `revision` | integer | starts at 1; every write adds one |
| `committee_id` | uuid | foreign key to `committees`, cascade on delete |
| `reference_code` | string(64) | unique per committee (case-insensitive), auto-suggested as `RES-YYYY-NN` |
| `title` | string(500) | required decision statement |
| `rationale` | text, nullable | optional conditions or context |
| `decision_date` | date | defaults to workspace today |
| `status` | string | check: `pending_implementation`, `implemented`, `deferred`, `superseded` |
| `source_note_id` | uuid, nullable | optional foreign key to `notes`, null on delete |
| `search_text` | text | normalized reference code, title and rationale (indexed for global search) |
| `created_by`, `updated_by` | uuid, nullable | users |
| `deleted_op_id`, `deleted_at` | | soft delete and committee trash preservation |

`tasks.decision_id` is a nullable foreign key to `committee_decisions` (`ON DELETE SET NULL`), indexed where `deleted_at` is null.

## Invariants

| Id | Rule |
|---|---|
| COMM-I01 | A name is unique among committees not in the trash, whatever its case (as PostgreSQL's `lower()` folds it, accented letters included; Arabic has no case). A create, a rename or a restore that would break this is refused as an error on `name` (`duplicate`). The check and the write share a transaction; the unique index is the backstop. |
| COMM-I02 | Archiving writes to the committee alone: its tasks and notes keep their committee, their revision and everything else. |
| COMM-I03 | The trash keeps `committee_id` on tasks and notes, which go on naming the committee with "(Trash)" after its name; soft-deleting a committee soft-deletes its live `committee_members` and `committee_decisions` under the same `deleted_op_id`, and a restore puts everything back. |
| COMM-I04 | Member names are unique per committee (case-insensitive) among active seats (`committee_members_name_unique_idx`). Adding or renaming to an existing member name is refused as an error on `name` (`duplicate`). |
| COMM-I05 | Decision reference codes are unique per committee (case-insensitive) among live decisions (`committee_decisions_ref_unique_idx`). Duplicate codes are refused as an error on `reference_code` (`duplicate`). |

## Behaviours

| Id | Behaviour |
|---|---|
| COMM-B01 | **Create.** A name is required; the scope defaults to internal and the status to active; ownership and a description may be given. The record opens as soon as the committee exists. |
| COMM-B02 | **List.** Uniform cards built from the shared card pieces: the name with the chair, member count or ownership below it. Descriptions stay in the record. Progress sits at the far left in Arabic and far right in English. The remaining facts appear at the trailing end, on a wide card in two lines (what needs attention, the archived chip and task progress beside the name; the last note beside the chair), late tasks in danger ink, tasks due today in accent ink, completed of total tasks as a short progress bar (`CardProgress`, green once all are done, with "<done> of <total> tasks completed" on hover; or "No open tasks" when there are no tasks), an "Archived" chip when it applies, and "Last note: <date>", worded as a note's date is (today, yesterday, "n days ago" up to five days back, else the date). No status dot and no scope chip: the view and the internal/external group heading say both. Internal committees are listed before external ones in every order. Views and sorts as in the vocabulary; the views `overdue`, `today`, `open` and `completed` hold the live committees with at least one such task. Facet: scope. Search reads the name, the description and the ownership. |
| COMM-B03 | **Record.** The name is the editable heading; scope, status and ownership are its properties; then the description. Each saves on its own, with the revision; History names what each save changed. Under them the linked work switches with a capsule segmented control: **Tasks** (the committee's open top-level tasks under their due-date bands, as the Tasks list shows them, without the committee's own name; beside them a link to those open tasks and, when it has any, a link to its completed ones in the Tasks list's Completed view. The original showed completed tasks in the record behind a switch: here they open in the Tasks list, as a person's do), **Notes** (its notes that are not archived, newest first) and **Activity** (what was done to the committee and to the tasks and notes that name it, newest first, each as "<kind> · <action>" with its time, the latest 50). A task or a note opens in its own module; "New task" and "New note" start one there with the committee already chosen. A committee that is archived or in the trash takes no new work: it is not offered by the pickers, a create or a move into it is refused as an error on `committee_id` (`archived` on a move; a create answers as for a committee that does not exist), and the tabs offer no "New". The work it already holds stays editable and keeps naming it. |
| COMM-B04 | **Archive, unarchive, delete, restore, reorder.** Archiving and unarchiving are a save of the status, audited as `committee.archived` and `committee.unarchived`. Delete moves the committee to the trash from the record's menu and is undone from its toast (EP-B36, EP-B37). `PUT /committees/order` takes the ids in their new order: the committees named take the places they held, so the ones left out (archived, filtered out) never move; an order that repeats an id or names a committee in the trash is refused. |
| COMM-B05 | **Stats.** A card's four figures (open, completed, overdue, due today) count the committee's live top-level tasks, and its last note date is the latest of its live notes; the list computes them with the rows, not a query a row. Due today is the workspace's today. |
| COMM-B07 | **Freshness.** Tasks and notes are saved from their own pages, and every page is rendered from the database, so a card's counts are current whenever the Committees page is shown. |
| COMM-B08 | **Structured Roster.** The add-member form keeps the entered name and role when a duplicate is refused. A committee's record shows its Leadership summary (Chair and Secretary) and Members section (`CommitteeMembers`) where editors add free-text member names with roles (`chair`, `vice_chair`, `secretary`, `member`, `observer`), change roles inline, and remove seats. List rows and the Ownership table column summarize the Chair and member count when a roster exists, falling back to `ownership` otherwise. |
| COMM-B09 | **Decision Log.** A duplicate reference leaves the decision form open with its fields intact. A successful follow-up task submission clears the title and closes its form. A committee's record shows a Decisions section (`CommitteeDecisions`) ordered by `decision_date` descending, filterable by status, with auto-suggested `RES-YYYY-NN` reference codes, optional rationale and source note, inline status updates, 1-click follow-up task creation (`tasks.decision_id`) with completion progress, and global `⌘K` search integration. |

## Routes

| Verb | Path | Handler |
|---|---|---|
| GET | `/committees` (`view, q, scope, sort, panel`) | `committees::index` |
| POST | `/committees` | `committees::store` |
| PATCH | `/committees/{committee}` | `committees::update` |
| DELETE | `/committees/{committee}` | `committees::destroy` |
| POST | `/committees/{committee}/restoration` | `committee_restorations::store` |
| PUT | `/committees/order` | `committee_orders::update` |
| POST | `/committees/{committee}/members` | `committee_members::store` |
| PATCH | `/committees/{committee}/members/{member}` | `committee_members::update` |
| DELETE | `/committees/{committee}/members/{member}` | `committee_members::destroy` |
| POST | `/committees/{committee}/decisions` | `committee_decisions::store` |
| PATCH | `/committees/{committee}/decisions/{decision}` | `committee_decisions::update` |
| DELETE | `/committees/{committee}/decisions/{decision}` | `committee_decisions::destroy` |
| POST | `/committees/{committee}/decisions/{decision}/tasks` | `committee_decision_tasks::store` |

`/tasks` and `/notes` take `committee=<id>` as a facet, and their create and save take `committee_id`. The facet offers the active committees, and the one the list is narrowed to when that one is archived or in the trash, named as such.

## UI

- The page is the shared entity page (`EntityPage`): the views rail, search, the scope facet, sort, cards, and the record panel.
- `CommitteeRow` is the card; `CommitteeDetail` the record; `CreateCommittee` the create form, which is the record before it exists.
- `CommitteeSelect` (in `pages/committees/CommitteePicker.tsx`) is the picker Tasks and Notes use, in their records and create forms: "No committee", then the active committees by name, and the record's own committee when it can no longer be chosen. `CommitteeChip` is the committee's name as a link, in the Tasks and Notes tables.
- The Tasks and Notes tabs reuse `TaskRow` and `NoteRow`; there is no second row implementation.

## Differences from the original

- **Linked work opens in its own module.** The original opens a committee's task or note, and their create forms, in a dialog over the committee. Here a row is a link to the record on the Tasks or Notes page, and "New task" / "New note" start the record there with the committee chosen. The port's record panel is driven by the page's address (ADR 0086), one panel a page, and People already lists a person's tasks and notes this way. The tabs show the first 20 rows and a link to the full list narrowed to the committee, where the other views (completed, archived) are.
- **Activity shows the latest 50 entries** and does not page by cursor. The making of the committee and of each task and note is read from the record itself, since making a record writes no audit entry in the port.
- **The description is plain text**, as a task's description is in the port; the original uses the Markdown field for both.
- **Properties sit on the strip** every record in the port leads with, not on rows.
- **No separate archive endpoints.** The original has `POST /committees/:id/archive` and `unarchive` beside the status in the patch; its screens only use the patch, and so does the port.
- **Reorder names ids only**, without a revision for each: an order loses nothing a reader wrote.
- **Choosing a sort drops the group headings**, as on every list in the port (EP-B14); the rows still list internal before external.
- **The create form is the record before it exists** (name as the heading, the properties strip, the description), as every create form in the port is; the original's is a form of five labelled fields.
- **Delete is in the record's menu**, as on every record in the port; the original has it in the record's footer.
- **The Tasks tab has no view picker.** The original's tab has a select (all, open, completed) and an Add button; here the tab lists the open tasks, and the link under them opens the Tasks page narrowed to the committee, where every view is.
- **A task made from a note** (NOTES-B09) starts with no committee, as in the original.
- `description` and `ownership` are null when empty, where the original stores an empty string.

## Acceptance criteria

- COMM-A01 A task made with a committee shows it in Tasks, on the card and in the record; the Tasks list narrowed to the committee holds it.
- COMM-A02 A task moves to another committee, and out of any, with one save each.
- COMM-A03 Archiving hides the committee from Active and leaves its tasks as they were.
- COMM-A04 A duplicate name is an error on the name field, on create and on rename.
- COMM-A05 Activity lists the making of a task and the archiving of the committee.

## Tests

- `tests/suite/committees.rs`: every endpoint as a guest, with invalid input, and working, with the database state: create, the name rule, the list with its views, scope, search and sorts, the stats, saving, archiving, the trash and restore, reorder, activity.
- `tests/suite/committee_members.rs`: structured roster add/update/remove, duplicate prevention, term validation, access control, list/detail summaries, person seats view, and soft-delete/restore preservation.
- `tests/suite/committee_work.rs`: the committee on tasks and notes: create, move, clear, the facet, and what an archived or trashed committee refuses and keeps.
- `resources/js/pages/committees/*.test.tsx`: the card, the create form, the record's tabs.

## Out of scope

Waiting for the module or the capability each needs:

- **Meetings:** the Meetings tab, the next-meeting sort.
- **Links:** the Linked section and the `linkedTo` facet.
- **Home:** the "Committees with open work" section (COMM-B06); the port's Home page has no sections yet.
- **Global search:** the committees provider.
- **Drag and keyboard reorder controls:** the original has the endpoint and the manual order without controls too.
- **The trash purge** (ADMIN-B48) and its rule that a committee still named by work is never purged.
- **Comments** on a committee: the original has none.
