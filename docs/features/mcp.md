# Feature: Claude connector

**Status:** in progress. Delivered: MCP-B01 to MCP-B17. The write tools of issue #159 follow in a second pull request.
**Owner:** `src/mcp`, `src/actions/oauth.rs`, `src/models/oauth.rs`, `src/http/handlers/{mcp,oauth_*,account_connections}.rs`, `src/routes/mcp.rs`, `resources/js/pages/oauth`, `resources/js/pages/account/Connections.tsx`

## Purpose

A member adds `<APP_URL>/mcp` to Claude.ai, Claude Desktop or Claude Code, signs in to Enan, and asks about the records they can already see. Claude reads; it changes nothing.

## Data model

| Table | Holds |
|---|---|
| `oauth_clients` | An app that registered itself: its name and callback addresses. `last_used_at` decides when it is cleared. |
| `oauth_grants` | A connection: one member, one app, what was allowed, until when, and whether it was ended. |
| `oauth_tokens` | The codes, access tokens and refresh tokens of a connection, as SHA-256 digests. |

Ending a connection is one change, `oauth_grants.revoked_at`: every token is checked against its connection.

## Behaviours

- MCP-B01 **Off by default.** `MCP_ENABLED=true` turns it on. While it is off its addresses answer 404 and the account page does not mention it.
- MCP-B02 **The address** is `POST /mcp`: MCP over Streamable HTTP, stateless, answered in JSON, 240 calls a minute.
- MCP-B03 **Discovery.** A call without a token gets 401 with the address of the resource metadata (RFC 9728), which leads to the sign-in's own (RFC 8414). Both follow from `APP_URL`.
- MCP-B04 **Registration.** An app registers itself (RFC 7591), which gives it no access. Only Claude's hosted callbacks, on `claude.ai` and `claude.com`, and `http://localhost` or `http://127.0.0.1` with the path `/callback` are accepted. On the member's own machine the port may differ from the registered one.
- MCP-B05 **Consent.** The signed-in member sees the app's name, that Enan has not checked it, where the answer goes and what is allowed, and allows it or not. A guest signs in first and then returns. A question is answered once, in the session it was asked in. If the app is gone by then, the page says to start again from Claude.
- MCP-B06 **Scopes** are `enan.read` and `offline_access`, which only keeps the connection alive. A scope Enan does not have is left out. An unknown app or callback is told to the member and never redirected to; any other fault is sent to the app.
- MCP-B07 **Tokens.** A code lasts a minute and needs its PKCE proof (S256). An access token lasts 15 minutes. A refresh token is replaced at each use. Using a code or refresh token twice ends the connection.
- MCP-B08 **The end of a connection.** It ends when the member or the app ends it, or after 30 days without use; each use starts the 30 days again.
- MCP-B09 **Clean-up.** Nightly at 03:45 UTC: spent tokens, ended connections, and apps with no connection for 60 days, so Claude can come back with the app it registered. There is room for 500 apps; when it is full, the oldest ones with no connection make room.
- MCP-B10 **Who is calling** is known by the access token alone, never by a browser session, and is looked up at every call. A request from a page on another site is refused.
- MCP-B11 **Account changes.** Deactivation, account recovery and an administrator's password reset disconnect the member's apps. Changing one's own password does not, and says where to disconnect them.
- MCP-B12 **Connected apps**, at `/account/connections`, lists the member's connections with when they were made and last used, ends one, and shows the address with a copy button and the steps for each kind of Claude. Connecting the same app again replaces its connection.
- MCP-B13 **Twelve tools**, all marked read-only: `search`, `home_get`, and `_list` and `_get` for `tasks`, `notes`, `committees`, `kpis` and `people`.
- MCP-B14 **Restoring a backup** ends every connection in it, in the same transaction.
- MCP-B15 **Failures and logs.** An unexpected error is reported as any other, and Claude is told only to try again. The log has each call's tool, member, outcome and duration, never a token, an argument or a record. `LOG_LEVEL=info,rmcp=warn` keeps the MCP library's own lines out.
- MCP-B16 **The same rules as the pages.** "Today" is the workspace's own (ADMIN-B07). A tool uses the matching page's filters, limits, order and page size. Where a page ignores a filter it cannot read, a tool refuses it (`validation`), as it does a search of fewer than two letters. Lists take a `page`. Linked records come with their names beside their ids. What only a page needs, such as the rendered HTML and the activity, is left out.
- MCP-B17 **The same access as the pages.** A record the member may not see is answered as one that does not exist (`not_found`).

## Tests

- `tests/suite/mcp_sign_in.rs`: MCP-B01, B03 to B12.
- `tests/suite/mcp_tools.rs`: MCP-B02, B13, B15 to B17.
- `tests/suite/admin_backups.rs`: MCP-B14. `tests/suite/setup_recovery.rs`: MCP-B11 for recovery.
- `resources/js/pages/oauth/Consent.test.tsx`, `resources/js/pages/account/Connections.test.tsx`: MCP-B05, B12. `resources/js/pages/account/Index.test.tsx`: MCP-B11.
- `e2e/connect.spec.ts`: MCP-B05 and B12 in a browser.

## Out of scope

Deleting, restoring, bulk changes, administration, account settings and notifications; approvals in the browser; permissions by kind of record; access tokens pasted by hand; a public API.
