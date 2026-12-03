# ADR 0095 — Record Revisions and Soft-Delete Operations

> Draft, written in the application repository. To be filed in `enan-architecture/adrs/` and removed from here once accepted.

- Status: Proposed
- Date: 2026-12-03
- Relates to: [ADR 0094](0094-fresh-start-with-an-empty-database.md) (framework conventions are the default; a departure needs a recorded reason); [ADR 0085](0085-shared-entity-components.md) (confirm-and-reason delete with a 60-second undo); [ADR 0086](0086-panel-state.md) (the record panel); [ADR 0091](0091-laravel-rust-framework-best-practices.md) (no raw SQL outside migrations)

## Context

ADR 0094 makes the framework's conventions the starting point for the schema and requires a recorded reason for each departure. The entity pages framework and the Tasks module need three things the framework (Laravel for Rust 0.1.5) does not provide:

- Records are saved as the reader types, from a panel that can be open in two places at once. The framework has no optimistic-locking column or check.
- ADR 0085 requires an undo that restores what one delete removed. Deleting a parent task also removes its subtasks, and a subtask deleted earlier must stay deleted when the parent is restored. `deleted_at` alone cannot tell the two apart.
- The schema builder's `soft_deletes()` adds the `deleted_at` column only. There is no global scope, `with_trashed`, or `restore`.

## Decision

1. **`revision` on every record that is edited in place.** An integer column starting at 1. Every write is conditional on `id` and the `revision` the client last saw, and adds 1. No affected row means the save is refused as a conflict, and the reader is offered "Reload and reapply". The check is written with the typed query builder (`update!` with a filter on both columns).
2. **The revision check replaces the original application's idempotency keys.** A replayed save carries a revision that is no longer current, so it is refused and cannot apply twice.
3. **`deleted_op_id` beside `deleted_at`.** A nullable UUID. One delete operation writes the same id to every row it removes. Restore is by operation id and touches exactly those rows. Restore is refused when the record changed after the deletion.
4. **Soft-delete scopes are written by hand, once per model.** Each model with `deleted_at` exposes `live()` and `trashed()` query functions in its own file, and services use only those. No query outside them filters on `deleted_at`.
5. **Framework conventions kept as they are:** UUIDv7 primary keys (including `users`), `timestamps()`, and `civil::Date` for calendar days. The original application's epoch-millisecond integers are not carried over.

## Consequences

- Every write route for an editable record takes `revision` as input, and tests cover the conflict path.
- A new model with soft deletes costs two small scope functions. If the framework gains soft-delete scopes, decision 4 is withdrawn and the functions are replaced.
- Undo needs no separate table for deletes: the operation id is on the rows.
- Route model binding does not know about soft deletes, so handlers that act on a deleted record (restore) look it up through the service.

## Open items

- Whether `revision` should be a shared model trait once a second module uses it.
