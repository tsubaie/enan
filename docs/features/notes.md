# Feature: Notes

**Status:** in progress. Delivered in the first pull request: NOTES-I01, NOTES-I02 (the six fixed types), NOTES-I03, NOTES-I07, NOTES-B01, NOTES-B02, NOTES-B03 (type and tag), NOTES-B04 (title, content and tags), NOTES-B05, NOTES-B06, NOTES-B07 (without participants and tasks), NOTES-B10, NOTES-B11 (no purge), NOTES-B12, NOTES-B13, NOTES-B23, NOTES-B24, NOTES-B25, NOTES-B27 (the built-in templates), NOTES-B28, with EP-B44. Added after it: NOTES-B29 (download as PDF or Word). Delivered in the second pull request: NOTES-I04, NOTES-I05, NOTES-I06, NOTES-B03 (the person facet), NOTES-B08, NOTES-B09, NOTES-B15, with TASKS-I06, TASKS-B22 and the notes on a person (PEOPLE-B02, PEOPLE-B03). The links to People and Tasks follow in a second pull request.
**Owner:** `src/actions/notes.rs`, `src/actions/notes/tasks.rs`, `src/models/note.rs`, `src/support/markdown.rs`, `src/support/export.rs` (and its page, `export.typ`), `resources/js/pages/notes`, `resources/js/components/markdown`, `resources/js/components/NoteWindow.tsx`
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
| NOTES-I03 | At most 5 tags, as a person has (PEOPLE-B10); a note saved with more when ten were allowed may lose them but not gain one; each at most 50 characters, without repeats whatever their case; the first spelling is kept. |
| NOTES-I07 | Archive and trash are independent: an archived note can be trashed, and is restored still archived. |
| NOTES-I04 | A person takes part in a note at most once (unique `(note_id, person_id)` on `note_person`). The set is replaced whenever the content is saved (NOTES-B08). Someone in the trash stays linked while the content names them, and is hidden until they are restored. |
| NOTES-I05 | A task names at most one note (`tasks.source_note_id`). |
| NOTES-I06 | Trashing a note keeps `source_note_id` on its tasks and never trashes them; restoring it brings the link back untouched. A note in the trash takes no new task. |

## Behaviours

| ID | Behaviour |
|---|---|
| NOTES-B01 | **Create.** A title; optionally a type, a date (today unless changed) and a template whose body becomes the content. The record opens as soon as the note exists. |
| NOTES-B02 | **Views.** `all` (not archived, not in the trash), `this_week` (dated within the last seven days, today included), a view a type, `archived`, `trash`. Each view's count is made under the same search and facets as the list. Outside `archived` and `trash` an archived note is left out, unless a search is typed: then it is listed and flagged. |
| NOTES-B03 | **Facets.** Type, tag, person (someone taking part, `person=<id>`) and committee (`committee=<id>`, out of the active committees), together. A note is filed under an active committee from its record or its create form (`committee_id`, a nullable foreign key added with the Committees module, [committees.md](committees.md)) and keeps it when the committee is archived or in the trash (COMM-B03, COMM-I03). |
| NOTES-B04 | **Search** over the title, the content's words and the tags, folded as everywhere (case, Arabic letter forms, diacritics). |
| NOTES-B05 | **Sort.** Date, then when it was made, newest first; or title; or when it was made. The trash lists the latest removal first. |
| NOTES-B06 | **Bands.** `band_of(note_date, today)`: `upcoming` (after today), `today`, `week` (the six days before), `month` (the thirty days before), `earlier`. The list is grouped by band, except in the trash. Notes share the task card layout. The committee sits below the title. The note body is visible only in the record. Linked task progress sits at the trailing edge of the type and archive row (left in Arabic, right in English). Tags and the note date follow. Narrow cards wrap the facts below the title. |
| NOTES-B07 | **Record.** The reading and writing area precedes the metadata. A save carries the revision and only the fields that changed: title, content, type, date, tags. A save that changes nothing writes nothing. The content is sent as Markdown and returned also as HTML (`content_html`) made by `support::markdown::render`: tables, checklists, strikethrough, bare links, and single line breaks kept. Raw HTML, scripts and images never reach the page; links leave only over http, https or mail, in a new tab; the content, read or written, runs in the interface's direction and starts on its side, Arabic right to left and English left to right, whatever script a line is typed in, so what is typed looks as it will read: a list's bullets and boxes start on that side too (an exception to EP-B45). The cost is the caret: at the end of a line that ends in the other script, the browser draws it at the line's far end rather than beside the last word; a mention keeps its name's own direction. History names each field that changed. |
| NOTES-B08 | **Participants are the people the content mentions.** A mention is `@` and a person's whole name with no letter or digit right after it; at one `@` the longest name wins, so `@Ali Hassan` is Ali Hassan and not also Ali. Code is not read for mentions. Typing `@` in the content (not inside a word, as in an address) opens a list of up to eight people whose name holds the text after it; the arrows move through it and wrap, Enter or Tab writes the person the keys are on at the caret, Esc closes it and stays in the text, and the list stays closed for that `@` afterwards. A name that is nobody's offers "Add", which makes an external person who cannot be given tasks (`POST /notes/{note}/people`). "Add" is chosen by a click or by moving onto it with the arrows, never by Enter alone, so a line break after an `@` adds nobody; a name the directory already holds in another spelling is refused (422) and writes the mention. When the content is saved, the note's participants become exactly the people it mentions, in the same transaction. The list opens under the `@` it answers, on the solid popup surface. A mention reads as a pill, writing and reading: a small figure in place of the `@`, then the name. It is one piece: a caret or a selection that lands inside it takes the whole of it, text after it on the line opens no list, and it does not decide which way its line runs. The note's text, its search index and its downloads keep the plain `@Name` (the server marks the pill only in the page's HTML, as `<mark>`). Writing, a pill ends in a × (on the left in an Arabic line, on the right in an English one) that takes the name out of the text; the room for it is one wide blank the field keeps after a mention and never saves, and one Backspace right after a mention does the same; reading, a pill has no ×. There is no participants editor: the record lists them as chips that open the person. |
| NOTES-B09 | **Tasks.** The record lists the live tasks that name the note, open ones first, each with its complete toggle, its title as the way to its record, and a button that lets it go. A title and Enter add a task that names the note (`POST /notes/{note}/tasks`). "Attach task" lists up to fifty open top-level tasks without subtasks that name no note, asked for when the list opens, and gives the chosen one to the note (`PUT /notes/{note}/tasks/{task}`, TASKS-B22). Detach clears the link (`DELETE`). A row in the list shows how many of the note's tasks are done out of how many, counted in the list's own query. |
| NOTES-B15 | **On a person.** A person's record shows the latest five notes that mention them, leaving out the trash and the archive as the list does, and a link to `notes?person=<id>`; their card shows how many there are. |
| NOTES-B10 | **Archive.** `POST /notes/{note}/archive` sets `archived_at`, `DELETE` clears it; both carry the revision. It is in the record's menu (EP-B50). |
| NOTES-B11 | **Trash.** A delete carries an operation id; restore puts back exactly that row. Bulk delete and its undo work on one operation. Nothing is purged. |
| NOTES-B12 | **Bulk.** Archive the chosen notes (asked first), or add one tag to them. Each is one transaction. A note already archived, or already carrying the tag whatever its case, is left as it is. A note that already has ten tags stops the whole tagging, and is named. |
| NOTES-B13 | **Tags.** The tags in use on notes not in the trash, most used first, feed the facet and the tag field (the one People uses, PEOPLE-B10, with its limit of five). |
| NOTES-B23 | **Writing keys.** Enter continues a list (numbers advance, a box comes back unchecked) and ends it on an empty item; Tab and Shift+Tab nest a list line; Ctrl or Command with B, I and K wrap in bold, italic and a link, and with Shift and L make the line a task (Ctrl+T is the browser's own and never reaches the page); these are read from the physical key, so they are the same on an Arabic layout; Ctrl or Command with Enter leaves the text; an address pasted over a selection links it. A note is saved without the blank lines and spaces around its text, except the gap after a list marker that ends it: a note left on an empty item (`- `, `1. `, `- [ ] `) keeps it, so the item is still one when the note is written again. |
| NOTES-B24 | **Timed commit.** While the content is being written, a draft that differs from what was last sent is saved five seconds after it first differs, whatever is typed meanwhile. Leaving saves a moved draft and never sends the same text twice; so does the field being taken away by Back or another page. A saved value that comes back equal to one of the field's own sends leaves the draft alone; any other change re-bases it. |
| NOTES-B25 | **Checklist boxes.** Each `- [ ]` item is a real checkbox named after its item. Ticking it flips exactly that mark in the Markdown (`PATCH /notes/{note}/checklist-items/{index}`, counted from the top as the page shows them; a `- [ ]` inside a code block is not one) without opening the text. A click anywhere else on the content opens the Markdown with the caret at the clicked text; a link stays a link; the keyboard reaches the text through a button beside it. |
| NOTES-B27 | **Templates.** Meeting (Attendees, Agenda, Discussion, Decisions, Actions, Open questions) and One-on-one (Objective, Talking points as a checklist, Their updates, Feedback, Agreed actions, Next time), in English and Arabic. The create form offers them, and so does a note whose content is empty. |
| NOTES-B28 | **The window.** The content is read and written in a window inside the record: a frame with a slim bar and a desktop window's three lights at its left. Only a light that does something is lit: green maximizes the window in the record; maximized, red and yellow both bring it back. A press anywhere in the window opens the text for writing. In the record the window keeps a fixed height, scrolls inside with a visible bar, as it does maximized, and fades its last lines only while there is more below. Maximized, the same window fills most of the screen as a dialog headed by the note's title (EP-B44, `focus=content`), with the formatting in a row under the bar that stays put while the text scrolls, its tools shown only while the text is being written (reading, the row keeps the Read / Write switch and Export): Title, Subtitle, Bold, Italic, Bullet list, Checklist (which shows its shortcut), Divider. A divider goes on a line of its own after the caret's line, under a blank one, and the caret after it. With nothing selected a list tool marks the caret's line, an empty one too, and leaves the caret after it. While the text is being written the window's ground is a step lighter. The row ends with a Read / Write switch that says which of the two the reader is in and moves between them. The keyboard rests on the window when it opens and closes, not on a light. Esc leaves the text, the next closes the window, the one after closes the record. On a phone (below 768 px) the maximized window is a sheet that starts under the status bar and follows the part of the page the keyboard leaves on show. There, and on any touch screen, its bar has a back button of 44 px at the side the language starts from in place of the lights. The formatting row fits from 320 px up in both languages: Improve with AI takes a shorter name below 430 px and its icon alone below 360 px, and is always announced in full. |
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
| POST | `/notes/{note}/people` | `note_people::store` |
| POST | `/notes/{note}/tasks` | `note_tasks::store` |
| PUT, DELETE | `/notes/{note}/tasks/{task}` | `note_tasks::update`, `destroy` |
| POST | `/notes/deletions` | `note_deletions::store` |
| DELETE | `/notes/deletions/{op}` | `note_deletions::destroy` |
| POST | `/notes/archives` | `note_bulk_archives::store` |
| POST | `/notes/tags` | `note_bulk_tags::store` |

## UI

- **Row:** the title, then the first two tags (hidden on a phone), the type, an Archived mark when it applies, and the date in words (today, tomorrow, yesterday, "n days ago" up to five days back, else the date).
- **Record:** the title; a property sheet with type, date, committee and tags; the content in its window; then the participants and the tasks. Archive in the menu; trash, restore and History from the framework.
- **Content before its save answers:** the words as typed, unformatted, because the formatted text is made by the server.

## Differences from the original

- Markdown is rendered on the server by `comrak` and made safe by `ammonia`; the original rendered it in the browser.
- NOTES-B29 is new here; the original has no download. The PDF is set by Typst (`typst-as-lib`) in IBM Plex Sans Arabic, carried in `resources/fonts` under the SIL Open Font License; the Word file is written by `docx-rs` in Arial. The font has no italic or fixed-width face, so in the PDF italic text and code are set upright in it. Direction is decided once for the whole file, not block by block as on the page.
- Participants are a plain join table kept by the framework's `sync`: a mention removed deletes the row. The original soft-deleted it; nothing reads the old rows, so they are not kept.
- A note's tasks are a resource of the note (`/notes/{note}/tasks`), not a field sent to `/tasks`: the framework skills ask for a sub-resource where an operation is not one of a resource's own.
- Mention pills are new here; the original showed a mention as plain text.
- A person renamed after being mentioned drops out of the note at its next content save, as in the original: the mention is the text.
- A checklist box is ticked by a request of its own, so the count of boxes is the server's.
- The window and its three lights are new here; the original showed the content bare and expanded it from a button on the label row.
- Bulk actions name the notes and not their revisions: neither loses anything a reader wrote.
- Types and templates are fixed; the original read them from settings.
- The maximized text fills the window with a small margin, as a notepad does, and is not held to a reading measure.

## Tests

- `tests/suite/notes.rs`, `tests/suite/note_views.rs`, `tests/suite/note_editing.rs`: each endpoint as a guest, with invalid input, and working, with the database state.
- `tests/suite/note_participants.rs`: what counts as a mention, participants after a save, someone in the trash, the person facet, a new name added once, and the notes on a person.
- `tests/suite/note_tasks.rs`: a guest, a task added, the attach rule, detach, History, and a note in the trash.
- `tests/suite/note_exports.rs`: a guest, an unknown kind of file, both downloads with their names, hostile text in the PDF, and direction in the Word file.
- `tests/suite/markdown.rs`: what the renderer lets through and drops, a box flipped wherever it sits, the search text.
- `components/markdown/*.test.ts(x)`, `components/NoteWindow.test.tsx`, `pages/notes/*.test.tsx`; `e2e/records.spec.ts`: NOTES-B28 on a phone.

## Out of scope

AI refine, suggest and review; voice memos; types and templates managed in settings; the Home summary; global search; merging tags; purging the trash; a date-range facet; comments on notes (the original rules them out, ADR 0012).
