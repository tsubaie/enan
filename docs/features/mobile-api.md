# Feature: Mobile API

**Status:** in progress. MOBILE-B01 to MOBILE-B06 are delivered; signing in, ending access, Home and Tasks follow.
**Owner:** `src/routes/api.rs`, `src/http/handlers/workspace.rs`, `src/http/middleware/workspace.rs`
**Decisions:** ADR 0077 (the versioned API and its tokens), ADR 0100 (offline edits and push).

## Purpose

The Enan app for phones works with a member's own installation. It asks for what the web pages ask for, through the same rules, and answers in JSON under `/api/v1`. The web's own JSON requests (the Assistant and the voice uploads) use the same addresses.

## Data model

| Table | Holds |
|---|---|
| `personal_access_tokens` | The framework's own table: a member, the device's name, the SHA-256 digest of the token, what it may do, and when it was last used. |

## Behaviours

- MOBILE-B01 **Finding the installation.** `GET /api/v1/workspace`, signed out, says that the address is an Enan, the workspace's name, the release, the API's version and whether setup is complete. It says nothing about the members. 60 calls a minute.
- MOBILE-B02 **The API's version** is a number, raised by one when something is added that the app has to ask for, so the app can say that a server is too old.
- MOBILE-B03 **Tokens** start with `enan_` and open the API only with the `mobile` scope. They never open a page. Without a valid token the answer is 401; without the scope it is 403.
- MOBILE-B04 **The web keeps its session** on the same addresses, with the same protection against requests from another site.
- MOBILE-B05 **A deactivated member** gets 401 at the next request.
- MOBILE-B06 **Every signed-in call** follows the workspace's settings, its time zone among them (ADMIN-B07), and counts towards 600 calls a minute for each member. The addresses with a stricter limit keep it.

## Tests

- `tests/suite/mobile_api.rs`: MOBILE-B01, B03 to B06. The limits are the framework's `Throttle`, which is not tested here.
