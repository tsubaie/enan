# Feature: Claude connector

**Status:** delivered, MCP-B01 to MCP-B22.
**Owner:** `src/mcp`, `src/actions/oauth.rs`, `src/models/oauth.rs`, `src/http/handlers/{mcp,oauth_*,account_connections}.rs`, `src/routes/mcp.rs`, `resources/js/pages/oauth`, `resources/js/pages/account/Connections.tsx`

## Purpose

A member adds `<APP_URL>/mcp` to Claude.ai, Claude Desktop or Claude Code, signs in to Enan, and works with the records they can already see: Claude reads them and, when the member allows it, makes and changes tasks and notes and adds readings and comments. It deletes nothing.

## Data model

| Table | Holds |
|---|---|
| `oauth_clients` | An app that registered itself: its name and callback addresses. `last_used_at` decides when it is cleared. |
| `oauth_grants` | A connection: one member, one app, what was allowed, until when, and whether it was ended. |
| `oauth_tokens` | The codes, access tokens and refresh tokens of a connection, as SHA-256 digests. |

`audit_log.via` holds the name of the app a change came through (MCP-B21).

Ending a connection is one change, `oauth_grants.revoked_at`: every token is checked against its connection.

## Behaviours

- MCP-B01 **Off by default.** An administrator turns it on (MCP-B22). While it is off its addresses answer 404 and the account page does not mention it.
- MCP-B02 **The address** is `POST /mcp`: MCP over Streamable HTTP, stateless, answered in JSON, 240 calls a minute.
- MCP-B03 **Discovery.** A call without a token gets 401 with the address of the resource metadata (RFC 9728), which leads to the sign-in's own (RFC 8414). Both follow from `APP_URL`.
- MCP-B04 **Registration.** An app registers itself (RFC 7591), which gives it no access. Only Claude's hosted callbacks, on `claude.ai` and `claude.com`, and `http://localhost` or `http://127.0.0.1` with the path `/callback` are accepted. On the member's own machine the port may differ from the registered one.
- MCP-B05 **Consent.** The signed-in member sees the app's name, that Enan has not checked it, where the answer goes and what is allowed, and allows it, allows only reading (MCP-B20), or refuses. A guest signs in first and then returns. A question is answered once, in the session it was asked in. If the app is gone by then, the page says to start again from Claude.
- MCP-B06 **Scopes** are `enan.read`, `enan.write` and `offline_access`, which only keeps the connection alive. An app that names none asks for all. A scope Enan does not have is left out. An unknown app or callback is told to the member and never redirected to; any other fault is sent to the app.
- MCP-B07 **Tokens.** A code lasts a minute and needs its PKCE proof (S256). An access token lasts 15 minutes. A refresh token is replaced at each use. Using a code or refresh token twice ends the connection.
- MCP-B08 **The end of a connection.** It ends when the member or the app ends it, or after 30 days without use; each use starts the 30 days again.
- MCP-B09 **Clean-up.** Nightly at 03:45 UTC: spent tokens, ended connections, and apps with no connection for 60 days, so Claude can come back with the app it registered. There is room for 500 apps; when it is full, the oldest ones with no connection make room.
- MCP-B10 **Who is calling** is known by the access token alone, never by a browser session, and is looked up at every call. A request from a page on another site is refused.
- MCP-B11 **Account changes.** Deactivation, account recovery and an administrator's password reset disconnect the member's apps. Changing one's own password does not, and says where to disconnect them.
- MCP-B12 **Connected apps**, at `/account/connections`, lists the member's connections with what each may do, when they were made and last used, ends one, and shows the address with a copy button and the steps for each kind of Claude. Connecting the same app again replaces its connection.
- MCP-B13 **Twelve tools that read**, marked so: `search`, `home_get`, and `_list` and `_get` for `tasks`, `notes`, `committees`, `kpis` and `people`. `search` uses `actions::search` (hybrid keyword + semantic recall by default when semantic search is enabled, with an optional `mode` of `hybrid`, `keyword`, or `semantic`), preserving every visibility rule (`MCP-B17`) and AI access/budget gate (`AI-B14`, `AI-B15`).
- MCP-B14 **Restoring a backup** ends every connection in it, in the same transaction.
- MCP-B15 **Failures and logs.** An unexpected error is reported as any other, and Claude is told only to try again. The log has each call's tool, member, outcome and duration, never a token, an argument or a record. `LOG_LEVEL=info,rmcp=warn` keeps the MCP library's own lines out.
- MCP-B16 **The same rules as the pages.** "Today" is the workspace's own (ADMIN-B07). A tool uses the matching page's filters, limits, order and page size. Where a page ignores a filter it cannot read, a tool refuses it (`validation`), as it does a search of fewer than two letters. Lists take a `page`. The task list says that `upcoming` is the next 7 days only, and how to read further ahead. Linked records come with their names beside their ids. What only a page needs, such as the rendered HTML and the activity, is left out.
- MCP-B17 **The same access as the pages.** A record the member may not see is answered as one that does not exist (`not_found`), when read and when changed. One they see and may not change is `forbidden`.
- MCP-B18 **Eight tools that change records:** `tasks_create`, `tasks_update`, `tasks_complete`, `tasks_reopen`, `notes_create`, `notes_update`, `kpi_readings_add` and `comments_add`. Each cleans its text as a form is cleaned and uses the page's own rules, checks and action, so notifications and the audit log work as they do there. In an update only the given fields change and null clears one; `content` and `tags` of a note are replaced whole. A task with open subtasks is not completed, and a reading never replaces another. An answer holds the record's id and its new `revision`. A retry after a lost answer can make a second task, note or comment.
- MCP-B19 **Conflicts.** Changing a task or a note needs the `revision` it was read at. When it has moved on, the answer is `conflict` and nothing changes. The revision an answer gives is the one that change made, or the one sent when nothing changed, never one someone else saved.
- MCP-B20 **Permission to change** is the member's to give on the consent page. Read-only mode (MCP-B22) takes it from every connection at once, and gives it back when it is turned off. A connection that may only read is not told of the tools that change records, and a call to one is answered `read_only`.
- MCP-B21 **The audit log** names the app beside the member, such as "Noura · via Claude". The name is the app's own claim, is kept on the entry, and outlives the connection. What is not audited on the web, such as making a record or a comment, is not audited here.
- MCP-B22 **Administration** → Claude connector (`/admin/connector`, administrators only) turns the connector on and off and sets read-only mode, shows its address and counts the active connections. Both are workspace settings (ADMIN-B07), so they take effect at the next request and are audited. Until one is saved, `MCP_ENABLED` and `MCP_READ_ONLY` say; once saved, the setting wins. Turning the connector off removes no connection: they work again when it is turned on, except one that has gone 30 days without use in the meantime (MCP-B08).

## Tests

- `tests/suite/mcp_sign_in.rs`: MCP-B01, B03 to B12.
- `tests/suite/mcp_tools.rs`: MCP-B02, B13, B15 to B17.
- `tests/suite/mcp_writes.rs`: MCP-B17 to B21.
- `tests/suite/mcp_settings.rs`, `resources/js/pages/admin/Connector.test.tsx`: MCP-B22.
- `tests/suite/admin_backups.rs`: MCP-B14. `tests/suite/setup_recovery.rs`: MCP-B11 for recovery.
- `resources/js/pages/oauth/Consent.test.tsx`, `resources/js/pages/account/Connections.test.tsx`: MCP-B05, B12, B20. `resources/js/pages/admin/Audit.test.tsx`: MCP-B21. `resources/js/pages/account/Index.test.tsx`: MCP-B11.
- `e2e/connect.spec.ts`: MCP-B05 and B12 in a browser.

## Out of scope

Deleting, restoring, bulk changes, reordering, closing and snoozing tasks, editing committees, people, objectives, KPIs and their targets, administration, account settings and notifications; approvals in the browser; permissions by kind of record; access tokens pasted by hand; a public API.
