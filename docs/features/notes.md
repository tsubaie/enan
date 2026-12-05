# Feature: Notes

**Status:** in progress. Delivered in the first pull request: NOTES-I01, NOTES-I02 (the six fixed types), NOTES-I03, NOTES-I07, NOTES-B01, NOTES-B02, NOTES-B03 (type and tag), NOTES-B04 (title, content and tags), NOTES-B05, NOTES-B06, NOTES-B07 (without participants and tasks), NOTES-B10, NOTES-B11 (no purge), NOTES-B12, NOTES-B13, NOTES-B23, NOTES-B24, NOTES-B25, NOTES-B27 (the built-in templates), NOTES-B28, with EP-B44. Added after it: NOTES-B29 (download as PDF or Word). The links to People and Tasks follow in a second pull request.
**Owner:** `src/actions/notes.rs`, `src/models/note.rs`, `src/support/markdown.rs`, `src/support/export.rs` (and its page, `export.typ`), `resources/js/pages/notes`, `resources/js/components/markdown`, `resources/js/components/NoteWindow.tsx`
**Source:** ported from the original Enan app's `docs/features/notes.md`. Requirement ids are kept. The list and record behaviour is in [entity-pages.md](entity-pages.md).

## Purpose

Notes hold what was said and decided: meeting notes and personal ones, written in Markdown, found again by type, tag, date and search.

## Vocabulary

| Field | Values |
|---|---|
| note_type | none, or `board_meeting`, `executive_meeting`, `sector_meeting`, `one_on_one`, `personal`, `other` |
| view | `all` (default), `this_week`, one a type, `archived`, `trash` |
| sort | default (date, newest first), `title`, `created_at` |
| band | `upcoming`, `today`, `week`, `month`, `earlier` |

## Data model

### `notes`

| Column | Type | Notes |
|---|---|---|
| `id` | uuid | primary key (UUID v7) |
| `revision` | integer | default 1, +1 on every write |
| `title` | string(500) | required |
| `content` | text | nullable, Markdown as it was written, at most 50 000 characters |
| `note_type` | string | nullable; CHECK: one of the six types |
| `note_date` | date | required; today in the workspace's timezone unless given |
| `tags` | json | array, default `[]`; CHECK: at most 10 |
| `archived_at` | timestamp | nullable |
| `search_text` | text | the folded title, then the content's words without their Markdown, then the tags, a line each |
| `created_by`, `updated_by` | uuid | nullable, to `users`, null on delete |
| `deleted_op_id` | uuid | nullable; the operation that trashed the row |
| `created_at`, `updated_at`, `deleted_at` | timestamp | |

Index `(note_date, created_at, id)`.

## Invariants

| ID | Rule |
|---|---|
| NOTES-I01 | `title` is 1 to 500 characters after trimming, and `content` at most 50 000. |
| NOTES-I02 | `note_type` is empty or one of the six types. |
| NOTES-I03 | At most 10 tags, each at most 50 characters, without repeats whatever their case; the first spelling is kept. |
| NOTES-I07 | Archive and trash are independent: an archived note can be trashed, and is restored still archived. |

## Behaviours

| ID | Behaviour |
|---|---|
| NOTES-B01 | **Create.** A title; optionally a type, a date (today unless changed) and a template whose body becomes the content. The record opens as soon as the note exists. |
| NOTES-B02 | **Views.** `all` (not archived, not in the trash), `this_week` (dated within the last seven days, today included), a view a type, `archived`, `trash`. Each view's count is made under the same search and facets as the list. Outside `archived` and `trash` an archived note is left out, unless a search is typed: then it is listed and flagged. |
| NOTES-B03 | **Facets.** Type and tag, together. |
| NOTES-B04 | **Search** over the title, the content's words and the tags, folded as everywhere (case, Arabic letter forms, diacritics). |
| NOTES-B05 | **Sort.** Date, then when it was made, newest first; or title; or when it was made. The trash lists the latest removal first. |
| NOTES-B06 | **Bands.** `band_of(note_date, today)`: `upcoming` (after today), `today`, `week` (the six days before), `month` (the thirty days before), `earlier`. The list is grouped by band, except in the trash. |
| NOTES-B07 | **Record.** A save carries the revision and only the fields that changed: title, content, type, date, tags. A save that changes nothing writes nothing. The content is sent as Markdown and returned also as HTML (`content_html`) made by `support::markdown::render`: tables, checklists, strikethrough, bare links, and single line breaks kept. Raw HTML, scripts and images never reach the page; links leave only over http, https or mail, in a new tab; every block follows the direction of its own text, except a list item, which keeps the list's side so markers, boxes and text share one edge. History names each field that changed. |
| NOTES-B10 | **Archive.** `POST /notes/{note}/archive` sets `archived_at`, `DELETE` clears it; both carry the revision. It is in the record's menu (EP-B50). |
| NOTES-B11 | **Trash.** A delete carries an operation id; restore puts back exactly that row. Bulk delete and its undo work on one operation. Nothing is purged. |
| NOTES-B12 | **Bulk.** Archive the chosen notes (asked first), or add one tag to them. Each is one transaction. A note already archived, or already carrying the tag whatever its case, is left as it is. A note that already has ten tags stops the whole tagging, and is named. |
| NOTES-B13 | **Tags.** The tags in use on notes not in the trash, most used first, feed the facet and the tag field (shared with People, PEOPLE-B10, with a limit of ten here). |
| NOTES-B23 | **Writing keys.** Enter continues a list (numbers advance, a box comes back unchecked) and ends it on an empty item; Tab and Shift+Tab nest a list line; Ctrl or Command with B, I and K wrap in bold, italic and a link, and with Shift and L make the line a task (Ctrl+T is the browser's own and never reaches the page); these are read from the physical key, so they are the same on an Arabic layout; Ctrl or Command with Enter leaves the text; an address pasted over a selection links it. |
| NOTES-B24 | **Timed commit.** While the content is being written, a draft that differs from what was last sent is saved five seconds after it first differs, whatever is typed meanwhile. Leaving saves a moved draft and never sends the same text twice; so does the field being taken away by Back or another page. A saved value that comes back equal to one of the field's own sends leaves the draft alone; any other change re-bases it. |
| NOTES-B25 | **Checklist boxes.** Each `- [ ]` item is a real checkbox named after its item. Ticking it flips exactly that mark in the Markdown (`PATCH /notes/{note}/checklist-items/{index}`, counted from the top as the page shows them; a `- [ ]` inside a code block is not one) without opening the text. A click anywhere else on the content opens the Markdown with the caret at the clicked text; a link stays a link; the keyboard reaches the text through a button beside it. |
| NOTES-B27 | **Templates.** Meeting (Attendees, Agenda, Discussion, Decisions, Actions, Open questions) and One-on-one (Objective, Talking points as a checklist, Their updates, Feedback, Agreed actions, Next time), in English and Arabic. The create form offers them, and so does a note whose content is empty. |
| NOTES-B28 | **The window.** The content is read and written in a window inside the record: a frame with a slim bar and a desktop window's three lights at its left. Only a light that does something is lit: green maximizes the window in the record; maximized, red and yellow both bring it back. A press anywhere in the window opens the text for writing. In the record the window keeps a fixed height, scrolls inside with a visible bar, as it does maximized, and fades its last lines only while there is more below. Maximized, the same window fills most of the screen as a dialog headed by the note's title (EP-B44, `focus=content`), with the formatting in a row under the bar that stays put while the text scrolls, its tools off until the text is being written: Title, Subtitle, Bold, Italic, Bullet list, Checklist (which shows its shortcut), Divider. A divider goes on a line of its own after the caret's line, under a blank one, and the caret after it. With nothing selected a list tool marks the caret's line, an empty one too, and leaves the caret after it. While the text is being written the window's ground is a step lighter. The row ends with a Read / Write switch that says which of the two the reader is in and moves between them. The keyboard rests on the window when it opens and closes, not on a light. Esc leaves the text, the next closes the window, the one after closes the record. |
| NOTES-B29 | **Download.** The formatting row of the maximized window ends with **Export**, a menu of the two files a note downloads as: **PDF** and **Microsoft Word**. A note in the trash has no such row, so it is restored first. The file is named after the note's title and holds the title, the note's date and the content as it is read: headings, bold, italic, struck text, links (http, https and mail only), lists, checklists with their boxes, quotes, code, dividers and tables. A note whose title, or else its text, starts in Arabic is written right-to-left throughout, tables included; any other note left-to-right. A download waits for a save in flight, so the file holds what is on screen. The file is made in the request, off the request threads, and is not kept. The note's own text is never run as Typst markup. |

## Routes

| Method | Path | Handler |
|---|---|---|
| GET | `/notes` | `notes::index` |
| POST | `/notes` | `notes::store` |
| PATCH | `/notes/{note}` | `notes::update` |
| DELETE | `/notes/{note}` | `notes::destroy` |
| POST | `/notes/{note}/restoration` | `note_restorations::store` |
| POST, DELETE | `/notes/{note}/archive` | `note_archives::store`, `destroy` |
| PATCH | `/notes/{note}/checklist-items/{index}` | `note_checklist_items::update` |
| GET | `/notes/{note}/exports/{format}` (`pdf`, `docx`) | `note_exports::show` |
| POST | `/notes/deletions` | `note_deletions::store` |
| DELETE | `/notes/deletions/{op}` | `note_deletions::destroy` |
| POST | `/notes/archives` | `note_bulk_archives::store` |
| POST | `/notes/tags` | `note_bulk_tags::store` |

## UI

- **Row:** the title, then the type, an Archived mark when it applies, and the date in words (today, tomorrow, yesterday, a weekday within the past week, else the date).
- **Record:** the title; a strip with type and date; tags; the content in its window. Archive in the menu; trash, restore and History from the framework.
- **Content before its save answers:** the words as typed, unformatted, because the formatted text is made by the server.

## Differences from the original

- Markdown is rendered on the server by `comrak` and made safe by `ammonia`; the original rendered it in the browser.
- NOTES-B29 is new here; the original has no download. The PDF is set by Typst (`typst-as-lib`) in IBM Plex Sans Arabic, carried in `resources/fonts` under the SIL Open Font License; the Word file is written by `docx-rs` in Arial. The font has no italic or fixed-width face, so in the PDF italic text and code are set upright in it. Direction is decided once for the whole file, not block by block as on the page.
- A checklist box is ticked by a request of its own, so the count of boxes is the server's.
- The window and its three lights are new here; the original showed the content bare and expanded it from a button on the label row.
- Bulk actions name the notes and not their revisions: neither loses anything a reader wrote.
- Types and templates are fixed; the original read them from settings.
- The maximized text fills the window with a small margin, as a notepad does, and is not held to a reading measure.

## Tests

- `tests/notes.rs`, `tests/note_views.rs`, `tests/note_editing.rs`: each endpoint as a guest, with invalid input, and working, with the database state.
- `tests/note_exports.rs`: a guest, an unknown kind of file, both downloads with their names, hostile text in the PDF, and direction in the Word file.
- `tests/markdown.rs`: what the renderer lets through and drops, a box flipped wherever it sits, the search text.
- `components/markdown/*.test.ts(x)`, `components/NoteWindow.test.tsx`, `pages/notes/*.test.tsx`.

## Out of scope

AI refine, suggest and review; voice memos; committees; types and templates managed in settings; notifications; the Home summary; global search; merging tags; purging the trash; a date-range facet; comments on notes (the original rules them out, ADR 0012). Participants, mentions and the tasks that come out of a note are the second pull request.
