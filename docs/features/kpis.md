# Feature: KPIs

**Status:** in progress. Delivered in one pull request: KPIS-I01, KPIS-I02, KPIS-I03, KPIS-B01, KPIS-B02, KPIS-B03, KPIS-B04, KPIS-B05, KPIS-B06, KPIS-B07, KPIS-B08, KPIS-B09, KPIS-B11, KPIS-B26, KPIS-B27, KPIS-B28, KPIS-B31, and the stored half of KPIS-B30 and KPIS-I04. A requirement is done only when its named test exists and passes. What waits for other modules is under [Out of scope](#out-of-scope).
**Owner:** `src/actions/kpis.rs`, `src/actions/objectives.rs`, `src/support/kpis.rs`, `src/models/kpi.rs`, `src/models/objective.rs`, `resources/js/pages/kpis`, `resources/js/pages/admin/Objectives.tsx`
**Source:** ported from the original Enan app's `docs/features/kpis.md`. Requirement ids are kept. The list and record behaviour is in [entity-pages.md](entity-pages.md).

## Purpose

The scorecard the workspace is steered by: objectives, the measures that serve them, dated readings and a target a period. It answers, for each measure, whether it is on target today, and says "no data" and "off target" as different answers.

## Vocabulary

| Field | Values |
|---|---|
| direction | `higher` (default), `lower`: which way is better |
| frequency | `monthly`, `quarterly` (default), `annual`: what a period is |
| unit | `count` (default), `percent`, `sar`, `usd`, `points` |
| status | `on_target`, `near_target`, `off_target`, `no_data`, `stale`, `no_target`: worked out on every read, never stored |
| view | `all` (default), `attention`, one a status, `trash` |
| sort | none (the workspace's own order), `attention` (the worst first within each objective, which keeps its heading), `status`, `name`, `change` |
| period | none (the effective period), `previous`, `next` |

## Data model

Four tables (migration `2026_12_06_000005_create_kpis_table`). Every one has a uuid `id`, timestamps, `deleted_at` and `deleted_op_id`.

| Table | Columns | Notes |
|---|---|---|
| `objectives` | `revision`, `name` string(500), `description` text null (kept from the original; no screen reads or writes it yet), `sort_order`, `created_by`, `updated_by` | index `(sort_order, id)` |
| `kpis` | `revision`, `name` string(500), `unit`, `direction`, `frequency` (each checked), `category` string(100) null, `objective_id` null, `owner_id` null (people), `notes` text null, `sort_order`, `reminders_enabled` default true, `search_text`, `created_by`, `updated_by` | `objective_id` and `owner_id` are set to null if the row they name is ever removed; a soft-deleted objective keeps its KPIs |
| `kpi_readings` | `revision`, `kpi_id`, `reading_date` date, `value` decimal(14,4), `note` string(2000) null, `created_by`, `updated_by` | unique `(kpi_id, reading_date)` among live rows (KPIS-I01) |
| `kpi_targets` | `kpi_id`, `year` 1900 to 2999, `period` 1 to 12, `target_value` decimal(14,4), `created_by` | unique `(kpi_id, year, period)` among live rows (KPIS-I02) |

## Invariants

| Id | Requirement |
|---|---|
| KPIS-I01 | One live reading a KPI a date. A second one for the date is refused as `duplicate` on `reading_date` until it is sent with `overwrite`, which replaces the value and the note. |
| KPIS-I02 | One live target a KPI a year a period. A target naming a period the KPI's cadence does not have is refused (`period_outside_cadence`), and one left behind by a change of cadence is never read. |
| KPIS-I03 | Deleting a KPI hides its readings and targets under the same operation id; restoring it reveals exactly those, and leaves a reading removed earlier where it was. In the trash the KPI is still read with what its deletion hid. |
| KPIS-I04 | The thresholds a ratio is banded by come from one function, `support::kpis::thresholds()`, which reads the workspace setting `kpis.status_thresholds` (ADMIN-B09) and falls back to the defaults (higher: on 0.99, near 0.85; lower: on 1.01, near 1.18). |

## Behaviours

| Id | Requirement |
|---|---|
| KPIS-B01 | **Status**, by `support::kpis::status`: no reading up to today is `no_data`; a reading more than one period behind is `stale` (while still showing its last logged figure); a reading one period behind carries forward and is scored against the target; no target is `no_target`; a target of zero, a reading of zero, or differing signs has no near band and is `on_target` or `off_target` by plain comparison; otherwise the ratio of reading to target (inverted when both are negative) is banded by the direction's thresholds. |
| KPIS-B02 | **Effective target**: the current period's, else the earliest future one, else none. The tile and the record name the period used. |
| KPIS-B03 | **Achievement**: reading over target when higher is better, target over reading when lower is; capped at 999 percent, the arc at 100; none when either is zero or negative. Card arcs and detail gauges use the same status colors as trend bars. The record's gauge reads the effective period and the one either side, each at its last logged reading up to that period against its own target. When the selected period has no target, the gauge's track stays empty, keeps `N/A` in the center, puts an inline "Set target" action in the target slot for editors (which opens Targets at that year and focuses that period's input), and explains why progress is unmeasured. |
| KPIS-B04 | **Change** is measured against the last reading of the previous period, not the reading before; none when that is zero or missing. Its ink follows the direction, not the sign. The record quotes the newest reading's note. |
| KPIS-B05 | **Trend**: a bar a period for the period's last reading (carrying forward the last logged reading into subsequent periods without one of their own), filled with each period’s performance color, full at the bottom and lighter towards the top like today's bar in Home's week, which stays constant on hover, slim and rounded at both ends like Home's week, faint gridlines, the targets as one smooth line in the text's own color (white in dark mode), with a dot a period, on the same scale and over the bars (broken where a period has no target); every period from the oldest reading or target, forward to the last planned period of this year, at most the latest 120. They stand close together in the middle, with the same space between them however many there are, as many as the panel has room for (five on a desktop, about three on a phone); with more than fit, a slider under the chart moves through them (as do touch and the arrow keys on it) and opens on the period being read. A reading's figure stands on its bar, over the target line where they meet, in a bubble for the period being read and at full strength while other periods are dimmed. A target's figure is written under its period. A reading in a period with no target is a pale bar with no color, and "No target" under its period. Pointing at a period or pressing it opens a callout over its bar with the period, the reading, the target and how far the reading is ahead of it (plus) or behind it (minus), as an amount (percentage points for a KPI in percent) and as a share of the target, so a KPI meant to go down reads minus when it is over its target; a press keeps it open until the next press elsewhere, and never changes the period being read. The same figures are a table for a reader who is not shown the drawing. |
| KPIS-B06 | **Objectives** are added, renamed, ordered by hand and deleted on `/admin/objectives` by an administrator. Deleting one keeps `objective_id` on its KPIs, which then sit under its name marked "(archived)". Every member reads them, as the facet and the picker. |
| KPIS-B07 | Status labels and marks use green for on target, amber for near target and red for off target. **List**: tiles in a grid (EP-B27), under their objective in the order set for objectives, unfiled last. A KPI that is better lower says "Lower is better" on its tile, beside the status under its gauge, above its chart and in the chart's key. A tile carries the name, the status as a chip, an arc of the achievement with the percentage inside, the figure with its unit, the change, and the target with its period. Views with counts; facets objective, category and owner, each with `none` where it applies; search over name, category and notes; sorts "Needs attention first" (severity inside each objective), "Worst status first", name, "Biggest change". |
| KPIS-B08 | **Record**: the name as the heading; the answer in a sentence; the gauge with the period toggle; the latest note; owner, reminders and objective; the trend; then, each folded away under its heading, the readings (with "Add a reading" in view beside the heading), the targets, and the definition (direction, unit, reporting, category, notes). Nothing opens in a dialog. A field saves on its own with the revision. Targets are shown a year at a time and each saves when its field is left (or on Enter), saying "Saved"; clearing a field takes that period's target back, and a figure that is not a number is marked and holds the reader on it (EP-B11) until it is corrected or taken back with Escape. A target whose save failed says "Not saved" on its own field, and is sent again with the next one. Create asks for the whole definition. |
| KPIS-B09 | **Readings**: the date defaults to today; a future date is allowed, flagged "Future" and not read until it arrives; a date before 1900 is refused; a taken date offers "Overwrite it"; a note is corrected in place under the reading's revision; a reading is deleted from its row. The history is folded until its heading is pressed; a small "Add a reading" button beside the heading opens the form (date, reading, note, submit and cancel) whether it is folded or not. |
| KPIS-B11 | **Rollover**: every status is worked out on the request, from the workspace's today. |
| KPIS-B26 | **Comparison period**: one choice above the list (EP-B28) reads every tile, count and view against the previous or the next period: each at its last logged reading up to that period against that period's own target, without the freshness rules. "Needs attention first" keeps ranking by today's reading. One reading of the scorecard considers at most 500 live KPIs, and apart from them 500 deleted ones. |
| KPIS-B27 | **Custom order**: with no sort chosen the scorecard is in the workspace's own order. A tile has two buttons (EP-B46) that move it one place earlier or later within its objective; the two KPIs take the places they held, and a toast says the order was saved, with an Undo that puts them back, or says it was not. The two tiles slide into each other's places, across the grid's rows as well as along them, and slide back on Undo; with reduced motion they change places without a slide. The pressed button keeps focus while its tile moves, or the tile's other button when the move reached the end of its objective. |
| KPIS-B28 | **Units**: every reading and target is written with its unit through one catalog string a unit. |
| KPIS-B30 | **Reminders**: a KPI carries `reminders_enabled`, on by default, set beside its owner in the record and in the create form. Once a period its owner is reminded of a missing reading ([notifications.md](notifications.md)). |
| KPIS-B31 | **Carry forward the last logged reading**: a period's figure is the last reading dated inside it up to today, or the last reading taken before it when none is logged in that period. Readings more than one period behind are flagged `stale` while still showing the last logged value; only KPIs with no readings at all are `no_data`. |
| KPIS-B33 | **Comments.** A KPI that is not in the trash takes comments, a thumbs-up and a pin exactly as a task does (TASKS-B20, TASKS-B21, EP-B53), with `entity_type` `kpi`. |
| KPIS-B34 | **Sidebar count**: the KPIs entry in the sidebar shows how many KPIs need attention, the same count as that view with no search or facet; hidden at zero. |

## Routes

| Verb | Path | Handler |
|---|---|---|
| GET | `/kpis` | `kpis::index` (`view, q, sort, objective, category, owner, period, panel`; the list, counts, filters, the objectives, categories and people to choose from, and `detail` when `?panel=` is set) |
| POST | `/kpis` | `kpis::store` (redirects to the new KPI's record) |
| PATCH | `/kpis/{kpi}` | `kpis::update` (with `revision`) |
| DELETE | `/kpis/{kpi}` | `kpis::destroy` (with `revision` and the operation id the reader's Undo will name) |
| POST | `/kpis/{kpi}/restoration` | `kpi_restorations::store` |
| PUT | `/kpis/order` | `kpi_orders::update` (`ids`, the KPIs that changed places in their new order) |
| POST | `/kpis/{kpi}/readings` | `kpi_readings::store` (`reading_date, value, note, overwrite`) |
| PATCH | `/kpis/{kpi}/readings/{reading}` | `kpi_readings::update` (with `revision`) |
| DELETE | `/kpis/{kpi}/readings/{reading}` | `kpi_readings::destroy` |
| PUT | `/kpis/{kpi}/targets` | `kpi_targets::update` (`items` of `year, period, target_value`; a null value takes the target back) |
| GET | `/admin/objectives` | `objectives::index` |
| POST | `/admin/objectives` | `objectives::store` |
| PATCH | `/admin/objectives/{objective}` | `objectives::update` (with `revision`) |
| DELETE | `/admin/objectives/{objective}` | `objectives::destroy` (with `revision`) |
| PUT | `/admin/objectives/order` | `objective_orders::update` |

The objectives routes are refused with 403 for a member who is not an administrator (`ObjectivePolicy::manage`).

## UI

- **Tile:** as KPIS-B07. The status rides the arc and the chip, never the whole tile. In Modern the status colour is light behind a tile's arc; the record's gauge has no light.
- **Record:** as KPIS-B08. Both the detail gauge and a tile's arc mirror in Arabic (filling right-to-left), matching the trend's periods which also run from the right in Arabic. The trend focuses the active period (synced with the period toggle above the gauge) by scrolling to it, and reaching past this year when the toggle does (gliding smoothly while respecting reduced motion), keeping the active period's bar and target at full brightness with a bold accent label and dot indicator while dimming other periods until hovered.
- **Objectives:** one line an objective: the name, edited where it is read; how many live KPIs serve it; up, down, delete. A link above the scorecard leads there, shown to an administrator only.

## Differences from the original

- **Charts are drawn as plain SVG** (`components/Meter.tsx`, `components/TrendChart.tsx`). The original draws the gauge and the trend with a chart library, which is not a dependency here. A bar's figure is printed on it, and its callout is drawn by the page, not the browser. In Modern, the filled arc on a tile gives off a faint light in its status colour, scaled by the workspace's glow; the gauge in the record gives off none. The arc and the gauge draw themselves once; the trend's bars do not rise (KPIS-B29 is not ported).
- **No strip of featured views** above the list: this application's list has none (EP-B35). Every view is in the rail with its count.
- **The menu count is worked out, not stored** (KPIS-B34). A status depends on the day, so once there is a KPI the count reads the KPIs, their readings and their targets on every page. The list pages' query budget (`tests/suite/task_queries.rs`) went from 12 to 15 for it.
- **Notes are plain text**, as a person's are; the original's are Markdown.
- **The reminder hint** still says the owner has no workspace login for every owner, though an owner linked to a member is now reminded (KPIS-B30); the record is not yet told who has a login.
- **A reorder names the KPIs only**, not their revisions, as a task's subtask order does. Two readers moving the same pair leave them where the last one put them.
- **Readings and targets are stored as exact decimals** with four places, where the original stores floating-point numbers.
- **Targets save a field at a time**, where the original saved a year with a button: nothing else in a record waits for one. The write still takes any number of periods.
- **Deleting an objective asks nothing** and has no Undo, as in the original; there is no screen to restore one from.
- **Creating a KPI writes no audit entry**, as with every other record here; History starts from `created_at`. An objective has no History, so adding one is audited (`objective.created`), as renaming, ordering and deleting it are.
- **The comparison period counts as a filter** on the Filter button and is reset by Clear.
- No JSON API: the page receives its data as Inertia props.

## Acceptance criteria

- KPIS-A01 `higher`, target 100: 99 is on, 85 near, 84 off. `lower`, target 100: 101 is on, 118 near, 119 off. (en)
- KPIS-A02 No reading is `no_data`; a reading more than one period behind is `stale`; no current or future target is `no_target`. (en)
- KPIS-A03 Target 0 with `lower`: 0 is on, 3 is off, and there is no achievement to draw. (en)
- KPIS-A05 Setting a year's targets writes one a period; changing the current period's target changes the status at once. (en, ar)
- KPIS-A07 Deleting an objective keeps its KPIs listed under an "(archived)" label. (en)

## Tests

- `tests/suite/kpi_scorecard.rs`: the bands in both directions; zero and differing signs; no reading, a late one and no target; the effective target and period arithmetic; achievement; change against the previous period; a shifted reading; the record's three periods; the trend's history from the first reading, at most 120 periods.
- `tests/suite/kpis.rs`: guest is redirected; every status and count from stored rows; the views and the severity order; the objective order, the facets and search; the comparison period; the record's readings, targets and periods; create with its refusals; a save writes only what it carries and a stale revision is refused; delete and restore hide and reveal the readings and targets; reorder.
- `tests/suite/comments.rs`: a KPI takes comments through the shared routes until it is in the trash (KPIS-B33).
- `tests/suite/kpi_readings.rs`: guest is redirected; a reading is recorded, a taken date refused and then overwritten; a note corrected in place, a reading reached only through its own KPI, removal; a year's targets set, changed and taken back, and a period outside the cadence refused.
- `resources/js/components/TrendChart.test.tsx`, `resources/js/pages/kpis/*.test.ts(x)`: the trend, its callout, slider and table, and the difference in each unit (KPIS-B05); the tile and the "Lower is better" mark (KPIS-B07); targets that save on leaving a field, with failed, refused and late answers (KPIS-B08); the readings form (KPIS-B09, KPIS-I01).
- `tests/suite/objectives.rs`: guest is redirected; a member who is not an administrator is refused on every route; list with KPI counts, create, rename and its refusals; delete keeps the KPIs; order.
- JS: period arithmetic and the trend's span; the tile in both states; which neighbour a tile changes places with; the create form's fields; the targets form, its year stepper and its read-only table; the trend's table and marks; the arc and the gauge; tiles in the shared list.

## Audit items

- A status is a function of today and the thresholds, so it is never stored and never filtered in SQL: the candidates are read once and every status, count and order is worked out from them in `actions::kpis::measured`. The list and the counts share it.
- All readings and targets of the candidates are read for that; see the `shortcut:` note in `actions::kpis::measured` for when to window them.
- A save is audited by what it changed, one action a field (`kpi.name_changed`, `kpi.direction_changed` and so on); readings and targets as `kpi.reading_added`, `kpi.reading_changed`, `kpi.reading_removed`, `kpi.targets_changed`; all under the KPI's id, so its History shows them.
- The audit log is written only through `actions::audit::record`, inside the transaction of the change (ADR 0096).
- Who may manage objectives is decided in `ObjectivePolicy::manage`: an active administrator (`User::is_admin`).

## Out of scope

Waiting for the module or the capability each needs:

- **Thresholds preview:** the count of KPIs a threshold change would move (KPIS-B10, KPIS-A06). The thresholds themselves are edited on `/admin/objectives`, under the objectives.
- **The reminder hint:** saying in the record that a reminder reaches the owner.
- **AI:** the executive brief (KPIS-B32).
- **Links** on a KPI's record, as in the original's known gaps.
- **Home and global search:** the scorecard section and the KPI provider.
- **Purge:** removing a deleted KPI for good (the cascade of KPIS-I03).
