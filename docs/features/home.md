# Feature: Home

**Status:** in progress. Delivered: HOME-B01, HOME-B02, HOME-B07, HOME-B09, HOME-B10, HOME-B13, HOME-B14, HOME-B15, HOME-B16, HOME-B17, HOME-B18, and HOME-B08 (completing a task from Home, with its Undo).
**Owner:** `src/actions/home.rs`, `src/actions/tasks/home.rs`, `src/http/handlers/home.rs`, `resources/js/pages/Home.tsx`, `resources/js/pages/home`
**Source:** ported from the original Enan app's `docs/features/home.md`. Requirement ids are kept, and the original's text is the full statement of each one.

## Purpose

The one screen the principal opens first: the day, what needs them, the week ahead, and the work other modules hold, each a way into that work.

## Behaviors

- HOME-B01 Priorities lists overdue tasks before tasks due today, with up to five rows per band. After the workspace cutoff, the overdue band already includes today, so tasks appear and count once. Each band links to its filtered list. View all opens all work due today or earlier.
- HOME-B02 An empty focus shows a checkmark, heading and explanation. With at most one item across the four counts and pending decisions, show shortcuts to create a task, note or person and browse all KPIs. Hide empty supporting lists. When only follow-ups or pending decisions remain, the greeting names them.
- HOME-B07 The briefing greets the reader using the device’s time of day and summarizes due tasks, overdue tasks and KPIs needing review for the workspace date. The counts enter in reading order, followed by the panels and rising weekly bars. Filter changes animate only the updated briefing. Reduced motion skips these effects. Four count buttons filter the list in place by due today, overdue, follow-ups or KPIs needing review. Pressing the same filter again restores the default view. The default shows both task bands, then falls back to KPIs or waiting work if no tasks are due.
- HOME-B08 An Actions row carries the task list's own completion check, with the same confirmation for open subtasks and the same Undo. Completing a task refreshes the page's counts.
- HOME-B09 The overdue band's head says how much of it is a month (30 days) or more late.
- HOME-B10 Follow-ups lists open top-level tasks waiting on others, ordered by due date (most overdue and soonest due first, then priority, then newest, undated last; up to four rows in pairs below priorities and five in focus). Each row carries a completion check with Undo, links directly to the task panel, and shows the living owner (or "No one assigned" when unassigned or trashed), lateness or due date, and committee where set.
- HOME-B13 Every column has a zero minimum, so a long name truncates rather than pushing a tile past the screen.
- HOME-B14 The seven-day chart shows daily task counts relative to the busiest day. Days with zero tasks retain a visible zero and an empty bar slot. The highest bars use the accent and today has a shaded background. Each date opens that day’s task list. All seven links stay visible even when the week is empty.
- HOME-B15 The briefing, each count, the selected list, the week, follow-ups, KPI exceptions and decisions have separate rounded panels. Each View all link names its section for screen readers. Section and band counts share compact badges with a danger tone for overdue work. From 1024 px, the primary panel sits beside the week at natural height without stretching empty space, and follow-ups and KPI exceptions span the width below in pairs, followed by full-width decisions. Selecting follow-ups or KPIs moves that list into the primary panel. Smaller screens stack the panels. Desktop navigation shows six destinations on the right in Arabic and the left in English. The active destination has a tinted background and accent-colored text and icon. Collapsing the sidebar keeps all six accessible with labels on hover and keyboard focus. The selected view in the secondary rail has a neutral fill. Phones keep Committees and People under More. The top bar keeps search, notifications and the account visible as the page scrolls. The account shows the name alongside the avatar from 640 px.
- HOME-B16 One "Add task" button at the headline's end edge opens the task list's create sheet.

- HOME-B17 The decision list sits below priorities on desktop and follows the supporting lists on narrow screens. It shows the total and the five oldest pending decisions from visible, active committees. Deleted decisions are excluded. Show the committee and decision date, which is not a deadline. Each link opens the committee panel at the relevant decision.
- HOME-B18 Follow-ups (up to four rows) and KPIs needing review (up to three rows) sit below priorities in pairs. Selecting either counter moves its list into focus with up to five rows and removes its secondary copy. The KPI list uses the scorecard review filter and severity order. Show status, period reading or dated last reading, target, trend and owner where available.

## Not ported

- Next meetings, Prep not ready and Initiatives at risk: the port has no meetings or initiatives module.
- HOME-B04 (refetch on focus and every 60 seconds): the page is an Inertia page and reloads when visited.
- HOME-B03, HOME-B06 (the aggregated `GET /home` endpoint and its module registry): the page's one request carries the summary as a prop, and the page composes the module URLs.

## Tests

- `tests/suite/home.rs`: HOME-B01 (the two bands and the ageing split), HOME-B10 (waiting tasks ordered by due date and priority, owner/unassigned metadata), HOME-B14 (the week's days), HOME-B17 (decision visibility, status and order).
- `resources/js/pages/Home.test.tsx` covers HOME-B01, HOME-B07, HOME-B14, HOME-B17 and HOME-B18.
- `e2e/pages.spec.ts` covers HOME-B17 from logging a decision to opening it from Home.
