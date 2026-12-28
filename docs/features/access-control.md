# Feature: Access Control

**Status:** delivered. Delivered: ACCESS-I01..I08, ACCESS-B01..B12. A requirement is done only when its named test exists and passes.
**Owner:** `src/models/{user,task,kpi,note,committee,person}.rs`, `src/actions/{tasks,kpis,notes,committees,people,search,home,users}.rs`, `src/http/handlers/`, `resources/js/pages/`

## Purpose

Keep private workspace records isolated by ownership for regular members while letting administrators and explicitly trusted full-workspace staff coordinate across the entire organization. Every member can still collaborate on items assigned to them or notes that mention them, without leaking unrelated metadata or showing editable controls for actions the server will refuse.

## Data model

One column added to `users` (`database/migrations/2026_12_07_000004_add_access_scope_to_users.rs`):

| Column | Type | Default | Values |
|---|---|---|---|
| `users.access_scope` | `TEXT NOT NULL` | `'own'` | `'own'`, `'all'` |

- `Role::Admin` always has full workspace visibility (`User::sees_all() == true`) regardless of `access_scope`.
- `Role::Member` with `access_scope = 'all'` has full workspace visibility (`User::sees_all() == true`), except `/admin/*` (admin-only) and KPI targets on KPIs owned by someone else.
- `Role::Member` with `access_scope = 'own'` receives a `ViewerScope { user_id, person_id }` (resolved via `User::viewer_scope()`) that scopes every read query and policy check.

## Permission matrix (`own`-scoped member)

| Module | Unrelated record | Assigned / Mentioned / Linked | Created by member |
|---|---|---|---|
| **Tasks** | Hidden (`404`) | **Assigned owner (`owner_id`):** View, complete/reopen, add/reorder subtasks, comment. Definition read-only, no delete (`403`).<br>**Subtask-only parent:** Title + own subtasks only; all parent metadata redacted (`subtask_only: true`), no comments, no parent complete (`403`), excluded from counts/facets/Home/People/Search. | Full CRUD, complete/reopen, subtasks, delete/restore |
| **KPIs** | Hidden (`404`) | **Assigned owner (`owner_id`):** View, log/edit/delete readings, comment. Definition & targets read-only, no delete (`403`). | Full CRUD, readings, set targets, delete/restore (auto-assigns `owner_id` to linked person when unset) |
| **Notes** | Hidden (`404`) | **Mentioned participant (`note_person`):** View, export (PDF/DOCX), edit markdown `content` & toggle checklist items only. Metadata (`title`, `type`, `date`, `committee`, `tags`), archive, task linking, and delete forbidden (`403`). | Full CRUD, archive, tag, link tasks, export, delete/restore |
| **Committees** | Hidden (`404`) | **Visible if member created it or has a directly visible task or visible note in it:** Read-only view (counts, `last_note_date`, tasks, decisions with redacted hidden source notes, and notes filtered to visible items). Create/update/delete/reorder forbidden (`403`). | Read-only (`403` on create/update/delete) |
| **People** | Directory readable | Read-only directory (for `@mentions` and task/KPI assignment). Card counts and `PersonDetail` tasks/notes filtered to directly visible items. Create/update/delete/restore forbidden (`403`). | Read-only (`403` on create/update/delete) |

*Note on KPI targets:* Even for `all`-scoped members, `KpiPolicy::set_targets` allows only the KPI creator or an administrator to set targets on an owned KPI.

## Invariants

- **ACCESS-I01** **Fail-closed existence hiding (404 over 403).** Any record a member is not allowed to view returns `404 Not Found` (`Access::deny_as_not_found()`) on direct read, update, delete, restore, export, comment, and sub-resource routes — never `403`, so members cannot probe record IDs. The check runs before the request body is validated (`authorize(XPolicy::view, route(..))` on the input), so a malformed body cannot reveal a hidden record through validation errors.
- **ACCESS-I02** **Least-privilege default.** Newly created regular members default to `access_scope = 'own'`. Administrators always satisfy `User::sees_all()`.
- **ACCESS-I03** **Every query surface honors scope.** Lists, view counts, facet counts, sidebar `nav.tasks`, Home dashboard, global search (`/search`), note tags, picker choices (`committees`, `attachable_tasks`), and cross-entity embedded lists (`PersonDetail`, `CommitteeDetail`, `NoteDetail.tasks`, `TaskDetail.source_note`) all filter by the viewer's scope. A note’s open and done task counts include only directly visible tasks, including on committee pages.
- **ACCESS-I04** **Subtask-only parent redaction.** When a member only owns a subtask under another user's parent task, parent metadata (`description`, `priority`, `due_date`, `owner`, `committee`, `source_note`, `status`, comments, activity, and other siblings) never appears in rows, detail, counts, facets, Home, People, or Search.
- **ACCESS-I05** **No foreign-ID privilege escalation.** Creating or updating a task or note cannot reference a hidden `committee_id` (`404`) or a `source_note_id` the caller cannot update (`404`/`403`).
- **ACCESS-I06** **Bulk operations never cross ownership boundaries.** Bulk task delete/restore, task grouping, bulk note delete/restore, bulk note archive, and bulk note tag only affect records the caller created (for `own`-scoped members), through `Task::editable_to` / `Note::editable_to`, the query form of the policies' creator rule and never touch other users' rows or subtasks, even if a client reuses an `op` UUID.
- **ACCESS-I07** **Server policy drives UI editability.** Detail payloads include policy-derived flags (`can_edit`, `can_delete`, `can_set_targets`, per-subtask `can_edit`/`can_delete`). Every flag comes from the policy through `can` (subtask flags from `Task::editable_by`, the rule `TaskPolicy` uses), and the shared `user.can_administer` comes from `UserPolicy::view_any`, never from the role or the scope. The frontend renders locked `<fieldset>` / read-only headings and hides Delete, Archive, target editing, and subtask edit controls whenever the server policy denies them.
- **ACCESS-I08** **Account without a linked Person.** An `own`-scoped member with no linked `Person` row still sees items they created (`created_by == user.id`) and sees zero assigned/mentioned items across every module without errors.

## Behaviours

- **ACCESS-B01** **Scope management.** Administrators choose `access_scope` (`own` default, or `all`) when creating a member (`/admin/users`), granting workspace access from `PersonDetail` (`/people/{person}/user`), or editing a member (`PATCH /admin/users/{user}`). Regular members cannot access `/admin/*` or change their own scope.
- **ACCESS-B02** **Tasks — created, assigned, and hidden.** Creators have full CRUD (`can_edit: true`, `can_delete: true`). Assigned owners can view, complete/reopen, manage subtasks, and comment, but get `403` on definition update or delete (`can_edit: false`, `can_delete: false`). Hidden tasks return `404` across all task endpoints.
- **ACCESS-B03** **Tasks — subtask-only parent visibility.** A member assigned only a subtask sees the parent in `All` view with `subtask_only: true`, title and own subtasks only, `can_comment: false`, excluded from Overdue/Today/Upcoming/Next/Waiting/Inbox/Completed/Trash counts and metadata facets, cannot complete the parent (`403`), can complete their own subtask, and cannot rename/promote/delete subtasks created by others (`can_edit: false`, `can_delete: false`).
- **ACCESS-B04** **Tasks — private source note redaction.** Task lists, Home, committee tasks and task details return `source_note: null` when the viewer cannot view the linked note.
- **ACCESS-B05** **KPIs — visibility, auto-ownership, and target lock.** The category picker includes only categories of visible, live KPIs. `own`-scoped members see only KPIs they created or own; creating a KPI auto-assigns `owner_id` to their linked person when left empty. Assigned non-creator owners can log/edit/delete readings and comment, while definition and targets are read-only (`403` on update/targets/delete, `can_edit: false`, `can_set_targets: false`, `can_delete: false`). Only the KPI creator or an administrator can set targets on an owned KPI. Reordering KPIs requires `sees_all()`.
- **ACCESS-B06** **Notes — content-only editing for participants.** Mentioned participants can view, export, edit markdown `content` only, and toggle checklist items (`NotePolicy::update_content`), while title, type, date, committee, tags, archive/unarchive, task attach/detach, and delete require `NotePolicy::update`/`delete` (creator-only, `403`, `can_edit: false`, `can_delete: false`). Unrelated notes return `404`.
- **ACCESS-B07** **Committees — scoped visibility and read-only.** Sorting by open tasks and each decision's task counts use only tasks visible to the viewer. `own`-scoped members see only committees they created or that contain a directly visible task or visible note (in list, counts, detail, `last_note_date`, picker choices, and `/search`). Hidden committees return `404` / `detail: null`, including on update, delete, and restore. Create and reorder return `403`, as do update, delete, and restore of a visible committee.
- **ACCESS-B08** **People — read-only directory with scoped work.** `own`-scoped members can browse People (`can_edit: false`, `can_delete: false`) and get `403` on create/update/delete/restore. Person card counts and `PersonDetail` tasks/notes include only records directly visible to the viewer.
- **ACCESS-B09** **Comments — scoped to parent visibility.** Creating, liking, pinning, or deleting comments on a hidden task or KPI returns `404`; commenting on a `subtask_only` parent returns `403`.
- **ACCESS-B10** **Cross-module isolation.** Home dashboard, sidebar `nav.tasks`, `/search`, `notes.tags`, `notes.attachable_tasks`, and `NoteDetail.tasks` never leak hidden records or `subtask_only` parent metadata.
- **ACCESS-B11** **Bulk operations isolation.** `POST /tasks/deletions`, `DELETE /tasks/deletions/{op}`, `POST /tasks/groups`, `POST /notes/deletions`, `DELETE /notes/deletions/{op}`, `POST /notes/archives`, and `POST /notes/tags` never mutate, re-audit, or trash other users' records or subtasks.
- **ACCESS-B12** **Elevation to `all` scope.** Switching a member to `access_scope = 'all'` grants full workspace visibility across tasks, KPIs, notes, committees, and people while keeping `/admin/*` admin-only and KPI target writes restricted to creators and administrators on owned KPIs.

## Tests

- Backend (`tests/suite/access_control.rs`):
  - `access_i02_b01_b12_new_members_default_to_own_scope_and_admins_can_grant_all_scope`
  - `access_i08_member_without_linked_person_sees_only_created_items_without_errors`
  - `access_i01_b02_b04_tasks_enforce_created_assigned_hidden_and_source_note_redaction`
  - `access_i04_b03_subtask_only_parent_redacts_metadata_across_views_facets_people_and_search`
  - `access_b05_kpis_enforce_visibility_auto_ownership_and_creator_or_admin_only_targets`
  - `access_b06_notes_restrict_participants_to_content_and_hide_unrelated_notes`
  - `access_i03_b07_b08_b09_b10_committees_people_comments_search_and_home_enforce_isolation`
  - `access_i05_i06_b11_bulk_operations_and_foreign_ids_enforce_ownership_boundaries`
  - `access_i01_hidden_records_are_not_found_before_input_is_validated`
  - `access_i07_shared_admin_permission_follows_user_policy_not_scope`
  - `access_i07_person_account_and_grant_access_follow_user_policy_not_scope`
  - `access_b02_b03_subtask_flags_follow_the_creator_rule`
  - `access_i06_bulk_writes_reach_others_records_only_for_the_full_workspace`
  - `access_i01_members_still_reach_their_own_trashed_and_completed_records`
  - `access_i08_unlinked_own_member_never_matches_unassigned_records`
  - `access_b01_b12_deactivated_member_is_denied_on_next_request_across_web_and_mcp`
  - `access_b12_i07_role_and_scope_demotion_take_effect_on_next_request_of_active_session`
- Frontend (`resources/js/pages/`):
  - `resources/js/pages/tasks/TaskRow.test.tsx`: `ACCESS-I07` read-only assigned task & redacted `subtask_only` parent rendering
  - `resources/js/pages/tasks/Subtasks.test.tsx`: `ACCESS-I07` per-subtask `can_edit`/`can_delete` action gating
  - `resources/js/pages/notes/NoteDetail.test.tsx`: `ACCESS-I07` participant content-only note editing (locked metadata, editable markdown body)
  - `resources/js/pages/kpis/KpiForms.test.tsx`: `ACCESS-I07` read-only targets when `editable={false}`
