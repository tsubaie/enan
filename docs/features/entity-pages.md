# Feature: Entity pages (shared list + detail framework)

**Status:** in progress. Delivered so far (slices 1 to 6a): EP-B02, EP-B03, EP-B04, EP-B17, EP-B20 (card rows), EP-B21 (create form), EP-B26, EP-B30, EP-B38, EP-B43, and Esc closing the record from anywhere on the page. Slice 2 added EP-B01, EP-B07, EP-B14, EP-B15, EP-B32, EP-B33, EP-B35, EP-B41 and EP-B47: the views rail and its counts, the featured strip and the filter sheet below 1024 px, search, sort, group headings, the two empty states and Show more. Slice 3 added EP-B10, EP-B11, EP-B25, EP-B36a to EP-B36d and EP-B37: queued autosave with the save state, conflict recovery, the leave guard, the record as facts that become controls, the shared footer, delete with Undo, restore from the trash, and the audit log. Delete first asked for a confirmation and a reason and offered Undo for 60 seconds; it now runs on the press with an 8-second Undo toast, as the original does (EP-B36a). EP-B05 (focus to the next row after a delete) and EP-B16 (the error panel for a failed list load) moved to slice 4. The **Slice** column says which pull request delivers each requirement; a requirement is done only when its named test exists and passes. Slice 4 added EP-B05, EP-B06 (row focus, Enter, Esc, `n`; the selection keys come with selection in slice 5), EP-B08 (pull to dismiss), EP-B09, EP-B12, EP-B16 (the list; a failed record load still shows the not-found state), EP-B23, EP-B24, EP-B40 and EP-B45. Slice 5 added selection with the rest of EP-B06 (`x`, `Shift+↑/↓`, `a`), the bulk bar and its dialog (EP-B21) with a framework "Move to trash" action, the table layout (EP-B29, EP-B31), EP-B13 (`j`/`k` with a record open), EP-B34 and EP-B39. Slice 6a added EP-B18 and a module's own row control in the leading slot of cards and tables (EP-B20). Slice 6b added no requirement; it is the first use of a module's own bulk action with a dialog (Tasks' "Group under a new parent", EP-B21) and of the adapter's form helper for an action that makes a record and goes to it. That helper is `useSubmitForm`, built on Inertia's `useForm`; the create form uses it too, so every filled-in-then-sent form shares one pending state, one error shape and one way to read what the server sent beside a refusal. Slice 7 added facets (EP-B42) and the record's own load error (the rest of EP-B16). Slice 8 reworked the record panel for every module: the activity timeline (EP-B49), the bar's menu (EP-B50), the shared section heading and long-text field (EP-B51), and the additions to EP-B25, EP-B37 and EP-B45. Slice 9 recomposed the record for a reader with no time: the facts strip and larger title (EP-B52), and the trash moved from the footer into the bar's menu (EP-B37). The KPIs module added grid tiles (EP-B27), the list's mode header (EP-B28) and a tile's corner controls (EP-B46), each as an optional property of the shared list.
**Owner:** `resources/js/entity`
**Source:** ported from the original Enan app's `docs/features/entity-pages.md`. Requirement ids are kept so the two can be compared. Rules in the architecture repository win where they differ: ADR 0085 (pure components; its confirm-and-reason delete is set aside by EP-B36a, which follows the original), ADR 0086 (panel state), ADR 0087 (one breakpoint).

## Purpose

One implementation of list + detail behaviour for every module: URL state, the record panel, keyboard, phone layout, selection, saving as you type, and the loading, empty and error states. A module supplies its page props, its routes, and how its rows and records look. The framework is built alongside Tasks, checked against a second module (Notes), then frozen.

## How it differs from the original

| Topic | Original | Here | Why |
|---|---|---|---|
| Data | React Query hooks over a JSON API | Inertia page props from one route | ADR 0081, ADR 0086 |
| Open record in the URL | `?id=<uuid>` | `?panel=<uuid>` | ADR 0086 |
| URL writes | `history.pushState` | Inertia visits and partial reloads only | Inertia's back and forward handling restores stale pages after a raw history write |
| Save replay protection | Idempotency key per payload | The revision check alone | A replayed save carries a stale revision and is refused |
| Phone layout | Full-screen view swap (EP-B08) | Bottom sheet that is pulled down to dismiss | ADR 0087 |
| Refresh | Refetch on focus and every 60 s | `usePoll` every 60 s while visible | No query client |
| Selection | `sel=<ids>` in the URL | Page state, cleared when the list changes | A selection is a step towards an action, not a place to return to, and each URL change is a server visit here |

## Structure

- `resources/js/entity/core/`: pure logic and components. They render from their properties and may not import `@inertiajs/*` (lint rule in `vite.config.ts`).
- `resources/js/entity/adapter/`: the only entity code that talks to Inertia: `EntityPage`, `usePanelState`, `useListState`, `useSaveQueue`, `useNavigationGuard`, `useBreakpoint`.
- `resources/js/components/`: design-system primitives, also pure. The date picker (`DatePicker`) and the dropdown (`ChoiceSelect`) are ported from the original over Base UI and are the only ones a module may use.
- A module page (`resources/js/pages/<module>/Index.tsx`) maps its props onto `EntityPage` and supplies renderers.

## Page contract

The module's `index` handler renders one page with these props:

| Prop | Sent | Content |
|---|---|---|
| `items` (named per module, e.g. `tasks`) | First load and list reloads | A cursor page wrapped for `<InfiniteScroll>` |
| `counts` | With the list | One number per view |
| `filters` | With the list | The resolved view, search phrase, sort, facets, and the default view |
| `detail` | When asked for; evaluated lazily, so a "Show more" request skips it | The record `?panel=<id>` names, or `null` when no record is open, or it is missing or not allowed |

Writes are ordinary routes that redirect back: `POST` creates, `PATCH` saves with the record's `revision`, `DELETE` soft-deletes, and a restorations resource restores.

## URL state

`?view=&<facets>&q=&sort=&layout=&panel=<uuid>&new=1`

| Id | Requirement | Slice |
|---|---|---|
| EP-B01 | `new=1` wins over `panel`; opening create removes `panel`; opening a record removes `new`. The selection and the open record are cleared when the view, a facet, the sort or the search changes. | 2 |
| EP-B02 | Opening a record from closed adds a history entry. Switching records replaces it. Closing goes back one entry when the record was opened in this page session, otherwise it replaces the entry without `panel`. Filter changes replace. | 1 |
| EP-B03 | A deep link to a record that is not in the current view still opens it, and the list shows "not in current view" with "Show in All". | 1 |
| EP-B04 | A deep link to a deleted or missing record, or one the reader's policy does not let them view, shows a not-found state with Close: the shared empty-state picture, a title and one sentence. The URL keeps `panel` until Close. | 1 |
| EP-B05 | When the reader deletes the open record the panel closes and focus goes to the next row. When it disappears on a refresh, the panel shows the not-found state. | 4 |
| EP-B30 | Opening a record reloads only `detail`; the list stays mounted with its scroll position. A list reload keeps the rows it has until the new ones arrive. | 1 |
| EP-B44 | A record may show one field expanded; which one is `focus=<key>` in the URL (`useFocus`), read when the record opens and written without a visit, so it cannot undo a save that answers meanwhile; a write's answer keeps the address the reader is at. Opening another record, or changing the view, the search, the sort or a facet, ends it. First used by a note's content (NOTES-B28). | done |

## Keyboard

| Id | Requirement | Slice |
|---|---|---|
| EP-B06 | `↑/↓` or `k/j` move row focus; `Enter` opens; `Esc` closes the record, then clears filters, then clears the selection; `n` opens create; `x` toggles selection; `Shift+↑/↓` extends it; `a` focuses the bulk bar. With a record open, `j` and `k` step to the next and previous record. Shortcuts are off inside fields and dialogs, except `Esc` in a plain field, which leaves the field and closes the record once saves settle. | 4, 5 |

## Layout

| Id | Requirement | Slice |
|---|---|---|
| EP-B07 | From 1024 px: a views rail, the list, and the record as a slide-over `clamp(480px, 46%, 880px)` wide. The list keeps its width when a record opens. The page title sits in the shell header. The list bar carries search, sort, layout, selection, Filter and Create. | 1, 2 |
| EP-B08 | Below 1024 px the record is a bottom sheet over the list (ADR 0087). The sheet is as tall as what it holds, with no empty ground under a short record or form, and scrolls once it reaches the top inset. It closes when pulled down from the top of its content or when the dimmed page above it is tapped. Browser Back closes it. | 1, 4 |
| EP-B09 | Every direction (slide, column order, arrow keys) follows the document's `dir`. | 4 |
| EP-B23 | From 1024 px an open record blurs and dims the page behind it. The page's main button loses its light while the record is open, so it does not glow through the blur. The backdrop covers the whole window behind the record and takes every press, so nothing under it can be clicked. Reduced transparency dims without blur; reduced motion does not animate. | 4 |
| EP-B26 | From 1024 px the slide-over floats 12 px inside the window's edges, with the side menu's corners. The slide-over has no focus trap: the list behind it still takes Tab and the keyboard, and `Esc` closes. The pointer is another matter (EP-B23, EP-B43). It is its own scroll container. | 1 |
| EP-B27 | `tiles` lays rows out as tiles with container-query columns, a group heading spanning the grid, and a tile alone on its row spanning it. The arrow keys still move in list order, not by tile. | KPIs |
| EP-B28 | `mode` is one reading the whole list is taken under, shown as a segmented control above the rows. It is kept in the address like a facet, so the Filter button counts it and Clear resets it. It is not shown while the module holds no record at all. In every segmented control, the capsule under the chosen value slides to the next one chosen; with reduced motion it is placed at once. | KPIs |
| EP-B29 | Every entity list shows cards or KPI tiles, including legacy links with `layout=table` and browsers with a stored table preference. No layout selector is shown. | 5 |
| EP-B31 | Sort through the list toolbar or the mobile filter sheet. | 5 |
| EP-B32 | Below 1024 px the bar is one row: search, Filter, and a round Create. | 2 |
| EP-B33 | A sort is not a filter: it is not counted on the Filter button and does not make an empty list "no matches". | 2 |
| EP-B34 | While a record is open the bar keeps clear of the panel and carries only search and Filter. | 5 |
| EP-B35 | Where the rail is hidden, the current view and its count sit beside the page title and open the sheet that lists every view. There is no strip of featured counts (EP-B40). | 2, 4 |
| EP-B38 | The open record's bar has one way out at every width: a close button at the end edge, named "Close". | 1 |
| EP-B39 | Search precedes Filter, Sort and selection when available. No control in the bar sits past the end of the screen; the bar wraps. | 5 |
| EP-B40 | Below 1024 px there is no featured strip; the first thing under the bar is a record. On a phone the header gives the page title's place to the view summary. | 4 |
| EP-B41 | The search field names its module ("Search tasks"). The desktop rail button and mobile create control use the same action label as the empty state ("Add task"). The no-matches state offers Clear filters. | 2 |
| EP-B42 | The date picker focuses the selected date or today. Arrow keys move by day or week, with horizontal movement mirrored in Arabic. Home and End move to the first and last day of the week. A module may declare facets: each is one URL key, a choice from a fixed list or a single calendar day picked with the date picker. They sit behind the Filter button, which is then offered at every width and counts the facets in use. Changing one clears the open record and the selection; Clear and "Show in All" clear them. | 7 |
| EP-B43 | From 1024 px a press anywhere outside the record closes it, as `Esc` does, and does nothing else: a row, a link or a button under the backdrop is not activated. Popups, dialogs and toasts sit above the backdrop and work as usual. | 4 |

## Forms and records

| Id | Requirement | Slice |
|---|---|---|
| EP-B19 | `Field` owns the ids for one control: label `htmlFor`, `aria-errormessage`, and `aria-invalid` only while an error shows. | done (sign-in) |
| EP-B20 | A row is one button. Anything interactive on a row sits in the leading slot (checkbox, row action) or the trailing slot, outside that button. `rowStyle: 'card'` gives inset cards with a 56 px minimum target. | 1 |
| EP-B21 | The framework owns the create form shell, the bulk bar, and the small dialog a bulk action uses. A module that names a deletions route gets "Move to trash" for selected rows: it runs on the press as one operation with one Undo (EP-B36a, EP-B36b). The create form is laid out as the record it will make (a module's title, facts strip and sections in the record's places) but is not a record panel: from 1024 px its own Cancel is the way out, and below that it carries the sheet's handle and round close. | 1, 5 |
| EP-B25 | A record reads as a record before a form: a property shows as a fact, and pointing at it or focusing it lights its row and shows its chevron. Unset values are muted. Create forms show every control ready. In a record the whole row is the press target, label included; it takes a soft wash under the pointer or the keyboard and is the only shape drawn (the control inside adds no box, and the keyboard's ring goes around the row), and on touch a faint chevron marks a value that opens a list. A date's clear control sits beside the date. A value that is coloured for a reason says the reason in a word as well ("Overdue"); in a strip fact too narrow for the date and the word, the word is kept for screen readers only. | 3 |
| EP-B37 | Every record ends with the same footer, resting on the bottom of the panel behind a rule: the module's metadata, which is when the record last changed, and the History button (EP-B49). Modules do not render their own delete button. A live record is moved to the trash from the bar's menu (EP-B50), so nothing red waits under a record that is only being read; a record in the trash is offered Restore in the footer and is not offered the trash again. | 3 |
| EP-B45 | Every text field runs in the direction of what is typed in it (and multi-line text areas resolve direction per line from each line's script); an empty field or new line follows the interface. In a record, text stays aligned to the interface's start edge so titles, descriptions, checklist lines, and new lines sit on the interface's side. A note's content is the exception: it takes the interface's direction for every line (NOTES-B07). | 4 |

## Saving

| Id | Requirement | Slice |
|---|---|---|
| EP-B10 | Saves queue per record: one request in flight, newer edits merge, each request sends the latest known `revision`. States: `idle → saving → saved (2 s) → idle`, or `error` with Retry, or `conflict` with "Reload and reapply". When the reloaded record is one the module calls read-only (a completed task), the edits are dropped instead of sent again, and a notice says so. | 3 |
| EP-B11 | Leaving (close, switch record, change view, follow a link) waits for a pending save. If a save failed, a dialog asks to retry or discard. An invalid autosaved field blocks leaving and says why. | 3 |
| EP-B12 | A row that leaves or joins a list already on screen fades out or rises in, and is skipped when the whole list is replaced. On first load the rows rise in as a cascade, about 40 ms apart, with the eighth row and every row after it rising together; Show more and later arrivals do not replay it. Reduced motion skips both. | 4 |

## Deleting (EP-B36)

| Id | Requirement | Slice |
|---|---|---|
| EP-B36a | Delete is reversible, so it runs on the press, with no confirmation and no reason asked: the record is soft-deleted, the panel closes and an Undo toast shows for 8 seconds, held while the pointer or focus is on it. Trash is the way back after that. The toast names the kind of record, not its title. Up to three toasts stack, each with its own Undo. | 3 |
| EP-B36b | Undo restores the record and everything the same operation removed. It is refused when the record has changed since the deletion. | 3 |
| EP-B36c | A delete that fails leaves the panel open with the error above the record. | 3 |
| EP-B36d | Each delete and restore is written to the audit log, with the reason when the request carries one (the interface does not ask for one), by the one shared writer and inside the transaction of the change (ADR 0096). | 3 |

## Lists

| Id | Requirement | Slice |
|---|---|---|
| EP-B13 | With a record open, `j` and `k` step to the record after or before it. At the end of the loaded rows the next step loads more first. | 5 |
| EP-B14 | Grouping renders headings with counts and a thin divider extending to the trailing edge, including for neutral groups. A sort the reader chooses turns grouping off, unless the module names it as one that orders rows inside their groups (KPIs' "needs attention first"). | 2 |
| EP-B15 | Empty states, one shared component: nothing at all is centred in the list's space and shows the module's icon, a large heading ("Add your first task"), one sentence on what belongs there, and the primary action naming what it adds ("Add task"); no matches shows a quiet search icon and Clear filters. A module with no record under any view is "nothing at all" whichever view it opens on. The first load shows six placeholder rows; a loading record shows a placeholder title and rows. | 2 |
| EP-B16 | A failed list load shows an error panel with Retry in the list's place. A record that fails to load shows the same panel, with Retry and Close, in the record's place; the address does not move until the record arrives. | 4, 7 |
| EP-B17 | Opening a record moves focus to its heading; closing returns focus to its row; create returns focus to the new row. | 1 |
| EP-B18 | The counts refresh every 60 seconds while the page is visible. The rows refresh with them while only the first page is loaded; once the reader has asked for more rows, a refresh would take them away, so the rows wait for the next change to the list. | 6a |
| EP-B24 | A change the reader caused is acknowledged where it shows: a count that changes swaps in, the bulk bar arrives, the save tick lands. None of it loops, none runs under reduced motion. | 4 |
| EP-B46 | A list may let the reader reorder rows with two move buttons per row: `rowCorner` puts a module's controls in a tile's end corner, outside the button that opens it. The move itself is the module's (KPIS-B27); the row does not glide. | KPIs |
| EP-B47 | A list with more rows ends in one "Show more" button with a status line ("Showing 20", or "Showing 5 of 24"). Rows never load by scrolling alone. | 2 |
| EP-B48 | A module may put a quick-capture strip under the toolbar. | later |
| EP-B49 | A record's activity is a timeline read from the audit log: a mark for what was done, then who did it and when, newest first, at most thirty lines, closed by the day the record was created. An edit names the field it changed. What was done to a part of the record (a task's subtasks: added, completed, renamed, trashed, restored) is in the record's timeline with the part's name, from the moment the part joined the record. The same action by the same person on the same thing several times running is one line. The timeline is not on the record: a History button ("سجل التغييرات") on the footer's line opens it over the record. | 8 |
| EP-B50 | Beside Close, the open record's bar has one menu for what is done to the record as a whole: copy its link (which says so), and move it to the trash. The record scrolls in its own box under the bar and its top edge fades into the panel's glass, so the bar has no backing of its own; once the heading has scrolled away the bar shows the record's name. The name does not show while the panel is sliding in. A module may add its own entries between the two (`recordMenu`), such as archiving a note. | 8 |
| EP-B51 | The parts of a record under its properties open the same way: one quiet heading, then the part, one spacing step apart, with a rule above each part where the record changes subject. Text edited where it is read (the title, a description) has no box at rest; it takes a fill under the pointer and a deeper one in focus, and grows with what is written. A part that is a list of lines (a checklist) has no rules between its lines: the lines sit close (32 px with a pointer, 44 px by touch) and the one under the pointer takes a fill. | 8 |
| EP-B52 | Every record's properties (on both detail panels and create forms) sit together in a shared inline group (`PropertySheet`) with an optional label icon and a label column capped at 36% or `7.5rem` and full horizontal room for values so dates, names, tags, and multi-line descriptions/notes never truncate. Detail rows share a 44 px minimum height and 14 px labels and values. Descriptions and personal notes appear inside the sheet. Note content retains its editor below the properties, and KPIs retain their summary and chart. The sheet is a card of its own between the title and the content, with a hairline between rows that fades beside the row being pointed at. Each row is one press target (EP-B25) taking a soft wash under the pointer or keyboard, with its value drawing no box outline of its own at rest. The record's title is the largest text on the panel. | 9 |
| EP-B53 | A record's comments are one shared part (`EntityComments`): its heading carries the count; a single-line frosted composer leads it, where a comment is written as plain text with an inline `@` mention trigger and a pill Post button; Enter posts it and Shift+Enter is a new line. The box takes 1,000 characters; from 800 on, the number still left shows beside the button, in the danger colour for the last 20. The comments follow newest first as a compact, borderless thread inset under the composer, each with its author's avatar (the name's first letter), name and relative time (exact on hover) over the text with its line breaks. Underneath each comment sits a compact thumbs-up reaction pill (one per member, pressed again to take it back, shown with its count) beside quiet icon-only Pin/Unpin and (on hover/focus or touch) Delete controls. More than two fold: the first shows and the second dissolves into one "Show more" button, which opens the rest; "Show less" folds them again (`FoldMore`, the same fold as a checklist's completed lines). Pinned comments lead the list, so the comment that shows when the rest fold is the pinned one when there is one. A record holds a set number of pins (one unless configured); when they are taken, pinning another comment first shows a small note beside the pin saying it will take the place of the pinned one (the oldest, when there are several), and pins only when that is confirmed. The composer is shown only where the server's policy allows a comment (`can_comment`), and it keeps what was written when a post fails. A record that takes no comments and has none shows no comments part. The routes are shared by every module: `POST /comments { entity_type, entity_id, body }` (`comments::store`), `POST` / `DELETE /comments/{comment}/like` (`comment_likes`) and `POST` / `DELETE /comments/{comment}/pin` (`comment_pins`). One guard, `comments::commentable`, finds the record a comment sits on and asks that record's policy; a kind that takes no comments or a record that does not exist is a 404. A page wires the part with `useComments(kind, id, listProp)`. | 10, People |
| EP-B54 | A comment mentions people as a note does (NOTES-B08): typing `@` in the capsule (not inside a word) opens the list of up to eight people whose name holds the text after it; the arrows move through it, Enter or Tab writes the person the keys are on and does not post, and Esc closes it. A mention is its text, `@` and the person's whole name, and reads as a pill, in the capsule while it is written (with a × that takes it out, as one Backspace after it does) and in the comment once posted. Only people in the directory are offered: a comment adds nobody, and a mention is not stored apart from the text. Every page whose records take comments (tasks, people, KPIs) carries the directory as `mentionable`. |
| EP-B55 | A comment is deleted by the member who wrote it, or by an administrator; anyone else is refused (403), and the server says of each comment whether the reader may delete it (`can_delete`). The delete mark sits with the thumbs-up and the pin, and a press asks first, since a deleted comment and its thumbs-ups do not come back. A record that no longer takes comments (one in the trash) keeps its comments as they are. |
| EP-B56 | A page of the shell that takes more than 150 ms to arrive is shown as grey shapes in its own layout until it does: Home as its tiles, a module's list as the views column and rows, the notifications feed as its filters and lines, Account as cards, and Administration as its sections column beside cards. Only a visit to another address counts; a filter, a reload of some props or a write keeps its page and its own pending state. A screen reader hears "Loading" once, not the shapes, and the shapes do not pulse under reduced motion (EP-B15's placeholders too). |
| EP-B57 | A record opened from another record's panel offers a way back at the start of its bar: an arrow and the name of the record it came from ("Back to …"). It goes through the unsaved-changes check (EP-B11) and opens that record again with its list as it was. The link names the way back in its address (`return_to`), so it survives a reload; the record's name is kept only in the reader's own browser tab, never in the address, so a shared address reveals no name, and where the tab has not seen the record (a shared link, a new tab) the button names its module instead ("Back to Committees"). Only this app's record pages are accepted as a way back; any other address shows no button. Opening another record, closing the panel or changing the list drops it, it is one step back (never a chain), and Copy link leaves it out. Wired from every link into another record's panel: a committee's tasks, notes and decisions' source notes; a note's tasks and the people it mentions; a task's source note; a person's tasks and the notes that mention them (#124). A record's "View all" links to a list (a committee's open tasks, completed tasks and notes; a person's assigned tasks, completed tasks and notes) offer the same way back at the start of the list's toolbar, while no record is open over it; opening a record from that list, or changing the list, drops it. |
| EP-B58 | Nothing in the list toolbar moves when the list is filtered, sorted, cleared or being selected from: the count of filters sits on Filter's corner, Clear stands inside the end of the search field, whose place for it is always kept, and shows only while a search or a filter is in use (it drops both and leaves the view), and the sort and Select are as wide as their longest label. | 2 |
| EP-B59 | Below 1024 px a page answers a finger that drags it past its end with the phone's own bounce, also when it is too short to scroll: Home, lists, administration and the chat. The header, the bottom bar and the chat's text box stay still, and under a mouse or trackpad Home does not move (HOME-B15). A sheet that is not a record (More, search, filters, the administration menu, a subtask, past conversations, the voice recorder) carries a small handle and is pulled down to close, as a record is (EP-B08): a fifth of the screen or a flick closes it, less settles back, and the page behind clears as it goes. What scrolls inside it scrolls first, and holding a finger on text to select it does not pull. One that may not close yet, such as while a voice note is being recorded, comes back to its place. With reduced motion it fades instead of sliding. The close button stays. | phone |

## Acceptance criteria

- EP-A01 The Tasks page contains no page-level URL, keyboard, phone or autosave code of its own: `resources/js/pages/tasks` imports no `@inertiajs/react` router and no `matchMedia`.
- EP-A02 `/tasks?view=overdue&panel=<uuid>` opens the view and the record at desktop and phone widths; Back returns to the list. (en, ar)
- EP-A03 Keyboard-only: list → open → edit title → saved → close, with visible focus at each step. (en, ar)
- EP-A04 Two rapid edits produce one or two requests, never out of order; a conflict keeps the draft and offers reapply.
- EP-A06 In Arabic the panel is on the left, the sheet and arrows mirror.

## Tests

- Rust, per module page: `assert_inertia()` on the list, `reload_only(&["detail"])` for the record, a `null` `detail` for an unknown id.
- JS, ported from the original where the logic is pure: `url-state`, `save-queue`, `keyboard`, `row-motion`, `neighbors`, `list-window`.
- One render test per page from the props the Rust test asserted (ADR 0084).
- Every test name carries the requirement id it proves.

## Audit items

- Nothing under `entity/core` or `components` imports `@inertiajs/*` (lint).
- `window.matchMedia` and `innerWidth` appear only in `useBreakpoint` (ADR 0087).
- `entity/` imports nothing from `pages/`.
