# Feature: Search (workspace-wide)

## Purpose

One question asked of every module at once, for the reader who remembers a phrase but not where it
lives. It does not replace a list's own search: that one filters the list in place once the reader
knows the module. Global search answers "where is this" and opens the record directly.

## Data model

Keyword search queries the normalized `search_text` column each
searchable table already maintains on insert and update:

| Module | Column | Covers |
|---|---|---|
| Tasks | `tasks.search_text` | title, description |
| Notes | `notes.search_text` | title, content, tags (plus live participant names) |
| People | `people.search_text` | full name, display name, organization, role title, email |
| Committees | `committees.search_text` | name, description, ownership |
| Decisions | `committee_decisions.search_text` | reference, title, rationale |
| KPIs | `kpis.search_text` | name, category, notes |

Every `search_text` value is stored as `normalize(name) + '\n' + normalize(rest…)` via
`src/support/search.rs`, so a prefix match on `search_text` is a prefix match on the record's title
or name.

## Behaviors

- **SEARCH-B01** The query is normalized with `support::search::normalize` (NFKC, lowercase, Arabic
  diacritics and tatweel stripped, `أإآٱى` folded onto `ا`/`ي`) and matched as a literal substring
  against `search_text` (`%`, `_`, and `\` in user input are escaped automatically).
- **SEARCH-B02** A query shorter than 2 normalized characters returns empty (`hits: []`) without
  querying the database. The palette shows the minimum-length hint before the second character when recent results are absent.
- **SEARCH-B03** All five modules run concurrently (`laravel::task::join!`). Each returns at most 5
  hits; the merged list is capped at `limit` (default 20, max 20). Within each module, prefix
  matches on the title/name (`rank: 0`) come before substring matches (`rank: 1`). Across modules,
  results interleave round-robin so no single module crowds out the others.
- **SEARCH-B04** If one module's query fails, its module name is reported in `unavailable` and the
  other modules' hits are still returned.
- **SEARCH-B05** Each module enforces its own `view_any` policy and list visibility: soft-deleted
  records in the trash are excluded. If the viewer’s scope cannot be resolved, the request fails before any module runs.
- **SEARCH-B06** Responses return only `{ hits, unavailable }` — never total counts across tables.
- **SEARCH-B07** Opening a hit navigates to the module's list route with `?panel={id}` so the
  record opens in the entity detail panel.
- **SEARCH-B08** `⌘K` / `Ctrl+K` or the header Search button opens the palette without changing the
  URL. With no recent records it shows a focused search field, a short hint and muted labels for the five searchable modules. Phones use the shorter “Search everywhere” prompt. Desktop keeps the keyboard legend visible and the Esc keycap also closes the palette. `Esc` closes it, `↑`/`↓` move through results, and `Enter` opens the selected hit.
- **SEARCH-B09** Typing debounces at 200 ms and cancels superseded in-flight requests so an older
  response never overwrites a newer one.
- **SEARCH-B10** The last 5 records opened from the palette are saved per user in `localStorage`
  and shown under **Recent** when the palette opens with an empty query (with a Clear action).
- **SEARCH-B11** The header launcher is a compact rounded pill at the end of the header, beside the
  notification bell (left in Arabic, right in English): icon + label + `⌘K` hint on desktop, icon
  alone on mobile. It is never a second text input above the list's own search field.
- **SEARCH-B12** When opened over an entity list, the first row offers *"Search in {Module} for
  '{query}'"* — choosing it closes the palette and filters that list in place. From a list's
  no-matches state, the reader can hand their phrase over into the global palette.
- **SEARCH-B13** PostgreSQL `pgvector` readiness (#187 Stage 1): the Compose, CI, E2E and image
  smoke-test stacks use `pgvector/pgvector:pg19`, and migrations enable the `vector` extension only
  when the PostgreSQL server makes it available (`pg_available_extensions`). Existing installations
  still running stock `postgres:19` upgrade via `ADMIN-B56`, boot cleanly, and continue serving
  lexical `search_text` search until PostgreSQL is switched to `pgvector/pgvector:pg19`. Restoring a
  backup (`ADMIN-B78`) preserves `vector` when present and re-enables it whenever the target server
  provides it.
- **SEARCH-B14** Hybrid semantic search & progressive palette (#187 Stage 4): when AI, semantic
  search, `pgvector`, an approved embedding destination/model, and viewer AI access (`AI-B14`) are
  active and the normalized query is at least 3 characters, `GET /search` embeds the query with a
  pre-reserved `embedding_search` budget (`AI-B04`), 24-hour cache (settling `0` micros on hit),
  and 2-second timeout. Each module runs exact cosine search against its companion table under the
  same row-level visibility and `::live()` policies (aggregating `note_chunks` by `MIN(distance)`),
  fuses top-15 lexical and semantic candidates via Reciprocal Rank Fusion while keeping exact prefix
  hits (`rank: 0`) pinned first, and silently degrades to lexical search on disable, refusal, budget
  exhaustion, or provider failure without marking any module unavailable. The `⌘K` palette sends
  instant keyword search at 200 ms (`mode=keyword`), upgrades via `mode=hybrid` at 500 ms when
  semantic search is active, cancels stale requests, and preserves the keyboard-selected row by
  stable identity so pressing `Enter` never jumps onto a late-arriving hit.

- **SEARCH-B15** Without text reranking, hybrid and semantic searches keep at most five semantic-only suggestions across
  the workspace, selected before module fusion. Suggestions must clear
  the provider’s retrieval floor by at least 0.02 and fall within 0.10 of the best visible similarity.
  No suggestions are required. Keyword candidates remain eligible regardless of similarity and
  do not count against the five suggestions. Within the same 0.10 band, semantic evidence can
  still boost those keyword candidates through rank fusion. Existing module and response limits apply.

- **SEARCH-B16** Among eligible semantic-only suggestions, take the strongest candidate from
  each module first, then fill any remaining slots by similarity across all modules. No module
  gets a slot for a candidate below the relevance cutoffs. Within a module, identical titles with
  identical cosine distance occupy one suggestion slot. Keyword matches remain separate. This
  selection uses the same rules for all queries and languages.

- **SEARCH-B17** After separate text approval (AI-B16), hybrid search can expand a query with
  up to two Arabic or English translations. Search them as normalized literal phrases through
  the existing permission checks. Combine translated results with the nearest visible vector
  candidates, including candidates below the ordinary similarity cutoff. The primary text model
  may choose only indices from this bounded list. Keep direct matches first. An empty selection
  means no related results. A timeout, refused budget, invalid index or malformed response falls
  back to standard hybrid ranking. Keyword and semantic-only modes never call a text model.
- **SEARCH-B18** Index separate blank-line paragraphs with Unicode character offsets. Long
  paragraphs use overlapping windows. If a note needs more than 64 chunks, pack it using the
  existing bounded windows. Existing notes on the same model stay searchable as the scheduled
  reconciliation job replaces their chunks atomically. Only the note profile changes. The UI
  shows plain-text excerpts from the current record near a literal match or from its nearest
  note chunk. Excerpts never become part of browser search history.
- **SEARCH-B19** Keep the keyword and hybrid passes at 200 and 500 ms. Display the first three
  related results after direct matches. Expand and collapse remaining results locally without
  another provider request. Arrow keys and Enter follow visible rows. Ignore obsolete replies
  after a changed query or a closed palette.

- **SEARCH-B20** Sample tasks index the actual title and description at creation. The repair
  migration recalculates stale task search text with the same normalization as ordinary edits,
  leaving record contents, revisions and timestamps unchanged.
- **SEARCH-B21** In the embedding fallback, when at least one match clears the usual margin, allow
  the strongest title in the other script (Arabic or Latin) to use one of the five suggestion slots.
  It must meet the provider floor and remain within 0.10 of the best visible similarity. If it
  would be collapsed, bring it into the first three related rows. Mixed-script and numeric queries
  skip this preference. Direct keyword matches and text-model ranking are unchanged.

## Evaluating relevance

Run `cargo test --test suite search::` for repeatable permission, translation, ranking, failure,
and excerpt checks. These use scripted provider responses. To evaluate model quality, use an
isolated workspace with approved providers and only the synthetic records below. Include
unrelated tasks such as “Prepare slides” and “Book a room”, and two tasks with the same title.
Allow indexing to finish. Compare keyword, standard hybrid and text-ranked hybrid on the same
records, recording which expected results appear in the first three positions, unrelated hits,
time to direct and final results, and the change in AI usage.

| Query | Indexed example | Expected outcome |
|---|---|---|
| contract renewal | Note paragraph “ناقشنا تجديد العقود قبل نهاية الشهر” | Note with the matching paragraph |
| التدريب | Task “Staff training schedule” | Task |
| performance | Note paragraph “أداء الأجهزة العامة للربع الثالث” | Note, no unrelated preparation tasks |
| center | Note paragraph “استراتيجية المركز ومراجعتها” | Note |
| allocation | KPI “Budget allocation” | Direct hit stays visible |
| RES-2026-04 | Decision with this reference code | Exact match first in its module |
| oceanography | No corresponding record | Empty results |
| training, restricted member | Another member’s private note “Confidential training material” | Private note absent from the prompt and results |

## Endpoint

`GET /search?q=<string>&limit=<1..20>&mode=<hybrid|keyword|semantic>` (authenticated, active user) →
`{ "hits": SearchHit[], "unavailable": string[] }`
