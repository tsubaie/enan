# Laravel for Rust Application

This is a full-stack Laravel for Rust application with an Inertia + React + TypeScript + Tailwind frontend.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, auth, routing, and middleware.
- `src/routes/` — Route definitions (`web.rs`; `api.rs` for `/api/v1`, which the web calls with its session and the phone with its token; `mcp.rs`; add `channels.rs` when broadcasting is needed).
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Application middleware (including `HandleInertiaRequests`).
- `src/actions/` — A module's business rules, as plain async functions grouped by domain (`actions::tasks::complete`, `actions::login_codes::send`). Handlers authorize, validate, call one action, and return a page or a redirect.
- `src/services/` — Container services and API clients, created when the first one is needed. There is no service trait per module: the framework skills ask for direct model queries and plain action functions.
- `src/mcp/` — The Claude connector: the MCP server, its bearer-token guard and its tools. A tool reuses each domain's filters, `open_record` and actions under `src/actions/`; it has no rules of its own.
- `src/jobs/` — Queued jobs.
- `src/mail/` — Mailables.
- `src/models/` — Database models and factories.
- `src/config/` — Application configuration structs.
- `src/support/` — Shared value objects (such as `Locale`). The one writer of the audit log is `actions::audit::record`: an action calls it inside the transaction of the change, and reactions to a change are domain events delivered after the commit (ADR 0096).
- `src/console/`, `src/events/` & `src/listeners/` — Console commands, events and listeners, created when the first one is needed.
- `database/migrations/` — SQL migrations.
- `resources/js/pages/` — Inertia React page components.
- `resources/js/components/` — Design-system primitives. Pure: they take data and callbacks as properties and may not import `@inertiajs/*` (ADR 0085, enforced by lint).
- `resources/js/entity/core/` — The shared list + detail framework's pure logic and components (same import rule).
- `resources/js/entity/adapter/` — The only entity code that talks to Inertia (`EntityPage`, `usePanelState`, `useBreakpoint`). A form that is filled in and then sent (a create form, an action's dialog, sign-in) is Inertia's `<Form>` with named fields: `EntityCreateForm` here, or `<Form>` directly in a page. A record edited in place saves through the save queue. Component tests replace `<Form>` with the stand-in in `resources/js/testing/inertia.tsx`.
- `docs/features/` — Numbered requirements per feature (`entity-pages.md`, `tasks.md`, `people.md`, `notes.md`, `mcp.md`, `mobile-api.md`). Update them in the same pull request as the behaviour, and name each test after the requirement id it proves.
- `tests/suite/` — Feature and direct component tests (`#[laravel::test]`), one file per resource, all linked into one test binary: add a new file's `mod` line to `tests/suite/main.rs`.

## Commands

- Run tests: `cargo test` (filter by name, e.g. `cargo test posts`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run -- <command>` if the `laravel` CLI is not installed
- Lint Rust: `cargo clippy --all-targets`
- Format Rust: `cargo fmt`
- Typecheck frontend: `npm run types:check`
- Lint/format frontend: `npm run check` / `npm run check:fix`
- Test frontend: `npm run test` (files named `*.test.ts(x)` beside the code, using `vite-plus/test`)
- Browser journeys (`e2e/`, Playwright): `npm run test:e2e:docker` (or `scripts/build/e2e-docker.sh [playwright arguments]`) runs them entirely in Docker: the image built from this checkout, an empty database, Redis, and Playwright in its own image. Nothing is installed on the machine; failure traces land in `test-results/e2e/`. CI runs them on every change with `scripts/build/e2e.sh`
- After a change to what `/api/v1` takes or answers: `laravel api:document` (or `cargo run -- api:document`) writes `docs/api/v1.json`, and `scripts/build/api-breaking.sh` says whether it breaks the app on phones
- Build frontend assets: `npm run build` (or `npm run build:ssr` for SSR)

## Conventions

- The framework skills under `.agents/skills/` are the standard this application is written to. Where a project rule or an ADR conflicts with a skill, stop and tell the owner before writing code; do not pick a side silently.
- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, password confirmation, two-factor authentication, personal access tokens, auth pages, `#[policy]` structs, and permission checks.
- `ai-sdk` — AI agents, tools, structured output, streaming chat, persisted conversations, embeddings, vector search, media generation, transcription, and AI tests.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `inertia-frontend` — Building Inertia v3 + React + TypeScript pages, forms, shared props, and Vite Plus assets.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to a new release: bump the version, read the bundled upgrade guide, apply each change, and verify.

## Project Standards

This file is the developer entry point. Detailed records live in the private architecture repository, which is the source of truth: https://github.com/tsubaie/enan-architecture

That repository covers:

- Rust Best Practices (ownership, error handling, clippy, Tokio, Serde, module size)
- Compilation and Caching (incremental builds, sccache, CI caching, LTO, dependency tree review)

Rules in brief: https://github.com/tsubaie/enan-architecture/blob/main/AGENTS.md

ADR index (full records, especially 0083 and 0091): https://github.com/tsubaie/enan-architecture/blob/main/adrs/README.md
