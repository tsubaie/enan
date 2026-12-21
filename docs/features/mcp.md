# Feature: Remote MCP

**Status:** implemented behind default-off switch (`MCP_ENABLED=false`). Delivered and verified in automated tests: `MCP-S01..S02`, `MCP-I01..I08`, `MCP-B01..B06`. Pending external staging sign-off: `MCP-B07` (live Claude.ai, Claude Desktop, Claude Code, and TLS reverse-proxy verification).
**Issue:** [#159](https://github.com/tsubaie/enan/issues/159)
**Related features:** `docs/features/access-control.md` (`ACCESS-I01..I08`, `ACCESS-B01..B12`), `docs/features/tasks.md`, `docs/features/notes.md`, `docs/features/committees.md`, `docs/features/kpis.md`, `docs/features/people.md`, `docs/features/account.md`, `docs/features/admin.md`.
**Owner:** `src/config/mcp.rs`, `src/models/oauth.rs`, `src/actions/oauth/`, `src/services/mcp_auth.rs`, `src/http/middleware/mcp.rs`, `src/routes/mcp.rs`, `src/http/handlers/{mcp,oauth_metadata,oauth_clients,oauth_tokens,oauth_revocations,oauth_authorizations,account_connections,mcp_approvals}.rs`, `src/mcp/`, `resources/js/pages/{oauth/Authorize,account/Connections,mcp/Approval}.tsx`

## Purpose

Allow Enan members to connect **`https://<their-enan-host>/mcp`** as a custom remote MCP connector in Claude.ai, Claude Desktop, or Claude Code using OAuth 2.1 + Streamable HTTP inside the single Laravel for Rust application. Every operation runs under the caller's live Enan `User`, enforces the same policies and `ACCESS-I01..I08` / `ACCESS-B01..B12` boundaries as the browser UI, and delegates exclusively to `src/actions/` with `actions::audit::record` as the sole audit writer.

## Data model

Additive migration `database/migrations/2026_12_21_000000_create_mcp_tables.rs`:

- `oauth_clients` — RFC 7591 public clients (separate `hosted` and `native` callback families, sanitized metadata, unused expiry).
- `oauth_grants` — per-user consent grants (`resource`, `scopes`, `selected_domains`, consent/expiry/last-use/revocation timestamps; never caches role or viewer scope).
- `oauth_authorization_codes` — SHA-256 digests of single-use PKCE S256 codes bound to exact redirect URI, client, grant, and resource.
- `oauth_access_tokens`, `oauth_refresh_tokens` — SHA-256 digests only; refresh token families retain spent digests until family expiry for replay detection.
- `mcp_write_receipts` — unique `(grant_id, tool, request_id)` idempotency records with canonical argument digests, minimal committed result (`id`/`revision`/`op`/`affected`), and durable `in_flight` / `committed` / `outcome_unknown` states.
- `mcp_approvals` — opaque single-use browser review proposals with encrypted review payloads (`laravel::crypt`), affected entity versions, and state transitions (`pending` / `approved` / `denied` / `consumed`).

## Tested SDK and transport profiles

- Official Rust MCP SDK: `rmcp = "=3.16.0"` (`StreamableHttpService`, `legacy_session_mode: false`, `json_response: true`, `sse_keep_alive: None`).
- Advertised protocol revisions: `2025-03-26` (text-only fallback), `2025-06-18`, `2025-11-25`, and `2026-07-28` (`server/discover` and mirrored `Mcp-Method`/`Mcp-Name` validation).
- Complete allowlisted tool catalog: **120 tools** across 11 domains (`workspace`, `tasks`, `notes`, `committees`, `kpis`, `objectives`, `people`, `comments`, `notifications`, `account`, `admin`). No tools are deferred; every catalog entry in #159 §6 is implemented, schema-validated, and registered.

## Spike & Invariants

- **MCP-S01** The default application (`MCP_ENABLED=false`) returns `404 Not Found` for `/mcp` (`GET`/`POST`) and OAuth well-known metadata endpoints.
- **MCP-S02** Stateless `POST /mcp` bridges Laravel requests to `rmcp` in process with no `Mcp-Session-Id`, interleaving multiple users without caching actor identity and loading workspace settings (including timezone) after bearer authentication.
- **MCP-I01** Exact `/mcp` route with fail-closed validation (non-HTTPS or missing `MCP_PUBLIC_ORIGIN` refuses traffic). Valid browser session cookies alone still receive HTTP `401` with `WWW-Authenticate: Bearer` challenge; a request bearing Alice's browser cookie and Bob's bearer resolves strictly to Bob. Ordinary web CSRF remains intact.
- **MCP-I02** Both RFC 9728 protected-resource metadata paths and RFC 8414 authorization-server metadata serve canonical origin documents; RFC 7591 public-client DCR enforces separate hosted vs loopback callback families; `/oauth/authorize` blocks until workspace setup completes, rejects untrusted redirects locally, carries pending consent across login/session regeneration, enforces `no-store` / `X-Frame-Options: DENY` / `frame-ancestors 'none'`, preserves `state` on denial, narrows scopes (`requested ∩ eligible ∩ selected`) and strips admin scopes from non-admins, validates S256 PKCE and RFC 8707 `resource` (`invalid_target`), rotates refresh tokens without widening scopes, and supports RFC 7009 `/oauth/revoke`.
- **MCP-I03** Replaying a spent refresh token returns `invalid_grant` and revokes the entire token family including the winning replacement. Account → Connected apps lists and immediately revokes grants. Deactivation in `actions::users::update` revokes MCP grants inside the deactivation transaction; role/scope downgrades and person unlinks take effect on the next call; `oauth::invalidate_after_restore` (called in `backups::restore_database` and `mcp:invalidate-restored`) invalidates all restored grants; `PurgeMcpState` prunes expired records.
- **MCP-I04** Preserves `ACCESS-I01..I08` and `ACCESS-B01..B12` across admin, `all`, `own`, `own` without linked person, creator, assignee, mentioned participant, subtask-only parent, unrelated, and disabled accounts. Two-stage dispatch returns identical `not_found` for hidden and missing IDs even with malformed changes; wrong-parent children return `not_found`; subtask-only parents redact metadata and deny `comments_list`/`activity_list`; signed cursors reject cross-user replay.
- **MCP-I05** All 120 tools publish unique stable names, closed JSON Schema 2020-12 `inputSchema` and `outputSchema`, safe descriptions, and accurate annotations. `tools/list` paginates to the last page and filters by scopes, admin policy, `MCP_READ_ONLY`, and selected domains (also omitting excluded sections in `home_get` and filtering `search`). Rejects unknown arguments, distinguishes omitted vs `null`, handles Arabic/Unicode, returns `conflict` on stale revisions, and enforces `MCP_MAX_RESPONSE_BYTES` with `response_too_large`.
- **MCP-I06** Equivalent MCP and web writes produce identical DB state, actor, audit diffs, and post-commit events via shared `src/actions/`. Retries with the same `request_id` replay the committed receipt once; changed arguments with the same `request_id` return `conflict`; failed validations/transactions write no receipt; browser approval denial/expiry never writes.
- **MCP-I07** Unauthenticated `GET`/`DELETE /mcp` return `401` + challenge; authenticated `GET`/`DELETE /mcp` return `405` with `Allow: POST`. Out-of-scope `tools/call` envelopes return HTTP `403` with `error="insufficient_scope"` before SDK dispatch or response framing.
- **MCP-I08** Decimal normalization treats `"92.75"` and `"92.7500"` as identical for idempotency; Markdown trailing whitespace (`NOTES-B23`) is preserved verbatim; mixed-owner bulk operations report exact affected counts; replaying a creation receipt after deletion never recreates the deleted item; stale approved KPI overwrites return `conflict` without mutating or inserting readings; browser-only `users_create` executes once on browser POST, flashes the temporary password only in the browser, and returns only the receipt on MCP retry.

### Retry and paging guarantees

- **MCP-I03** Restoring the database clears pending OAuth requests and invalidates connector access. The MCP cleanup leaves browser session rows alone.
- **MCP-I05** Task, note, committee and people lists resume after the last returned sort key and ID, including beyond 500 rows. Inserts and removals before the cursor do not shift the page. KPI cursors index the filtered scorecard ranking (KPIS-B26: up to 500 live and 500 deleted candidates), independent of the web page size. All 120 output schemas retain an object root over HTTP, including both variants of `tasks_get`. The response budget includes both the structured and text representations of a successful tool result.
- **MCP-I06** Mutations require a random UUIDv4. Concurrent copies of a write reserve one receipt before checking the target revision. Both callers receive the committed result. Matching retries replay removals even after the target disappears. An expired receipt awaiting cleanup returns a non-retryable `conflict` explaining that the request ID expired, without repeating the write.
- **MCP-I08** An overwrite proposal requires an existing KPI reading and binds its ID and revision. Add a new reading without `overwrite`.
- **MCP-B01** Replaying an undo with the same completion operation returns the original undo revision even after later task edits.
- **MCP-B05** A refusal before dispatch releases the reservation and restores unexpired approval for the same request. Unconfirmed dispatches never retry automatically.

## Behaviours

- **MCP-B01** English & Arabic search, scoped `home_get`, steering-committee note to assigned task, priority update + `due_date: null`, subtask creation/reordering (approved), parent completion refusal (`open_subtasks`) & approved force completion, undo by server `op`, snooze/unsnooze, close/reopen, approved grouping, approved delete, and restore by `op`.
- **MCP-B02** Note checklists, mention parsing, participant content-only edit vs metadata refusal, tag updates, note-to-task creation and attach/detach, archive/unarchive, external non-assignable mention person creation, non-assignable owner refusal, and people duplicate refusal + approved `confirm_duplicate`.
- **MCP-B03** Committee CRUD, member/decision CRUD, decision source-note linkage and redaction, decision task creation, archived committee refusal, comment add/like/pin/list/approved delete, and user-only notification reads.
- **MCP-B04** Admin approved objective creation/deletion, member KPI creation, assigned owner 4-place decimal reading rounding, note edit/clear, duplicate refusal, target-edit refusal for non-creator owner, quarterly period bounds & duplicate period validation, approved target set/clear, and KPI trash/restore.
- **MCP-B05** Account preferences & redacted session timestamps, admin overview, user listing, `own_account`/`last_admin` invariants on `users_update`, allowlisted settings get/update, secret-free `mail_status`/`sign_in_status`/`audit_list`, jobs & updates inspection, and rejection of unsupported/secret-bearing tools.
- **MCP-B06** Protocol version negotiation (`2025-06-18`, `2025-11-25`, `2026-07-28` `server/discover`, legacy `2025-03-26` text-only), version mismatch `400`, accepted notifications `202` empty body, `ping`, `Origin`/`Host` allowlists (`403`), media-type checks (`415`/`406`), 512 KiB request cap (`413`), and invalid bearer `401` (`error="invalid_token"`).
- **MCP-B07** *(Pending staging sign-off — not yet executed)* Live external verification across Claude.ai, Claude Desktop, and Claude Code through a production-like TLS reverse proxy, plus rollback drill sign-off.

## Tests

- Backend (`tests/suite/main.rs`):
  - `tests/suite/mcp.rs` — `mcp_s01_*`, `mcp_s02_*`, `mcp_i01_*`, `mcp_i02_*`, `mcp_i03_*`, `mcp_i07_*`, `mcp_b06_*`
  - `tests/suite/mcp_access.rs` — `mcp_i04_*`, `mcp_i05_*`, `mcp_i06_*`, `mcp_i08_*`
  - `tests/suite/mcp_pagination.rs` — `mcp_i05_*`
  - `tests/suite/mcp_workflows.rs` — `mcp_b01_*`, `mcp_b02_*`, `mcp_b03_*`, `mcp_b04_*`, `mcp_b05_*`
- Frontend (`npm run test`):
  - `resources/js/pages/oauth/Authorize.test.tsx` (`MCP-I02`)
  - `resources/js/pages/account/Connections.test.tsx` (`MCP-I03`)
  - `resources/js/pages/mcp/Approval.test.tsx` (`MCP-I06`, `MCP-I08`)
