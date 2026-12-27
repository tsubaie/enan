# Search evaluation for issue 192

## Release decision

Keep the changes in draft pending qualification. Keep the new model experiments offline.
Neither experiment met the held-out targets. The production embedding and separately approved
chat paths retain their existing provider configuration. The current search defaults remain
keyword-first with AI off.

## Reproducing the HTTP runs

Use isolated test databases with PostgreSQL 19 and pgvector. The Laravel test creates the
fixture at noon UTC on 27 December 2026. It freezes time, uses the domain write paths, checks
restricted markers, indexes with a fake and runs each mode separately. The baseline used
`6f4d169` on top of `81299b5`. The comparison includes the short-code fix and embedding destination rechecks. The replay has 75 queries per mode and
one designated target per positive query. Inspect the [225 ordered results](search-replay.csv).
The synthetic data includes two records sharing a title. The replay measures the designated
key even when other records are relevant. It does not measure comprehensive precision.

```sh
cargo test --test suite search::
cargo test --test suite search_b22_evaluation -- --nocapture > /tmp/search-fixture
cargo test --test suite search_b25_load -- --ignored --nocapture > /tmp/search-load
```

| Mode | Lexical targets in top three | All checks | p50 ms | p95 ms | AI reservations | Simulated cost in microdollars |
| --- | --- | --- | --- | --- | --- | --- |
| Keyword | 31/46 → 46/46 | 43/75 → 58/75 | 5.1 → 6.8 | 6.7 → 11.3 | 0 → 0 | 0 → 0 |
| Hybrid with fake vectors | 31/46 → 46/46 | 43/75 → 58/75 | 16.8 → 26.3 | 20.5 → 30.8 | 70 → 64 | 63 → 59 |
| Chat with fake vectors and scripted empty selections | 31/46 → 46/46 | 43/75 → 58/75 | 22.4 → 34.9 | 24.2 → 40.2 | 141 → 129 | 568 → 520 |

All four valid reference lookups returned the right first record. All ten empty-result controls
passed. No restricted IDs appeared in the replay. The 17 remaining misses include cross-language
queries and mixed-script constraints. The scripted runs measure application overhead and accounting.
Actual provider spending was zero. They cannot establish hosted model quality, end-to-end hybrid
latency or the absence of exposure under all races.

The replay runs in ordinary CI. It fails on any missed lexical target, misplaced exact
reference, nonempty negative control, forbidden task, private marker, unexpected keyword AI
reservation or fewer than the 58 established successes in any mode. The remaining bilingual
positives are reported individually. Simulated AI cannot satisfy real-model qualification.

## PostgreSQL load

The initial [query plans and samples](search-plans.txt) cover a single searcher, three sets of 100 HTTP
requests per size and scope, one task-heavy corpus and five queries. The test inserts synthetic
rows in bulk for scale. The single-viewer results use a warm application and do not cover
concurrency or cold caches. The single-viewer p95 met the 50 ms target at each size.

| Tasks | Broad p95 range, ms | Scoped p95 range, ms |
| --- | --- | --- |
| 1,000 | 10.7–11.2 | 8.5–9.0 |
| 10,000 | 13.0–15.3 | 8.0–9.4 |
| 100,000 | 21.5–22.2 | 11.9–12.4 |

At 100k, the short code used the token index after the fix, reducing the plan from about
201 ms to 0.100 ms. The planner chose a sequential scan for the typo probe. Case-sensitive comparisons on already folded Latin text reduced the 100k broad-view p95 from about 98 ms to 22 ms. The five per-query means are listed in request order in the load output. Reordered terms
used both GIN indexes. Run with 10 and 25 independent authenticated clients and cold caches on
a disposable workspace before making a deployment latency claim.

### Concurrent HTTP measurements after the review

Run `scripts/build/search-load.sh` for a disposable production-mode app, PostgreSQL 19
and Redis. To reuse a local image set `SEARCH_LOAD_IMAGE` to its tag. The script loads
1,000, 10,000 and 100,000 synthetic tasks in stages, runs VACUUM ANALYZE, and checks a
restricted marker at each scope. It uses a member who can see all records or one percent
of tasks and a fixed shuffle of five queries. Each cell reports the p95 range in ms for
three repeats of 100 requests each. The first search per scope and size is timed separately.
All 5,400 timed requests returned HTTP 200 with the expected presence or absence of results,
and zero unavailable modules. [Per-run p50, p95 and p99](search-load.csv).

| Tasks | Scope | First ms | 1 concurrent | 10 concurrent | 25 concurrent |
| --- | --- | --- | --- | --- | --- |
| 1,000 | all | 20.26 | 3.8–5.4 | 11.3–22.4 | 23.8–53.1 |
| 1,000 | own | 13.08 | 1.4–3.4 | 8.0–14.0 | 21.5–38.9 |
| 10,000 | all | 14.13 | 3.6–5.9 | 11.0–14.0 | 23.0–35.9 |
| 10,000 | own | 12.41 | 1.5–4.2 | 7.5–12.2 | 18.7–30.5 |
| 100,000 | all | 13.2 | 15.9–17.0 | 20.5–25.4 | 36.8–42.4 |
| 100,000 | own | 14.84 | 3.8–5.4 | 9.8–15.6 | 22.9–37.3 |

These are client measurements with one signed-in session and concurrent requests, including
HTTP overhead. First requests follow sign-in and fixture preparation. They do not establish
cold-cache latency or the behavior of independent sessions. The Rust load test also exercises
concurrent requests but they share a single database transaction. In that test broad p95
reached 284 and 673 ms at 10 and 25 in flight. In a separate initial Docker run before
vacuuming the bulk insert, 100k broad p95 reached 79, 106 and 180 ms. The builds and
machine loads differed, so the improvement cannot be attributed to vacuum alone.

## Offline model experiments

Run the synthetic replay above first. Install Python packages `numpy`, `onnxruntime`,
`tokenizers==0.22.2` and `sentencepiece` in a separate environment. Use four folders under
a local weights directory. Download these files from the named model repositories. Record
the resolved revisions and hashes before comparing future runs.

- `embed` uses [multilingual-e5-small](https://huggingface.co/intfloat/multilingual-e5-small/tree/main/onnx)
  with `tokenizer.json` and `onnx/model_qint8_avx512_vnni.onnx`.
- `rank` uses [mmarco-mMiniLMv2](https://huggingface.co/cross-encoder/mmarco-mMiniLMv2-L12-H384-v1/tree/main/onnx)
  with `tokenizer.json` and `onnx/model_quint8_avx2.onnx`.
- `en-ar` and `ar-en` use the respective [Marian English to Arabic](https://huggingface.co/onnx-community/opus-mt-en-ar/tree/main/onnx)
  and [Arabic to English](https://huggingface.co/onnx-community/opus-mt-ar-en/tree/main/onnx)
  quantized encoder and decoder ONNX files, `config.json`, and the original Helsinki-NLP
  `source.spm`, `target.spm` and `vocab.json`. Place the files directly inside each folder.

```sh
python3 tests/suite/search/models.py /tmp/search-fixture /tmp/search-weights > /tmp/search-models
python3 tests/suite/search/report.py /tmp/search-models
```

The initial [model results](search-models.csv) record candidate keys, selected keys and timings.
The initial experiment used separate synthetic data and a 384-dimensional CPU model. It does not
alter the application's 1,024-dimensional embedding slot. It evaluates local token overlap,
passage-level cosine scores, translation aliases and raw cross-encoder logits. The script
hashes source text and writes separate alias records. It checks the tuning set for a threshold
that maximizes target recovery plus empty controls, then favors fewer extra hits. Thresholds
are specific to these models. The test uses 20 held-out topics with two queries each and eight
negative queries. The tuning set includes 19 positive inputs and five negatives. The original fixture
had fewer than 25 documents, so all three requested pool sizes admitted all targets.
A separate scripted B18 check puts a target at positions 26 and 51. At 26 the 25-record pool misses, while 50 and 100 recover it. At 51 only the 100-record pool recovers it. This checks admission and scoring logic in the harness. Production retrieval still uses its existing 15-per-module pool.

| Local configuration | Arabic → English recall@5 | English → Arabic recall@5 | Empty controls | Held-out p95 ms |
| --- | --- | --- | --- | --- |
| Embeddings | 15/20 | 16/20 | 2/8 | 32.1 |
| Embeddings with aliases | 15/20 | 16/20 | 2/8 | 32.1 |
| Cross-encoder | 11/20 | 14/20 | 8/8 | 189.1 |
| Cross-encoder with aliases | 12/20 | 14/20 | 8/8 | 148.2 |

Local alias generation took about 4 seconds for 42 records. The embedding cutoff was 0.79583
and the cross-encoder logit cutoff was −1.19919. The reranker found the center passage but
missed performance. Neither recovered the designated budget task reliably. These measurements
include local inference only. The 90% bidirectional recall target and 95% negative target must
both pass before activation. No hosted API was called. Actual service cost was zero.

### Expanded comparison

The current scripts add 100 workplace distractors to each split and expand held-out negative
controls from eight to twenty. Run the commands above once for each embedding folder. For the
second run replace the small model and tokenizer with the matching files from
[multilingual-e5-large](https://huggingface.co/intfloat/multilingual-e5-large/tree/main/onnx).
Each split uses the same distractors. Held-out topics and evaluation queries stay separate
from threshold selection. The large model uses 1,024 dimensions. Both runs use local CPU
inference. No hosted request or paid service is involved.

Use `python3 tests/suite/search/report.py /tmp/search-models --csv` to print RESULT rows,
or pass `--qualify` to exit unsuccessfully when no configuration meets both directional recall
targets, the negative control target and the local 400 ms p95 ceiling. Passing that check
would still require end-to-end latency, governance and cost validation.

[All 24 configurations](search-expanded.csv) missed at least one target. At 25 candidates,
the large model admitted 39 of 40 targets. The tuned cutoff retained 15/20 Arabic queries
and 13/20 English queries in the top five and rejected 15/20 negatives. The cross-encoder
rejected all 20 negatives but retained only 11/20 and 15/20. At 50 and 100 candidates the
large model admitted all 40 targets and still missed recall. The small model admitted 37/40
at 25. These results separate candidate recall from final selection. Tuning on a small set
was sensitive to competing records. Keep the additional models offline.

For a future hosted evaluation, Cohere v2 uses a bearer token and a single POST to
`/v2/rerank` with model, query and document strings. Validate returned indices and scores.
Budget per search using the current contracted price and check billed units. The local TEI
route accepts a query and texts at `/rerank`. Check its deployed model, authentication,
maximum batch and score direction independently. The local experiment used ONNX directly.
Neither endpoint has production approval. [Cohere API](https://docs.cohere.com/v2/reference/rerank),
[Cohere pricing](https://docs.cohere.com/docs/how-does-cohere-pricing-work),
[TEI guide](https://huggingface.co/docs/text-embeddings-inference/en/quick_tour).

## Traceability

The matrix maps each scenario to its closest check. Each check covers part of the scenario. Use the [issue's full input and override instructions](https://github.com/tsubaie/enan/issues/192)
for remaining steps. Each entry identifies a test location. Full acceptance requires all the associated steps.

- **Replay** uses `tests/suite/search/evaluation.rs` and `queries.json`.
- **Lexical** uses `tests/suite/search/lexical.rs` and the replay. Arabic pair tests use
  isolated note titles. Repeat across the other modules and with distractors.
- **Model** uses the local scripts and the replay. Run missing fixture overrides separately.
- **Semantic** uses `tests/suite/search.rs` and related governance tests. Repeat with live
  revocations, failures and cache variations for full security qualification.
- **Palette** uses both SearchPalette component and layout tests.
- **Browser** uses the keyboard and touch checks in `e2e/shell.spec.ts` and reload in `e2e/records.spec.ts`.
- **Index** uses `tests/suite/embeddings.rs`, renderer tests and the isolated image smoke script.
- **Manual** means the full scenario remains open. Optional integration tests require an
  approved implementation. For B18, place the relevant note behind 25 and then 50 distinct
  records and compare candidate membership at all three sizes before scoring.

| ID | Check | Focus |
| --- | --- | --- |
| L01 | Replay | Code and zero calls |
| L02 | Replay | Missing code |
| L03 | Replay | Ordered API hits |
| L04 | Replay | Ordered API hits |
| L05 | Replay | Ordered API hits |
| L06 | Replay | Ordered API hits |
| L07 | Replay | Check passage |
| L08 | Replay | Ordered API hits |
| L09 | Replay | Spelling priority |
| L10 | Lexical | Hamza pairs |
| L11 | Lexical | Both directions |
| L12 | Lexical | Initial letters |
| L13 | Replay | Name and role |
| L14 | Replay | Contact and organization |
| L15 | Replay | Repeat after detach |
| L16 | Replay | Check parent link |
| L17 | Replay | Single edit |
| L18 | Replay | No provider |
| L19 | Lexical | Escaped wildcards |
| L20 | Lexical | Title vs body |
| L21 | Lexical | Three direct notes |
| L22 | Lexical | Status and recency need separate verification |
| L23 | Replay | Distinct IDs and duplicate suggestions |
| L24 | Lexical | Limits and repeats |
| AR01 | Lexical | اللجنة المالية ← المالية، الماليه، مالية، ماليه |
| AR02 | Lexical | اللجنة المالية ← مالي، المالي |
| AR03 | Lexical | اللجنة المالية ← الماليّة، اَلْمَالِيَّة، المــالية |
| AR04 | Lexical | اللجنة المالية ← والمالية، بالمالية، للمالية، وبالمالية، وللماليه |
| AR05 | Lexical | اللجنة المالية ← اللجنه الماليه، لجنة ماليه، الماليه لجنه، لجنه ماليه |
| AR06 | Lexical | تقرير ← التقرير، تقارير، التقارير، والتقارير |
| AR07 | Lexical | قرار ← القرار، قرارات، القرارات، بالقرارات |
| AR08 | Lexical | استراتيجية ← الاستراتيجية، إستراتيجية، استراتيجي، استراتيجيات، الاستراتيجيات |
| AR09 | Lexical | أداء ← اداء، الأداء، الاداء، والأداء |
| AR10 | Lexical | موظف ← الموظف، موظفين، الموظفون، موظفة، الموظفات |
| AR11 | Lexical | اجتماع ← الاجتماع، اجتماعات، الاجتماعات، للاجتماعات |
| AR12 | Lexical | إدارة ← ادارة، الإدارة، الإدارات، إداري |
| AR13 | Lexical | ميزانية ← الميزانية، ميزانيه، ميزانيات، الميزانيات، وبالميزانيه |
| AR14 | Lexical | مشروع ← المشروع، مشاريع، المشاريع، المشروعات |
| AR15 | Lexical | Six exact titles |
| AR16 | Lexical | False positives |
| AR17 | Lexical | Names and reference |
| AR18 | Lexical | Repeat each field after removal |
| AR19 | Lexical | Partial title excluded |
| AR20 | Manual | Check context changes with real model |
| B01 | Model | N1 and passage |
| B02 | Model | N1 strategy paragraph |
| B03 | Model | T1 plus direct N3 |
| B04 | Model | Remove N3, T2 and K1 |
| B05 | Model | Isolate N3, T1 and T2 |
| B06 | Model | N2 and T10 |
| B07 | Model | T10 vendor renewal |
| B08 | Model | T3 and private exclusions |
| B09 | Model | C1, K2 and D1 |
| B10 | Model | Check mixed constraints |
| B11 | Model | N5 buried passage |
| B12 | Model | Add repeated chunks and second note |
| B13 | Model | Five negative inputs |
| B14 | Manual | Isolate T4–T9 |
| B15 | Manual | Pin exact title |
| B16 | Semantic | Margin and relative band |
| B17 | Semantic | Boundary and model switch |
| B18 | Model | Inject positions 26 and 51 |
| U01 | Browser | Debounce and shortcuts |
| U02 | Palette | Selection by identity |
| U03 | Palette | Inverted replies |
| U04 | Browser | Escape and reopen |
| U05 | Palette | Expand and collapse |
| U06 | Palette | Malformed and delayed failure |
| U07 | Palette | Scope action |
| U08 | Palette, Browser | Resolve recent identities, clear and reload |
| U09 | Browser | RTL and phone smoke |
| S01 | Semantic | Guest, inactive and failed scope |
| S02 | Replay | Restricted markers |
| S03 | Lexical | Hidden crowding |
| S04 | Semantic | Live parent |
| S05 | Semantic | Revoke ownership and participation at reservation, edit records, delete parent, deactivate account or revoke text approval at settlement |
| S06 | Semantic | Delete, restore and edit |
| S07 | Manual | Proposal approval |
| S08 | Semantic | AI denial and fallback |
| S09 | Semantic | Local-only and approval |
| S10 | Semantic | Budget and race |
| S11 | Semantic | Independent failures |
| S12 | Semantic | Invalid batch and empty result |
| S13 | Semantic | Untrusted text and logs |
| S14 | Semantic | Cache and authorization changes |
| I01 | Index | Populated upgrade and stock PostgreSQL |
| I02 | Index | Stale write and retries |
| I03 | Manual | Alias lifecycle |
| I04 | Manual | Opt-out |
| I05 | Manual | One batch and identifier skip |
| I06 | Index | Restore and rebuild |
| I07 | Manual | Rerank credentials and access |
| I08 | Index | Unicode and interrupted replacement |
