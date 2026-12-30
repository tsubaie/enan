# Feature: Account

**Status:** in progress. Delivered: ACCT-I01, ACCT-I02, ACCT-I03, ACCT-B01, ACCT-B02, ACCT-B03, ACCT-B04, ACCT-B05, ACCT-B07, ACCT-B08. A requirement is done only when its named test exists and passes.
**Owner:** `src/actions/account.rs`, `src/http/handlers/account*.rs`, `resources/js/pages/account`
**Source:** ported from the original Enan app's `docs/features/account.md`. Requirement ids are kept.

## Purpose

What belongs to the signed-in person: their name and email, their password, where they are signed in, and how the product behaves for them.

## Data model

No table of its own. The account is the member's row in `users`; a preference is a row in `settings` owned by the member (`user.locale`, `user.theme`, `user.numerals`); a session is a row in the framework's `sessions`.

## Invariants

- ACCT-I01 Every write is to the signed-in member. No route of the account takes a user id.
- ACCT-I02 The account cannot change the role or whether the account is active.
- ACCT-I03 A preference the member did not set follows the workspace's value.

## Behaviours

- ACCT-B01 **Name and email.** The name saves with the member's revision. A new email is lowercased, must be free, and needs the current password.
- ACCT-B02 **Password.** Changing it needs the current password and a new one of 12 characters or more, keeps this session and signs every other one out, phones too (MOBILE-B11), and says how many. Five wrong current passwords in 15 minutes close the check.
- ACCT-B03 **Sessions.** The member sees where they are signed in, with the device, the last-seen time and which one is this device; they can sign one other device out, or all of them. Phones are listed beside the browsers (MOBILE-B13). The list needs `SESSION_DRIVER=database`.
- ACCT-B04 **Preferences.** Theme, language and numerals, each with "Use the workspace default". Clearing one removes its row. The theme and the language reload the page. While the Assistant's chat is on, its floating button is shown or hidden here (ASST-B16).
- ACCT-B05 **The linked person** is shown, not edited, with a link to the directory; without one the page says so and links to People (ACCT-A05).
- ACCT-B07 An account cannot delete or deactivate itself: there is no such control here, and `/admin/users` refuses an administrator's own deactivation (`tests/suite/admin_users.rs`).
- ACCT-B08 The page is at `/account`, reached from the avatar menu: at the sidebar's foot from 1024 px, and at the top bar's end below that.
- Connected apps, at `/account/connections`, is in [mcp.md](mcp.md) (MCP-B12). A new password leaves them connected and says where to disconnect them (MCP-B11).

## Routes

| Method and path | Handler |
|---|---|
| GET, PATCH `/account` | `account::show`, `update` |
| PUT `/account/email` | `account_emails::update` |
| PUT `/account/password` | `account_passwords::update` |
| PUT `/account/preferences` | `account_preferences::update` |
| DELETE `/account/sessions` | `account_other_sessions::destroy` |
| DELETE `/account/sessions/{session}` | `account_sessions::destroy` |
| GET, POST `/confirm-password` | `password_confirmations::create`, `store` |
| GET, POST, DELETE `/account/two-factor` | `account_two_factor::show`, `store`, `destroy` (behind `RequirePassword::within(15.minutes())`, enrollment gated by `AUTH_TWO_FACTOR_ENROLLMENT`) |
| POST `/account/two-factor/confirm` | `account_two_factor_confirmations::store` |
| POST `/account/two-factor/recovery-codes` | `account_two_factor_recovery_codes::store` |
| POST `/account/two-factor/recovery-codes/reveal` | `account_two_factor_recovery_code_reveals::store` |
| GET, POST `/two-factor-challenge` | `two_factor_challenges::create`, `store` (guest-only; enforced for every enrolled account across password, email code, and Google sign-in) |

## Differences from the original

- ACCT-B06: each part saves with its own button or on choosing, as on the original's page; nothing here uses the save queue.
- "Sign out everywhere else" asks for the password and calls the framework's `logout_other_devices` (preserving the per-user attempt budget and failure audit without emitting `PasswordUpdated`).
- Enabling an authenticator requires 15-minute password confirmation and keeps connected MCP apps active (with a link to `/account/connections`). Disabling an enabled authenticator requires both 15-minute password confirmation and a current authenticator or recovery code (canceling an unconfirmed setup requires no code).
- The time zone preference is stored and validated but has no row on the page, as on the original's page.
- The numerals preference is stored; numbers are not yet drawn by it.
- The link to Administration at the foot of the page shows only to an administrator.

## Tests

`tests/suite/account.rs`: ACCT-B01, B02 (including database-session rotation count accuracy), B03 (two-browser invalidation on database and cookie sessions, single-device revocation, wrong-password throttling, and `logout_current_device`), B04, B05, B08, with ACCT-I01 and ACCT-I02 in the B01 and B03 tests.

## Out of scope

- ACCT-B09 The sliding login cookie: the framework's session lifetime is used as it is.
- ACCT-B10 Passkeys: the framework offers no WebAuthn.
- Deleting or deactivating your own account (ACCT-B07).
