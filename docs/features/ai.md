# Feature: Reviewed AI assistance

**Status:** Stage 1 (AI foundation: AI-B01–B04, AI-B10–B14), Stage 2 (Editable note improvements: AI-B05–B06), and Stage 3 (Suggestions, dependencies and explicit approval: AI-B07–B09) implemented under the [single AI and voice implementation plan in #170](https://github.com/tsubaie/enan/issues/170). [Voice capture](voice.md) supplies private transcripts. Autonomous writes are out of scope.

Laravel Rust 0.5 is enabled with its `ai` feature. All AI provider API keys are stored encrypted inside `ai_providers` in the application (never read from `.env`), attempts and cost accounting live in `ai_runs` and `ai_budget_months`, and editable suggestions will live in `ai_proposals`. Budget admission runs before the first paid request. Use the existing authorized domain actions for every approved mutation.

Each planned test uses its requirement ID. HTTP and job tests use isolated PostgreSQL and fakes. Provider qualification uses separate synthetic fixtures.

| ID | Requirement | Planned test |
| --- | --- | --- |
| AI-B01 | Off by default. Hide member entry points and return 404 for member AI routes. Administrators can configure and re-enable AI. Health checks make no AI requests. | HTTP and component tests for guest, member and admin, including off → on → off. |
| AI-B02 | A provider is connected once, with one key and endpoint, and is saved only after it accepts them. Text and speech models are then chosen independently: a connected provider first, then one of its models, which saves. Removing a provider removes the models chosen from it. Preserve encrypted keys only for the same provider and endpoint. Never forward a saved or environment key to a replacement endpoint. Validate destinations on test and use, refuse redirects, and restrict private endpoints to explicitly trusted deployments. | HTTP fake records the destination after endpoint replacement, including blank-key submission and redirect. Assert no secret in props or history. |
| AI-B03 | Show destinations for audio, text and workspace context. Allow only approved destinations. Local-only applies to every stage. Failover requires opt-in, which is choosing a backup model. Recheck active membership, scope, settings and approved destination before every attempt. Stop further calls on disable, discard late results and require renewed consent for changed destinations. | Job tests simulate local failure, account revocation, disabled AI, changed destination and stale completion. Assert zero unauthorized requests. |
| AI-B04 | Atomically reserve the bounded maximum cost in integer micro-dollars against the workspace month before enqueue or synchronous use. Include retries and fallback. Warn at 80%. Settle once per attempt and release unused funds. Hold uncertain charges for reconciliation. A paid model without a verified price is reserved and settled at a deliberately high estimate, so the cap still holds; Administration labels it. | Race independent connections for the last reservation. Replay success, cancellation, timeout and month rollover with a controlled clock. |
| AI-B05 | Flush the note save queue before generating. Bind to the saved revision. Offer editable preview, original and changes. Apply or append only complete output against an unchanged draft and server revision. Discard leaves the note unchanged. | Component and HTTP tests for NOTES-B24, partial stream, local typing and concurrent edits. |
| AI-B06 | Resolve participant changes on the server with NOTES-B08 rules. Show access changes and require confirmation. Content-only editors cannot change participants through AI, suggest tags or create linked tasks. | Test translation, longest-name matches, hidden notes, content-only participants and an attempted direct submission. |
| AI-B07 | Ground minutes, deadlines, figures and owners in source passages. Keep proposals distinct from decisions. Accept body, tags and tasks independently. Enforce the existing tag rules. A promoted action has one completion state via its linked task. | Bilingual fixtures include tentative decisions, missing owners, existing tasks, legacy tags and duplicate casing. Check NOTES-B09 and NOTES-B25 together. |
| AI-B08 | Preserve approved results on re-draft. Reject stale runs, missing or cyclic dependencies and cross-run references. Explicitly resolve a selected child whose parent is unselected. | Direct action tests cover delayed completion, partial review and dismissed parent. |
| AI-B09 | Lock selected proposals consistently. Recheck live ownership, visibility, policies, revisions and typed input. Commit results, IDs and audit entries atomically. Deliver events after commit. Replayed approvals return the same IDs. | Concurrent HTTP approval, lost response, invalid second item, role change and rollback tests. Verify one mutation and one event. |
| AI-B10 | Use opaque job IDs. Keep prompts, audio, transcripts, credentials and upstream bodies out of operational logs, failed jobs and usage records. Keep normal authorized history for approved domain changes only. Exclude secrets and drafts from admin export. | Inspect serialized jobs, failure paths, audit visibility and export for synthetic sentinel values. |
| AI-B11 | Administration lists the models each connected provider offers, read with its saved key and kept for a day. The chosen provider's recommended models come first. Retired models are left out and upcoming retirement dates are shown. Built-in verified models supply prices and capabilities and stand in while a list is unavailable; an unverified model gets no extra capability. Only self-hosted endpoints accept a typed model ID. Nothing is listed externally under local-only. | HTTP test with a faked provider list, cache reuse and failure; component test for retired and estimated models. |
| AI-B12 | While AI is on, a daily job puts a line in each active administrator's bell when a selected hosted model retires within 60 days or its provider no longer lists it, again every 14 days until another is chosen, and reads it once the choice changes. A provider that cannot be listed warns of nothing. | Job test run twice against a faked list, then a model change. |
| AI-B13 | Each active administrator gets one bell line per month when spending, held money included, reaches the warning level, and one when the monthly limit first refuses a call. Members get none. Email stays off unless the workspace turns it on. | Reserve past the warning level twice and past the limit twice. Count the lines. |
| AI-B14 | An administrator chooses who may use AI while it is on: everyone (the default), administrators only, or selected members. Administrators always may. A member who may not sees no AI entry points, gets 404 from member AI routes, and is refused before any attempt, checked against the live setting. | HTTP test of each choice for a listed and an unlisted member; component test of the member list. |
| AI-B15 | Semantic search & embeddings (#187 Stages 2–3): single `embedding_primary` slot supporting OpenAI, Gemini, OpenRouter, Ollama, and OpenAI-compatible providers (Anthropic and ElevenLabs excluded). Connection tests verify the model returns 1,024-dimension vectors (`dimension_mismatch` otherwise) and settle cost via `ai_runs`. Semantic search stays behind its own off-by-default toggle under `/admin/ai`, requiring `pgvector`, a usable embedding slot, and explicit approval of the destination, eligible live record counts (excluding voice captures, unapproved proposals, and trash), estimated initial backfill cost, and a dedicated backfill spending cap. Changing the destination or search model warns that eligible records will be re-indexed and requires renewed approval; disconnecting or removing the embedding slot disables semantic search. Administrators can pause, resume, and clear the index. Companion vector tables (`task_embeddings`, `note_chunks` with character offsets, `person_embeddings`, `committee_embeddings`, `committee_decision_embeddings`, `kpi_embeddings`) track `embedding_profile` and `content_hash`, are provisioned idempotently when `pgvector` is available, and are kept up to date via opaque ID-only dirty markers (`AI-B10`), pre-dispatch budget reservation (`AI-B04`), stale-write CAS, atomic chunk replacement, scheduled reconciliation, and `embeddings:backfill`. | HTTP, job, and unit tests in `tests/suite/admin_ai.rs`, `tests/suite/embeddings.rs` (using `ai::fake_embeddings()`), and `resources/js/pages/admin/Ai.test.tsx`. |
| AI-B16 | Search translation and ranking are off by default. An administrator approves the displayed primary text model and endpoint under Administration → AI → Search by meaning. The approval is separate from embedding consent, cannot be set with the generic settings editor, and does not authorize a backup destination. Disabling semantic search clears it. The same approval lets the note and voice planners read short passages from other notes the member can see (AI-B17), and the hint says so. Each eligible hybrid search may send the query for translation, then the query and up to 18 visible titles and short passages for ranking. Recheck active membership, viewer scope, AI access, local-only and the approved text target. Reserve and settle each attempt separately under the monthly cap as `search_expand` or `search_rerank`. Keep text out of usage and audit data. | HTTP tests in `tests/suite/search.rs` and component tests in `resources/js/pages/admin/Ai.test.tsx` cover consent, stale targets, scoped retrieval, budget records and revocation. |
| AI-B17 | Semantic retrieval for AI planners & duplicate warnings (#187 Stage 5): when semantic search is active and permitted for the caller (`AI-B14`, `AI-B15`), `NotePlannerAgent` and `VoicePlannerAgent` expose viewer-scoped `find_related_tasks`, `find_related_notes`, and `find_related_decisions` tools (`tools::similarity_search_using`), rechecking live membership, policy, visibility (`Task::directly_visible_to`, `Note::visible_to`, `Committee::visible_to`, live parent committee, `::live()`), and budget on every call. `find_related_notes` sends passages from other notes to the planning model, so it is offered only when the AI-B16 approval names that attempt's model and endpoint. A duplicate check that fails or fails keeps the drafts, and no new check starts after five seconds; a match stores only the record's id, and its title is read again for each viewer. Note and voice proposal grounding flags semantically matching existing open tasks and committee decisions with `possible_duplicate` warnings carrying the matching record references (`default_selected: false`), letting the reviewer open the existing record or choose to create one anyway. | Tests in `tests/suite/note_ai_proposals.rs`, `tests/suite/voice_inbox.rs`, `tests/suite/mcp_tools.rs`, and `resources/js/components/ai/ProposalReviewPanel.test.tsx`. |
| AI-B18 | Search checks the live embedding destination, model, user access and policy again before sending a reserved query and after settlement. It cancels unused reservations, discards late results after policy changes, checks source revisions on single-vector records and excludes dirty notes. Search reads consent and AI access directly from workspace settings. After budget reservation, revalidate all bounded ranking candidates against their live policies, parent visibility, revisions and display fields. Cancel without transmission if any changed. Recheck selected identities after ranking and on hybrid fallback. The database and provider do not share an atomic transaction. Revocations after dispatch cannot retract transmitted data. | `cargo test --test suite search::` and the restricted fixture replay in [the evaluation report](search-evaluation.md). |
| AI-B19 | The initial Marian and cross-encoder comparisons are synthetic experiments. Enable production use only after held-out improvements, budget and latency qualification, separate administrator approval and successful privacy checks. | Neither experiment qualified; see [the evaluation report](search-evaluation.md). |
| AI-B20 | Bilingual keyword indexing requires separate workspace approval for the primary text model and endpoint. The generic settings editor cannot grant it. Keep it off by default. Apply both spending caps, honor local-only mode and pause, and check the live destination and input again before sending. Use one record per request and only opaque identifiers in jobs. The usage capability is `search_alias_index`. Do not include generated phrases or source text in audit or usage records. | `search_b27_ai_b20_*` in `tests/suite/search.rs` and AI-B20 in `resources/js/pages/admin/Ai.test.tsx`. |
| AI-B21 | Optional Cohere Rerank 4 Fast requires separate approval for the verified OpenRouter connection at its default HTTPS endpoint and the exact model. Only run with live semantic access. Never use an external reranker in local-only mode. Recheck the workspace, account, current records and permissions after reserving money and after receiving scores. Keep prompts and documents out of logs. | `search_b28_ai_b21_*` in `tests/suite/search/rerank.rs` and AI-B21 in `resources/js/pages/admin/Ai.test.tsx`. |

## Search configuration

Under Administration → AI, connect an embedding provider and select a supported 1,024-dimensional
model. Verify the destination and estimated backfill cost, set the monthly and backfill caps,
choose member access, then approve Search by meaning. For a private deployment use a trusted
local endpoint and local-only mode. Check indexing progress and run `laravel embeddings:backfill`
for an approved rebuild. The optional primary text comparison has its own consent and can add
two requests per eligible query. Leave that approval unset for embedding-only search. Disable
semantic search to return to keyword-only behavior. The earlier offline cross-encoder experiment is separate from AI-B21.

When an approved index has missing records but no pending batch, the status reads **Waiting to
index**. Choose **Index missing records** to dispatch the existing backfill with the current
approval. Paused indexes use **Resume**. Clearing the index removes pending markers. The
scheduled reconciliation process can pick up 24 missing records every 15 minutes. Pause
indexing first if the index should stay empty. See `ai_b15_cleared_index_waits_until_a_backfill_is_requested`
and the AI-B15 component test.

### Optional bilingual keyword indexing

For an isolated trial, select a priced primary text model or a trusted local model. Check the
text destination and both spending caps before enabling **Index Arabic and English keywords**
under **Search by meaning**. The count and cost estimate for embedding backfill do not include
text generation. Existing and changed records can each incur a text request. Two additional
attempts are possible for invalid output or provider failure. Both the monthly and semantic
backfill caps cover keyword generation, including incremental updates. Review usage under
`search_alias_index`. Keep this option off for production until the chosen model passes the
held-out quality, privacy, cost and latency checks in AI-B19.

Approval covers up to 1,200 characters per live record across the workspace, including private
records. Inputs are task title and description, note title and body, person name, display name,
role and organization, committee name and description, decision title and rationale, or KPI
name, category and notes. No linked records, dedicated person contact fields or private person
notes are included. Free text may contain personal information. Generated terms are sensitive
derived data stored in PostgreSQL and included in database backups.

While enabled, searches skip the two live text calls even during backfill. Hybrid search can
still send a query for embedding. AI-B16 remains independent for proposal drafting. Turning
keyword indexing off deletes the generated terms and restores any previously approved live
refinement. To avoid live text calls in both modes, turn off AI-B16 too. Disabling semantic
search or replacing the primary text model clears keyword approval. Reapprove after changing
destinations. See [SEARCH-B27](search.md) for deployment and recovery.


### Optional Cohere reranking

For a trial, verify OpenRouter under **Administration → AI**. Enable semantic search with
an approved embedding model and choose **Rank related results with Cohere Rerank 4 Fast**.
Check that the key permits [cohere/rerank-4-fast](https://openrouter.ai/cohere/rerank-4-fast).
The [OpenRouter rerank API](https://openrouter.ai/docs/guides/overview/multimodal/rerank)
receives one normalized query and up to 12 candidate documents per eligible hybrid search.
Each document contains at most 160 title characters and 220 excerpt characters. Excerpts
can include sensitive record text. No application IDs or URLs are attached.

No migration, reindex, new credentials file or replacement embedding model is required.
The switch starts off. Disconnecting OpenRouter, changing its endpoint or disabling semantic
search revokes consent. Turning the switch off restores the previous search strategy.
Keyword indexing can stay enabled. When Cohere is enabled, live generative translation
and ranking are skipped. Permission to use note passages for proposals stays separate.

Usage appears as `search_cohere_rerank`. Reserve $0.0022 per search under the monthly cap.
Request a per-request price limit and no token fees. Settle the reported cost when available,
otherwise charge the reserved amount for a successful request. A network timeout can leave
a hold requiring review. On a 404 check the API key's model access and provider restrictions.
A denied budget, timeout, invalid ranking or unavailable provider preserves ordinary hybrid
results. No automatic provider substitution. See SEARCH-B28 for experimental limitations.
