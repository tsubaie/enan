# Feature: Mobile API

**Status:** in progress. MOBILE-B01 to MOBILE-B14 are delivered; Home and Tasks follow.
**Owner:** `src/routes/api.rs`, `src/actions/mobile.rs`, `src/models/mobile.rs`, `src/http/handlers/{workspace,app_authorizations,app_tokens,devices,device_browsers,device_phones,account_phones}.rs`, `src/http/middleware/{workspace,mobile}.rs`, `resources/js/pages/app`
**Decisions:** ADR 0077 (the versioned API and its tokens), ADR 0100 (offline edits and push).

## Purpose

The Enan app for phones works with a member's own installation. It asks for what the web pages ask for, through the same rules, and answers in JSON under `/api/v1`. The web's own JSON requests (the Assistant and the voice uploads) use the same addresses.

## Data model

| Table | Holds |
|---|---|
| `personal_access_tokens` | The framework's own table: a member, the device's name, the SHA-256 digest of the token, what it may do, and when it was last used. |
| `app_sign_in_codes` | The codes on their way from the browser to the app: the member, the SHA-256 digest, the challenge and the end time. |

## Behaviours

- MOBILE-B01 **Finding the installation.** `GET /api/v1/workspace`, signed out, says that the address is an Enan, the workspace's name, the release, the API's version and whether setup is complete. It says nothing about the members. 60 calls a minute.
- MOBILE-B02 **The API's version** is a number, raised by one when something is added that the app has to ask for, so the app can say that a server is too old.
- MOBILE-B03 **Tokens** start with `enan_` and open the API only with the `mobile` scope. They never open a page. Without a valid token the answer is 401; without the scope it is 403.
- MOBILE-B04 **The web keeps its session** on the same addresses, with the same protection against requests from another site.
- MOBILE-B05 **A deactivated member** gets 401 at the next request.
- MOBILE-B06 **Every signed-in call** follows the workspace's settings, its time zone among them (ADMIN-B07), and counts towards 600 calls a minute for each member. The addresses with a stricter limit keep it.
- MOBILE-B07 **Signing in** happens in the phone's own browser, at `/app/authorize`. A guest signs in there in any way the workspace offers, with two-factor when it is on, and returns to the question. The page names the member and offers **Continue**, **Use another account** and **Cancel**. It never continues by itself.
- MOBILE-B08 **The request** needs an S256 challenge, a `state` and the callback `enan://sign-in`, which is fixed in the server. Any other request is told to the member and never sent anywhere.
- MOBILE-B09 **The code** is random, kept only as a digest, lasts a minute, works once and belongs to one member and one challenge. `POST /api/v1/tokens` exchanges it with its verifier and the device's name. Every failure gives the same answer, `errors.code = ["code_invalid"]`, and any use spends the code. 20 calls a minute.
- MOBILE-B10 **The browser** is signed out again when the member signed in only for the app. That holds when they close the page and start again from the app. A browser that was already signed in stays so.
- MOBILE-B11 **The end of access.** Signing out in the app ends that phone. A new password and "Sign out everywhere else" end every other device, from the web or from a phone. An administrator's password reset, recovery, deactivation and a restored backup end them all. The password and the phones change together or not at all, and a code asked for with the old password is not given. A request that came in before a reset cannot bring the old password back.
- MOBILE-B12 **The audit log** has the sign-in, and names "Enan mobile" beside the member for what a phone changes.
- MOBILE-B13 **Devices.** Account lists phones beside browsers, with the name, the last use and a way to sign one out, on the web and at `/api/v1/devices`. A phone with no connection learns that it was signed out when it next goes online, and Account says so.
- MOBILE-B14 **Unused phones** are signed out after 90 days, nightly at 03:45 UTC. Each use starts the 90 days again.

## Tests

- `tests/suite/mobile_api.rs`: MOBILE-B01, B03 to B06. The limits are the framework's `Throttle`, which is not tested here.
- `tests/suite/mobile_sign_in.rs`: MOBILE-B07 to B14. `tests/suite/admin_backups.rs`: MOBILE-B11 for a restore. `tests/suite/setup_recovery.rs`: MOBILE-B11 for recovery.
- `resources/js/pages/app/Authorize.test.tsx`: MOBILE-B07, B08. `resources/js/pages/account/Index.test.tsx`: MOBILE-B13.
- `e2e/mobile-sign-in.spec.ts`: MOBILE-B07 and B09 in a browser.
