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

- **SEARCH-B01** Keep literal matching on normalized search text. NFKC, lowercase, Arabic
  diacritic and tatweel removal and alef and alif maqsura folding apply to both sides.
  Arabic-Indic and Persian digits fold onto 0–9. Escape user wildcards. Collapse whitespace in the query. Two-character alphanumeric codes
  containing digits use a token-prefix lookup, so `q4` finds `Q4/2026`. Preserve original spelling in results.
- **SEARCH-B02** A query shorter than 2 normalized characters returns empty (`hits: []`) without
  querying the database. The palette shows the minimum-length hint before the second character when recent results are absent.
- **SEARCH-B03** Query the five modules concurrently. Order the combined candidates by exact
  reference, exact title or name, title prefix, title phrase, title terms, structured fields,
  body evidence and secondary matches. Apply the five-per-module and 20 overall caps after
  ranking. Use the resource kind and UUID for identity, including distinct kinds for committees
  and decisions within the committees module. The API rank field still identifies normalized prefixes.
- **SEARCH-B04** If one module's query fails, its module name is reported in `unavailable` and the
  other modules' hits are still returned.
- **SEARCH-B05** Each module enforces its own `view_any` policy and list visibility: soft-deleted
  records in the trash and subtasks of trashed parents are excluded from search and recents. If the viewer’s scope cannot be resolved, the request fails before any module runs.
- **SEARCH-B06** Responses return only `{ hits, unavailable }` — never total counts across tables.
- **SEARCH-B07** Opening a hit navigates to the module's list route with `?panel={id}` so the
  record opens in the entity detail panel.
- **SEARCH-B08** `⌘K` / `Ctrl+K` or the header Search button opens the palette without changing the
  URL. With no recent records it shows a focused search field, a short hint and muted labels for the five searchable modules. Phones use the shorter “Search everywhere” prompt. Desktop keeps the keyboard legend visible and the Esc keycap also closes the palette. `Esc` closes it, `↑`/`↓` move through results, and `Enter` opens the selected hit.
- **SEARCH-B09** Typing debounces at 200 ms and cancels superseded in-flight requests so an older
  response never overwrites a newer one.
- **SEARCH-B10** Keep the five most recent identities per user in `localStorage`. Store only the
  resource kind and UUID. Discard legacy summaries. Opening the empty palette resolves these
  through authenticated `GET /search/recent` with a JSON `records` query parameter. Preserve
  order, remove duplicates and inaccessible rows, and return current summaries without excerpts.
  Clear removes the local list. The endpoint accepts at most five identities and never invokes AI.
- **SEARCH-B11** The header launcher is a rounded pill at the start of the header, after the page title
  (right in Arabic, left in English): icon + label + `⌘K` hint on desktop. On mobile it is the icon
  alone, at the header's end. It is never a second text input above the list's own search field.
- **SEARCH-B12** When opened over an entity list, a separate button above results offers *"Search in {Module} for
  '{query}'"* — choosing it closes the palette and filters that list in place. Enter in the search field always targets the selected record. From a list's
  no-matches state, the reader can hand their phrase over into the global palette.
- **SEARCH-B13** PostgreSQL `pgvector` readiness (#187 Stage 1): the Compose, CI, E2E and image
  smoke-test stacks use `pgvector/pgvector:pg19`, and migrations enable the `vector` extension only
  when the PostgreSQL server makes it available (`pg_available_extensions`). Existing installations
  still running stock `postgres:19` upgrade via `ADMIN-B56`, boot cleanly, and continue serving
  lexical `search_text` search until PostgreSQL is switched to `pgvector/pgvector:pg19`. The updater
  replaces only the app's image, never the database's, so on such a server `/admin/ai` names the image
  to use and the command to run; once the server ships `pgvector`, approving semantic search enables
  the extension and creates its tables. Restoring a
  backup (`ADMIN-B78`) preserves `vector` when present and re-enables it whenever the target server
  provides it.
- **SEARCH-B14** Hybrid semantic search & progressive palette (#187 Stage 4): when AI, semantic
  search, `pgvector`, an approved embedding destination/model, and viewer AI access (`AI-B14`) are
  active and the normalized query is at least 3 characters, `GET /search` embeds the query with a
  pre-reserved `embedding_search` budget (`AI-B04`), 24-hour cache (settling `0` micros on hit),
  and 2-second timeout. Each module runs exact cosine search against its companion table under the
  same row-level visibility and `::live()` policies (aggregating `note_chunks` by `MIN(distance)`),
  fuses up to 15 lexical and semantic candidates per module using global reciprocal rank fusion within evidence tiers, and silently degrades to lexical search on disable, refusal, budget
  exhaustion, or provider failure without marking any module unavailable. The `⌘K` palette sends
  instant keyword search at 200 ms (`mode=keyword`), upgrades via `mode=hybrid` at 500 ms when
  semantic search is active, cancels stale requests, and preserves the keyboard-selected row by
  stable identity so pressing `Enter` never jumps onto a late-arriving hit. If a selected
  record disappears, require a fresh selection. A vector query failure preserves successful
  keyword results from that same module.

- **SEARCH-B15** Without text reranking, hybrid and semantic searches keep at most five semantic-only suggestions across
  the workspace, selected before module fusion. Suggestions must clear
  the provider’s retrieval floor by at least 0.02 and fall within 0.10 of the best visible similarity.
  No suggestions are required. Keyword candidates remain eligible regardless of similarity and
  do not count against the five suggestions. Within the same 0.10 band, semantic evidence can
  still boost those keyword candidates through rank fusion. Existing module and response limits apply.

- **SEARCH-B16** Order eligible suggestions by distance with a stable identity tie-breaker.
  Identical titles and identical distances in the same module occupy one suggestion slot.
  Distinct direct records keep their own rows.
- **SEARCH-B17** After separate text approval (AI-B16), hybrid search can expand a query with
  up to two Arabic or English translations. Search them as normalized literal phrases through
  the existing permission checks. Combine translated results with the nearest visible vector
  candidates, including candidates below the ordinary similarity cutoff. The primary text model
  may choose only indices from this bounded list. Keep direct matches first. An empty selection
  means no related results. A timeout, refused budget, duplicate or invalid index or malformed response falls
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
  after a changed query or a closed palette. Preserve server order across modules within each section.
  Keep direct results on malformed hybrid responses and clear them on explicit access denial.

- **SEARCH-B20** Sample tasks index the actual title and description at creation. The repair
  migration recalculates stale task search text with the same normalization as ordinary edits,
  leaving record contents, revisions and timestamps unchanged.
- **SEARCH-B21** Apply the same relevance cutoff across scripts. A weaker opposite-script result
  receives no automatic promotion. Skip query AI for single tokens containing ASCII digits.
- **SEARCH-B22** A secondary Arabic form handles articles and attached prepositions, variants of
  hamza and feminine endings, selected suffixes and bounded plural patterns. Keep exact spelling
  ahead of normalized alternatives. Match all terms for reordered queries. Test both directions
  and negative pairs with `cargo test --test suite search_b22_ar`.
- **SEARCH-B23** Use a weighted simple PostgreSQL text vector on existing search text. When no
  direct result exists, look for single Latin words of 5–32 letters, matching every one-edit
  spelling below 8 letters and shared trigrams from 8, accepting at most one insertion, deletion, substitution or adjacent transposition. Prioritize
  original spellings and reordered titles before the 15-row candidate limit, including
  competing sets of 25, 50 and 100 rows. Test identifiers, escaped inputs, ordering and caps with `cargo test --test suite search_b23`.
  Word forms in a title rank above body matches in the database too, before the 15-row limit.
- **SEARCH-B24** Maintain selection by identity and keep the direct result order through both
  palette passes. Check `resources/js/layouts/search-palette.test.tsx` and `e2e/shell.spec.ts`.
- **SEARCH-B25** Run the isolated fixture replay and PostgreSQL load tests described in the
  [evaluation report](search-evaluation.md). The report links the individual queries, query
  plans, optional model experiments and 93-case matrix.
- **SEARCH-B26** Numbers typed in Arabic-Indic, Persian or Western digits find each other. A
  forward migration rebuilds the search text of records that hold native digits, leaving revisions
  and timestamps unchanged. An excerpt shows the match even after vowel-marked text.
- **SEARCH-B27** With AI-B20 approval, keyword and hybrid search match normalized Arabic
  and English aliases without query translation or text reranking. Require all terms in one
  generated phrase. Preserve original fields, identifiers, direct matches, module permissions,
  live viewer scope and parent checks. Keywords count while the indexed text is unchanged, so completing
  or snoozing a record keeps them. Mark additional results as related and show
  only source content. Queries with fewer than three characters and compact numeric identifiers
  skip aliases. In this mode vectors reinforce matches. Only if there are no text matches
  can a single vector-only result enter, with a minimum 0.04 lead over the runner-up or
  the model cutoff when there is no runner-up. This heuristic needs held-out calibration.
  Search remains usable with an empty or partially built index. See the
  `search_b27_ai_b20_*` tests for all six record types, consent revocation, malformed output,
  permission changes, stale revisions and deleted records.
- **SEARCH-B28** Results are easy to tell apart at a glance. Every word that holds a typed term
  of two or more characters is marked with a tinted background in titles and excerpts; the rest of
  the title keeps full contrast. When
  the loaded results span more than one module, filters (All plus one per module, each with
  its loaded count) narrow them in place without another request; a new phrase clears the filter.
  Related and recent rows name their type at the end of the row. Recent rows read as past: a
  history icon and a muted title until the row is selected. Titles and excerpts in the other
  script keep their own reading direction but align to the row's start edge. `⌘Enter` /
  `Ctrl+Enter`, a modified click or a middle click opens a result in a new tab, records it as
  recent and keeps the palette open.
- **SEARCH-B29** New tab is the only secondary action on each result and recent record.
  It keeps search open. Show it on the selected row, on hover or keyboard focus, and on every
  row for touch. The desktop footer shows the new-tab shortcut.
- **SEARCH-B30** Use a single list on desktop and mobile. Show Best matches before Related
  results. Each row includes the title, record type, available subtitle and up to two lines of the
  matching passage. A click or tap opens the record directly.
- **SEARCH-B31** After opening a record in the same tab, reopening search in the same signed-in
  shell repeats the phrase and restores its filter, expanded state and selection by identity.
  Fetch fresh results. Do not persist the phrase or summaries in browser storage. Dismissing
  the palette, changing users or reloading the page clears the search.
- **SEARCH-B32** Direct, related and recent rows display a color-coded pill with a singular
  localized record type opposite the text, aligned left in Arabic and right in English.
  This pill replaces the repeated module icon. Recent records retain their history icon.
  Decisions and committees have separate labels even though they share one module filter.

- **SEARCH-B33** Highlight whole words in titles, excerpts and text subtitles while preserving
  the original spelling and Arabic joining. When translated search reranks a hit, its optional
  `highlights` array contains only normalized words visible in that record that match a translation.
  Never return raw aliases or model replies. The palette marks only typed words and those
  `highlights`; it guesses no translations. Similarity alone does not mark words. Highlighting does not change retrieval or order.

## Deployment

Apply the forward migration `2026_12_27_120000_index_search_terms` with `laravel migrate --force`
before routing traffic to the new version. It creates two versioned immutable SQL functions
and builds six expression GIN indexes concurrently. Existing rows enter the indexes during
construction. The migration drops each index before building it, so running it again after an
interrupted build leaves no invalid index behind. `2026_12_27_130000_repair_native_digits` then
rebuilds stored search text that lost its digits. Writes update the same expressions automatically. Allow space for the new indexes
and monitor `pg_stat_progress_create_index`. Keep the previous application image
available for rollback. Keyword search requires PostgreSQL and the existing pg_trgm extension.
The optional vector migration and embedding backfill follow SEARCH-B13 and AI-B15.

Apply `2026_12_27_140000_create_search_aliases` and restart web, scheduler and queue workers.
This forward migration creates an empty companion table, a GIN index and a source view. It
does not call a provider or rewrite source records. No new service is required. The index
uses the existing semantic search controls and requires [separate approval](ai.md#optional-bilingual-keyword-indexing).
The embedding planner schedules a keyword pass after edits. Approval queues a backfill in
groups of 24. The 15-minute reconciliation sweep catches missed work, removes orphaned rows
and retries unusable replies after a minimum of ten minutes, up to three attempts per input. A refused
call (rate limit, rejected key, overloaded server or refused connection) waits the same ten minutes and uses no
attempt. Records already queued, up to 24, are still tried once each. The next group is not queued if the last of them fails. A timeout may be billed, so it uses one, even when an outage caused it. Unchanged
input hashes reuse keywords across revisions. A changed source or versioned model profile
requires fresh keywords. If progress stalls, check worker health, consent, pricing and both
caps. After repeated failures, correct the provider or input before approving a rebuild.
Turning indexing off and back on rebuilds every eligible record and may incur charges again.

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
