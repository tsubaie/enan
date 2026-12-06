# Feature: Home

**Status:** in progress. Delivered: HOME-B01, HOME-B02, HOME-B07, HOME-B09, HOME-B10, HOME-B13, HOME-B14, HOME-B15, HOME-B16, and HOME-B08 (completing a task from Home, with its Undo).
**Owner:** `src/actions/home.rs`, `src/actions/tasks/home.rs`, `src/http/handlers/home.rs`, `resources/js/pages/Home.tsx`, `resources/js/pages/home`
**Source:** ported from the original Enan app's `docs/features/home.md`. Requirement ids are kept, and the original's text is the full statement of each one.

## Purpose

The one screen the principal opens first: the day, what needs them, the week ahead, and the work other modules hold, each a way into that work.

## Behaviors

- HOME-B01 Each section has a count, up to 5 rows, and a "View all" link into its module's view. Overdue and due today are one **Actions** tile with two bands. Overdue is open top-level work due before the workspace's today; due today is open top-level work due on it. A band with nothing in it is not drawn.
- HOME-B02 A section with nothing in it is not drawn as a tile. The sections with nothing in them, Actions included, are named together in one quiet line after the tiles.
- HOME-B07 The headline counts the tasks due today, the overdue tasks and the KPIs needing attention, each a link into that work. It says "Nothing needs you today" only when all three are zero. The grid has three columns from 1024 px, two from 768 px and one on a phone. Actions comes first and runs down the first column, the week runs across the other two, then Waiting on, Attention KPIs, Committees with open work and Recent notes.
- HOME-B08 An Actions row carries the task list's own completion check, with the same confirmation for open subtasks and the same Undo. Completing a task refreshes the page's counts.
- HOME-B09 The overdue band's head says how much of it is a month (30 days) or more late. A committee row shows its done and total work as a small meter, with the figures beside it.
- HOME-B10 Waiting on is a chase list: one row per person holding waiting work, the heaviest holders first (5 at most). Each row says how much they hold, how much of it is late, and how late the oldest is, or the earliest due date while nothing is late yet. Waiting work with no owner, or with an owner in the trash, is one last row, "No one assigned".
- HOME-B13 Every column has a zero minimum, so a long name truncates rather than pushing a tile past the screen.
- HOME-B14 The week tile shows today and the six days after it as seven columns. Each column has the weekday, the date and how much open top-level work falls due on it, and opens the task list narrowed to that day. What is late is a danger capsule in the tile's head. When nothing falls due all week, the tile collapses to its head.
- HOME-B15 Every block is one glass tile (`.entity-glass`) with one radius, one inset and one head.
- HOME-B16 One "Add task" button at the headline's end edge opens the task list's create sheet.

## Not ported

- Next meetings, Prep not ready and Initiatives at risk: the port has no meetings or initiatives module.
- HOME-B04 (refetch on focus and every 60 seconds): the page is an Inertia page and reloads when visited.
- HOME-B03, HOME-B06 (the aggregated `GET /home` endpoint and its module registry): the page's one request carries the summary as a prop, and the page composes the module URLs.

## Tests

- `tests/suite/home.rs`: HOME-B01 (the two bands and the ageing split), HOME-B10 (holders, late counts, the unassigned row), HOME-B14 (the week's days).
