# Feature: Home

**Status:** in progress. Delivered: HOME-B01, HOME-B02, HOME-B07, HOME-B09, HOME-B10, HOME-B13, HOME-B14, HOME-B15, HOME-B16, and HOME-B08 (completing a task from Home, with its Undo).
**Owner:** `src/actions/home.rs`, `src/actions/tasks/home.rs`, `src/http/handlers/home.rs`, `resources/js/pages/Home.tsx`, `resources/js/pages/home`
**Source:** ported from the original Enan app's `docs/features/home.md`. Requirement ids are kept, and the original's text is the full statement of each one.

## Purpose

The one screen the principal opens first: the day, what needs them, the week ahead, and the work other modules hold, each a way into that work.

## Behaviors

- HOME-B01 Priorities lists overdue tasks before tasks due today, with up to five rows per band. After the workspace cutoff, the overdue band already includes today, so tasks appear and count once. Each band links to its filtered list. View all opens all work due today or earlier.
- HOME-B02 An empty focus shows a short message. Empty notes and committee sections share one summary line.
- HOME-B07 The briefing greets the reader using the device’s time of day and summarizes due tasks, overdue tasks and KPIs needing review for the workspace date. Four count buttons filter the list in place by due today, overdue, follow-ups or KPIs needing review. Pressing the same filter again restores the default view. The default shows both task bands, then falls back to KPIs or waiting work if no tasks are due.
- HOME-B08 An Actions row carries the task list's own completion check, with the same confirmation for open subtasks and the same Undo. Completing a task refreshes the page's counts.
- HOME-B09 The overdue band's head says how much of it is a month (30 days) or more late. A committee row shows its done and total work as a small meter, with the figures beside it.
- HOME-B10 Waiting on is a chase list: one row per person holding waiting work, the heaviest holders first (5 at most). Each row says how much they hold, how much of it is late, and how late the oldest is, or the earliest due date while nothing is late yet. Waiting work with no owner, or with an owner in the trash, is one last row, "No one assigned".
- HOME-B13 Every column has a zero minimum, so a long name truncates rather than pushing a tile past the screen.
- HOME-B14 The seven-day chart shows daily task counts relative to the busiest day. The highest bars use the accent and today has a shaded background. Each date opens that day’s task list. When the week is empty only the heading and total appear.
- HOME-B15 The briefing, each count, the selected list, the week, committees and notes have separate rounded panels. The selected list sits beside the week, committees and notes from 1024 px and above them on smaller screens. Desktop navigation shows six destinations on the right in Arabic and the left in English. Collapsing the sidebar keeps all six accessible. Phones keep Committees and People under More. The top bar keeps search, notifications and the account visible as the page scrolls. The account shows the name alongside the avatar from 640 px.
- HOME-B16 One "Add task" button at the headline's end edge opens the task list's create sheet.

## Not ported

- Next meetings, Prep not ready and Initiatives at risk: the port has no meetings or initiatives module.
- HOME-B04 (refetch on focus and every 60 seconds): the page is an Inertia page and reloads when visited.
- HOME-B03, HOME-B06 (the aggregated `GET /home` endpoint and its module registry): the page's one request carries the summary as a prop, and the page composes the module URLs.

## Tests

- `tests/suite/home.rs`: HOME-B01 (the two bands and the ageing split), HOME-B10 (holders, late counts, the unassigned row), HOME-B14 (the week's days).
- `resources/js/pages/Home.test.tsx` covers HOME-B01, HOME-B07 and HOME-B14.
