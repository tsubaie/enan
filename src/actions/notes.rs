use laravel::auth::Authorizable;
use laravel::db::{self, Builder, Condition};
use laravel::model::{Relation, create};
use laravel::pagination::Paginator;
use laravel::str::Uuid;
use laravel::task;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{Sometimes, invalid};
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::audit;
use crate::actions::committees::{self, CommitteeChoice};
use crate::actions::embeddings;
use crate::actions::people::{Assignee, TagCount, distinct};
use crate::events::NoteMentioned;
use crate::models::{Note, NotePolicy, NoteType, Person, Task, User, ViewerScope};
use crate::support::embeddings::EmbeddingEntity;
use crate::support::export::{Document, Format};
use crate::support::json_schema::{Day, Moment};
use crate::support::markdown;
use crate::support::notes::{Band, MentionTarget, NoteSort, NoteView, band_of, mentioned, search_text};
use crate::support::search::normalize;
use crate::support::tasks::today;

pub mod tasks;

const PAGE: u64 = 20;

/// NOTES-I03.
pub const TAG_LIMIT: usize = 5;

#[laravel::query]
#[derive(JsonSchema)]
pub struct NoteFilters {
    pub view: Option<NoteView>,
    pub sort: Option<NoteSort>,
    #[validate(max_length(200))]
    pub q: Option<String>,
    pub note_type: Option<NoteType>,
    #[validate(max_length(50))]
    pub tag: Option<String>,
    pub person: Option<Uuid>,
    pub committee: Option<Uuid>,
    /// The web's open record; the API has an address for each.
    #[schemars(skip)]
    pub panel: Option<Uuid>,
}

impl NoteFilters {
    pub fn query(&self, viewer: Option<ViewerScope>) -> NoteQuery {
        NoteQuery {
            view: self.view.unwrap_or_default(),
            sort: self.sort,
            search: self.q.clone(),
            note_type: self.note_type,
            tag: self.tag.clone(),
            person: self.person,
            committee: self.committee,
            viewer,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct NoteQuery {
    pub view: NoteView,
    pub sort: Option<NoteSort>,
    pub search: Option<String>,
    pub note_type: Option<NoteType>,
    pub tag: Option<String>,
    /// NOTES-B03: only the notes this person takes part in.
    pub person: Option<Uuid>,
    pub committee: Option<Uuid>,
    pub viewer: Option<ViewerScope>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NoteCounts {
    pub all: u64,
    pub this_week: u64,
    pub board_meeting: u64,
    pub executive_meeting: u64,
    pub sector_meeting: u64,
    pub one_on_one: u64,
    pub personal: u64,
    pub other: u64,
    pub archived: u64,
    pub trash: u64,
}

#[laravel::input(fills = Note)]
#[validate(authorize(NotePolicy::create))]
pub struct NewNote {
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(max_length(50000))]
    pub content: Option<String>,
    pub note_type: Option<NoteType>,
    /// NOTES-B01: the workspace's today when the form leaves it out.
    #[fill(skip)]
    pub note_date: Option<Date>,
    /// COMM-B03, ACCESS-I05: checked in `add` after visibility so hidden and missing IDs match.
    pub committee_id: Option<Uuid>,
}

#[laravel::input(fills = Note)]
#[validate(authorize(NotePolicy::view, route))]
pub struct EditNote {
    #[fill(skip)]
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    pub title: Sometimes<String>,
    #[validate(max_length(50000))]
    pub content: Sometimes<Option<String>>,
    pub note_type: Sometimes<Option<NoteType>>,
    pub note_date: Sometimes<Date>,
    pub committee_id: Sometimes<Option<Uuid>>,
    #[fill(skip)]
    // The limit is checked against the note (`over_tagged`): one saved with more, when ten were
    // allowed, must still be able to lose them.
    #[validate(max_items(10), each(required, max_length(50)))]
    pub tags: Sometimes<Vec<String>>,
}

impl EditNote {
    /// True when the patch touches only the markdown body (allowed for mentioned participants).
    pub fn content_only(&self) -> bool {
        self.title.present().is_none()
            && self.note_type.present().is_none()
            && self.note_date.present().is_none()
            && self.committee_id.present().is_none()
            && self.tags.present().is_none()
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct NoteRow {
    pub id: Uuid,
    pub revision: i64,
    pub title: String,
    pub note_type: Option<NoteType>,
    #[schemars(with = "Day")]
    pub note_date: Date,
    pub band: Band,
    pub tags: Vec<String>,
    #[schemars(with = "Option<Moment>")]
    pub archived_at: Option<Timestamp>,
    pub committee: Option<CommitteeChoice>,
    /// NOTES-B09: the tasks that came out of the note, when the list counted them.
    pub open_tasks: u64,
    pub done_tasks: u64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct NoteDetail {
    #[serde(flatten)]
    pub row: NoteRow,
    pub content: Option<String>,
    /// NOTES-B07: the content as HTML that is safe to show.
    pub content_html: String,
    /// NOTES-B08: the people the content mentions.
    pub participants: Vec<Assignee>,
    /// NOTES-B09.
    pub tasks: Vec<tasks::NoteTask>,
    #[schemars(with = "Moment")]
    pub created_at: Timestamp,
    #[schemars(with = "Moment")]
    pub updated_at: Timestamp,
    #[schemars(with = "Option<Moment>")]
    pub deleted_at: Option<Timestamp>,
    pub deleted_op_id: Option<Uuid>,
    pub activity: Vec<audit::Activity>,
    pub can_edit: bool,
    pub can_delete: bool,
}

/// What became of a bulk tag: NOTES-B12 changes every chosen note or none.
pub enum Tagging {
    Done,
    /// The titles of the notes that already carry every tag they can.
    Full(Vec<String>),
}

impl NoteRow {
    fn of(note: Note, today: Date) -> Self {
        Self {
            band: band_of(note.note_date, today),
            open_tasks: note.open_tasks.count(),
            done_tasks: note.tasks.count().saturating_sub(note.open_tasks.count()),
            committee: note
                .committee
                .try_loaded()
                .and_then(Option::as_ref)
                .map(CommitteeChoice::from),
            id: note.id,
            revision: note.revision,
            title: note.title,
            note_type: note.note_type,
            note_date: note.note_date,
            tags: note.tags.0,
            archived_at: note.archived_at,
        }
    }
}

pub async fn list(query: &NoteQuery, page: Option<u64>) -> laravel::Result<Paginator<NoteRow>> {
    list_page(query, PAGE, page).await
}

pub async fn list_page(query: &NoteQuery, per_page: u64, page: Option<u64>) -> laravel::Result<Paginator<NoteRow>> {
    let today = today()?;
    let notes = narrowed(query).filter(in_view(query.view, searching(query), today));

    let notes = match (query.sort, query.view) {
        (Some(NoteSort::Title), _) => notes.order_by(db::raw!("lower(title)")),
        (Some(NoteSort::CreatedAt), _) => notes.order_by(Note::created_at.desc()),
        (None, NoteView::Trash) => notes.order_by(Note::deleted_at.desc()),
        (None, _) => notes.order_by(Note::note_date.desc()).order_by(Note::created_at.desc()),
    };
    let page = counted(notes, query.viewer)
        .order_by(Note::id.desc())
        .with(Note::committee)
        .paginate(per_page)
        .page(page)
        .await?;

    Ok(page.map(|note| NoteRow::of(note, today)))
}

/// COMM-B03: the latest notes of a committee that are not archived, as the notes list shows them.
pub async fn of_committee(committee: Uuid, viewer: Option<ViewerScope>) -> laravel::Result<Vec<NoteRow>> {
    let today = today()?;
    let notes = counted(Note::query(), viewer)
        .filter(Note::committee_id.eq(committee) & Note::live() & !Note::archived())
        .filter(Note::visible_to(viewer))
        .order_by(Note::note_date.desc())
        .order_by(Note::created_at.desc())
        .order_by(Note::id.desc())
        .limit(PAGE)
        .get()
        .await?;

    Ok(notes.into_iter().map(|note| NoteRow::of(note, today)).collect())
}

fn counted(notes: Builder<Note>, viewer: Option<ViewerScope>) -> Builder<Note> {
    let scope = Task::directly_visible_to(viewer);
    notes
        .with_count_where(Note::tasks, scope.clone())
        .with_count_where(Note::open_tasks, scope)
}

/// NOTES-B02: each view counted under the search and facets the list is under.
pub async fn counts(query: &NoteQuery) -> laravel::Result<NoteCounts> {
    let today = today()?;
    let week_start = today.saturating_sub(6.days());
    let include_archived = searching(query);
    let count = |sum: Option<i64>| u64::try_from(sum.unwrap_or(0)).unwrap_or(0);

    let tally: Tally = narrowed(query)
        .select_column(Note::id)
        .select([
            db::raw!("count(*) filter (where deleted_at is null and ({include_archived} or archived_at is null))")
                .alias("all"),
            db::raw!(
                "count(*) filter (where deleted_at is null and ({include_archived} or archived_at is null) \
                 and note_date between {week_start} and {today})"
            )
            .alias("this_week"),
            db::raw!(
                "count(*) filter (where deleted_at is null and ({include_archived} or archived_at is null) \
                 and note_type = 'board_meeting')"
            )
            .alias("board_meeting"),
            db::raw!(
                "count(*) filter (where deleted_at is null and ({include_archived} or archived_at is null) \
                 and note_type = 'executive_meeting')"
            )
            .alias("executive_meeting"),
            db::raw!(
                "count(*) filter (where deleted_at is null and ({include_archived} or archived_at is null) \
                 and note_type = 'sector_meeting')"
            )
            .alias("sector_meeting"),
            db::raw!(
                "count(*) filter (where deleted_at is null and ({include_archived} or archived_at is null) \
                 and note_type = 'one_on_one')"
            )
            .alias("one_on_one"),
            db::raw!(
                "count(*) filter (where deleted_at is null and ({include_archived} or archived_at is null) \
                 and note_type = 'personal')"
            )
            .alias("personal"),
            db::raw!(
                "count(*) filter (where deleted_at is null and ({include_archived} or archived_at is null) \
                 and note_type = 'other')"
            )
            .alias("other"),
            db::raw!("count(*) filter (where deleted_at is null and archived_at is not null)").alias("archived"),
            db::raw!("count(*) filter (where deleted_at is not null)").alias("trash"),
        ])
        .first()
        .await?
        .unwrap_or_default();

    Ok(NoteCounts {
        all: count(tally.all),
        this_week: count(tally.this_week),
        board_meeting: count(tally.board_meeting),
        executive_meeting: count(tally.executive_meeting),
        sector_meeting: count(tally.sector_meeting),
        one_on_one: count(tally.one_on_one),
        personal: count(tally.personal),
        other: count(tally.other),
        archived: count(tally.archived),
        trash: count(tally.trash),
    })
}

pub async fn detail(mut note: Note, viewer: &User) -> laravel::Result<NoteDetail> {
    let can_edit = viewer.can(NotePolicy::update, &note).await?;
    let can_delete = viewer.can(NotePolicy::delete, &note).await?;
    let scope = viewer.viewer_scope().await?;
    note.load(Note::committee).await?;
    let task_scope = Task::directly_visible_to(scope);
    note.load_count((
        Note::tasks.query(|tasks| tasks.filter(task_scope.clone())),
        Note::open_tasks.query(|tasks| tasks.filter(task_scope.clone())),
    ))
    .await?;

    let participants = note
        .participants()
        .query()
        .order_by(db::raw!("lower(full_name)"))
        .order_by(Person::id)
        .get()
        .await?;

    let names: Vec<&str> = participants.iter().map(|person| person.full_name.as_str()).collect();

    Ok(NoteDetail {
        content_html: markdown::render(note.content.as_deref().unwrap_or_default(), &names),
        participants: participants.into_iter().map(Assignee::from).collect(),
        tasks: tasks::list(&note, scope).await?,
        content: note.content.clone(),
        created_at: note.created_at,
        updated_at: note.updated_at,
        deleted_at: note.deleted_at,
        deleted_op_id: note.deleted_op_id,
        activity: audit::history(note.id, note.created_at, "", Vec::new()).await?,
        can_edit,
        can_delete,
        row: NoteRow::of(note, today()?),
    })
}

/// NOTES-B29: the note as a file, with the name it is saved under. Setting a long note takes a
/// moment of processor time, so it runs beside the requests, not among them.
pub async fn export(note: Note, format: Format) -> laravel::Result<(String, Vec<u8>)> {
    let name = format!("{}.{}", file_stem(&note.title), format.extension());
    let file = task::spawn_blocking(move || {
        Document {
            title: &note.title,
            subtitle: &note.note_date.to_string(),
            markdown: note.content.as_deref().unwrap_or_default(),
        }
        .render(format)
    })
    .await??;

    Ok((name, file))
}

/// A title as a file name any system takes: no path marks, and short enough to keep its ending.
fn file_stem(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|letter| match letter {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            letter if letter.is_control() => ' ',
            letter => letter,
        })
        .take(80)
        .collect();

    match stem.trim().trim_matches('.') {
        "" => "note".to_owned(),
        stem => stem.to_owned(),
    }
}

pub async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<NoteDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(note) = Note::find(id).await? else {
        return Ok(None);
    };

    if !user.can(NotePolicy::view, &note).await? {
        return Ok(None);
    }

    detail(note, user).await.map(Some)
}

/// Authorized note creation shared by the web handler and the MCP connector (MCP-B18).
pub async fn add(user: &User, input: NewNote) -> laravel::Result<Note> {
    user.authorize(NotePolicy::create, ()).await?;

    if let Some(committee_id) = input.committee_id {
        committees::authorize_work(user, committee_id).await?;
    }

    create(user, input).await
}

/// Authorized note update shared by the web handler and the MCP connector (MCP-B18).
pub async fn change(user: &User, note: &Note, input: EditNote) -> laravel::Result<i64> {
    if input.content_only() {
        user.authorize(NotePolicy::update_content, note).await?;
    } else {
        user.authorize(NotePolicy::update, note).await?;
    }

    if let Some(Some(committee_id)) = input.committee_id.present()
        && Some(*committee_id) != note.committee_id
    {
        committees::authorize_work(user, *committee_id).await?;
    }

    if over_tagged(note, &input) {
        invalid!(tags => "rule_violation");
    }

    let Some(revision) = update(user, note, input).await? else {
        invalid!(revision => "conflict");
    };

    Ok(revision)
}

async fn create(user: &User, input: NewNote) -> laravel::Result<Note> {
    let input = NewNote {
        content: input.content.as_deref().and_then(markdown::settle),
        ..input
    };
    let note_date = match input.note_date {
        Some(date) => date,
        None => today()?,
    };

    let search_text = search_text(&input.title, input.content.as_deref(), &[]);

    let note = db::transaction(async |_| {
        let note = create!(Note {
            search_text,
            note_date: note_date,
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await?;

        mention(user, &note, note.content.as_deref()).await?;

        Ok(note)
    })
    .await?;

    embeddings::mark_dirty(EmbeddingEntity::Note, note.id).await?;

    Ok(note)
}

/// Who a save added to and took off the note's participants.
struct Mentions {
    added: Vec<Uuid>,
    removed: Vec<Uuid>,
}

/// NOTES-B08: the note's participants become the people its content mentions, no more and no fewer.
async fn mention(user: &User, note: &Note, content: Option<&str>) -> laravel::Result<Mentions> {
    let content = content.unwrap_or_default();
    // Someone in the trash stays a participant while the content names them (NOTES-I04).
    let people = match content.contains('@') {
        true => {
            db::query!("SELECT id, full_name FROM people")
                .select_as::<MentionTarget>()
                .await?
        }
        false => Vec::new(),
    };

    let changes = note.people().sync(mentioned(content, &people)).await?;

    if !changes.attached.is_empty() {
        NoteMentioned {
            note_id: note.id,
            person_ids: changes.attached.clone(),
            actor_id: user.id,
        }
        .dispatch()
        .await?;
    }

    Ok(Mentions {
        added: changes.attached,
        removed: changes.detached,
    })
}

/// NOTES-I03: whether the edit would leave the note with more tags than a note may have. A note that
/// already has more may keep or lose them, never gain one.
fn over_tagged(note: &Note, input: &EditNote) -> bool {
    input
        .tags
        .present()
        .is_some_and(|tags| tags.len() > TAG_LIMIT && tags.len() > note.tags.0.len())
}

/// The revision the editor now holds, or `None` when the note has changed since they loaded it.
async fn update(user: &User, note: &Note, mut input: EditNote) -> laravel::Result<Option<i64>> {
    if let Sometimes::Present(content) = &mut input.content {
        *content = content.as_deref().and_then(markdown::settle);
    }
    let tags = input.tags.present().map(|tags| distinct(tags));
    let content = match input.content.present() {
        Some(content) => content.as_deref(),
        None => note.content.as_deref(),
    };

    let mut save = at_revision(note, input.revision)
        .filter(Note::live())
        .update()
        .fill(&input)
        .increment(Note::revision, 1)
        .updated_by(user.id)
        .search_text(search_text(
            input.title.present().unwrap_or(&note.title),
            content,
            tags.as_deref().unwrap_or(&note.tags.0),
        ));

    let title = input.title.present().unwrap_or(&note.title);
    let mut changed = changes(note, &input, title).await?;
    let rewritten = changed.iter().any(|(action, _)| *action == "note.content_changed");

    if let Some(tags) = tags {
        if tags != note.tags.0 {
            changed.push((
                "note.tags_changed",
                audit::Changes::new().named(title).diff(
                    "tags",
                    (!note.tags.0.is_empty()).then(|| note.tags.0.join(", ")),
                    (!tags.is_empty()).then(|| tags.join(", ")),
                ),
            ));
        }
        save = save.tags(tags);
    }
    // Nothing changed: keep the revision and audit log quiet, but still refuse stale revisions or trashed notes.
    if changed.is_empty() {
        let current = at_revision(note, input.revision).filter(Note::live()).exists().await?;

        return Ok(current.then_some(input.revision));
    }

    let saved = db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(None);
        }

        let mentions = match rewritten {
            true => Some(mention(user, note, content).await?),
            false => None,
        };

        for (action, mut diff) in changed {
            if let Some(mentions) = mentions.as_ref().filter(|_| action == "note.content_changed") {
                diff = diff
                    .about("people_added", audit::people(&mentions.added).await?)
                    .about("people_removed", audit::people(&mentions.removed).await?);
            }

            audit::record_diff(user, action, note.id, diff).await?;
        }

        Ok(Some(input.revision + 1))
    })
    .await?;

    if saved.is_some() {
        embeddings::mark_dirty(EmbeddingEntity::Note, note.id).await?;
    }

    Ok(saved)
}

async fn changes(note: &Note, input: &EditNote, title: &str) -> laravel::Result<Vec<(&'static str, audit::Changes)>> {
    let mut out = Vec::new();
    let named = || audit::Changes::new().named(title);

    if let Some(next) = input.title.present()
        && *next != note.title
    {
        out.push((
            "note.title_changed",
            named().diff("title", Some(note.title.clone()), Some(next.clone())),
        ));
    }
    if let Some(next) = input.content.present()
        && *next != note.content
    {
        out.push((
            "note.content_changed",
            named().diff("content", note.content.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.note_type.present()
        && *next != note.note_type
    {
        out.push((
            "note.type_changed",
            named().diff(
                "type",
                note.note_type.as_ref().and_then(audit::label),
                next.as_ref().and_then(audit::label),
            ),
        ));
    }
    if let Some(next) = input.note_date.present()
        && *next != note.note_date
    {
        out.push((
            "note.date_changed",
            named().diff("date", Some(note.note_date.to_string()), Some(next.to_string())),
        ));
    }
    if let Some(next) = input.committee_id.present()
        && *next != note.committee_id
    {
        let from = audit::committee(note.committee_id).await?;
        let to = audit::committee(*next).await?;
        out.push(("note.committee_changed", named().reference("committee", from, to)));
    }

    Ok(out)
}

/// NOTES-B25: flips one checklist box of the content. `None` when the content has no such box.
pub async fn toggle_item(user: &User, note: &Note, index: usize, revision: i64) -> laravel::Result<Option<bool>> {
    let Some(content) = markdown::toggle_task(note.content.as_deref().unwrap_or_default(), index) else {
        return Ok(None);
    };

    let save = at_revision(note, revision)
        .filter(Note::live())
        .update()
        .increment(Note::revision, 1)
        .updated_by(user.id)
        .content(content);

    let saved = changed(user, note, "note.content_changed", save).await?;
    if saved {
        embeddings::mark_dirty(EmbeddingEntity::Note, note.id).await?;
    }

    Ok(Some(saved))
}

/// NOTES-B10.
pub async fn archive(user: &User, note: &Note, revision: i64) -> laravel::Result<bool> {
    let save = at_revision(note, revision)
        .filter(Note::live() & !Note::archived())
        .update()
        .increment(Note::revision, 1)
        .updated_by(user.id)
        .archived_at(laravel::now());

    changed(user, note, "note.archived", save).await
}

pub async fn unarchive(user: &User, note: &Note, revision: i64) -> laravel::Result<bool> {
    let save = at_revision(note, revision)
        .filter(Note::live() & Note::archived())
        .update()
        .increment(Note::revision, 1)
        .updated_by(user.id)
        .archived_at(None::<Timestamp>);

    changed(user, note, "note.unarchived", save).await
}

/// NOTES-B11, NOTES-I07: the trash leaves `archived_at` as it was.
pub async fn delete(user: &User, note: &Note, revision: i64, op: Uuid) -> laravel::Result<bool> {
    let save = at_revision(note, revision)
        .filter(Note::live())
        .update()
        .increment(Note::revision, 1)
        .deleted_at(laravel::now())
        .deleted_op_id(op)
        .updated_by(user.id);

    let deleted = changed(user, note, "note.deleted", save).await?;
    if deleted {
        embeddings::delete_for(EmbeddingEntity::Note, &[note.id]).await?;
    }

    Ok(deleted)
}

pub async fn restore(user: &User, note: &Note, revision: i64, op: Uuid) -> laravel::Result<bool> {
    let restored = db::transaction(async |_| {
        let removed = at_revision(note, revision).filter(Note::deleted_op_id.eq(op));

        Ok(put_back(user, removed).await?.len() == 1)
    })
    .await?;

    if restored {
        embeddings::mark_dirty(EmbeddingEntity::Note, note.id).await?;
    }

    Ok(restored)
}

pub async fn delete_many(user: &User, op: Uuid, ids: &[Uuid]) -> laravel::Result<u64> {
    // A delete loses nothing a reader wrote and can be undone, so it does not name revisions.
    let query = Note::query()
        .filter(Note::id.is_in(ids) & Note::live())
        .filter(Note::editable_to(user));
    let delete = query
        .update()
        .increment(Note::revision, 1)
        .deleted_at(laravel::now())
        .deleted_op_id(op)
        .updated_by(user.id);

    let (deleted, deleted_ids) = db::transaction(async |_| {
        let deleted = delete.await?;

        // A request that arrives twice has nothing left to delete, and must not audit the first one's rows again.
        if deleted == 0 {
            return Ok((0, Vec::new()));
        }

        let notes = of_operation(op)
            .filter(Note::id.is_in(ids) & Note::updated_by.eq(user.id))
            .get()
            .await?;
        let deleted_ids: Vec<Uuid> = notes.iter().map(|note| note.id).collect();

        for note in notes {
            audit::record_diff(
                user,
                "note.deleted",
                note.id,
                audit::Changes::new()
                    .named(&note.title)
                    .removed("title", Some(note.title.clone())),
            )
            .await?;
        }

        Ok((deleted, deleted_ids))
    })
    .await?;

    if !deleted_ids.is_empty() {
        embeddings::delete_for(EmbeddingEntity::Note, &deleted_ids).await?;
    }

    Ok(deleted)
}

pub async fn restore_operation(user: &User, op: Uuid) -> laravel::Result<u64> {
    let query = of_operation(op).filter(Note::editable_to(user));
    let ids = db::transaction(async |_| put_back(user, query).await).await?;
    if !ids.is_empty() {
        embeddings::mark_dirty_many(EmbeddingEntity::Note, &ids).await?;
    }

    Ok(ids.len() as u64)
}

/// NOTES-B12: a note that is already archived is left as it is.
pub async fn archive_many(user: &User, ids: &[Uuid]) -> laravel::Result<()> {
    db::transaction(async |_| {
        let query = Note::query()
            .filter(Note::id.is_in(ids) & Note::live() & !Note::archived())
            .filter(Note::editable_to(user));
        let notes = query.get().await?;

        for note in notes {
            Note::query()
                .filter(Note::id.eq(note.id))
                .update()
                .increment(Note::revision, 1)
                .updated_by(user.id)
                .archived_at(laravel::now())
                .await?;
            audit::record(user, "note.archived", note.id, None).await?;
        }

        Ok(())
    })
    .await
}

/// NOTES-B12: a note that has the tag is left as it is; one that is full stops the whole request.
pub async fn tag_many(user: &User, ids: &[Uuid], tag: &str) -> laravel::Result<Tagging> {
    let tag = tag.trim();

    let (outcome, tagged_ids) = db::transaction(async |_| {
        let query = Note::query()
            .filter(Note::id.is_in(ids) & Note::live())
            .filter(Note::editable_to(user));
        let notes = query.get().await?;
        let untagged: Vec<Note> = notes
            .into_iter()
            .filter(|note| {
                !note
                    .tags
                    .0
                    .iter()
                    .any(|other| other.to_lowercase() == tag.to_lowercase())
            })
            .collect();
        let full: Vec<String> = untagged
            .iter()
            .filter(|note| note.tags.0.len() >= TAG_LIMIT)
            .map(|note| note.title.clone())
            .collect();

        if !full.is_empty() {
            return Ok((Tagging::Full(full), Vec::new()));
        }

        let mut tagged_ids = Vec::with_capacity(untagged.len());
        for note in untagged {
            let mut tags = note.tags.0;
            tags.push(tag.to_owned());

            Note::query()
                .filter(Note::id.eq(note.id))
                .update()
                .increment(Note::revision, 1)
                .updated_by(user.id)
                .search_text(search_text(&note.title, note.content.as_deref(), &tags))
                .tags(tags)
                .await?;
            audit::record(user, "note.tags_changed", note.id, None).await?;
            tagged_ids.push(note.id);
        }

        Ok((Tagging::Done, tagged_ids))
    })
    .await?;

    if !tagged_ids.is_empty() {
        embeddings::mark_dirty_many(EmbeddingEntity::Note, &tagged_ids).await?;
    }

    Ok(outcome)
}

/// NOTES-B13: the tags in use on notes not in the trash, most used first.
// The query builder cannot read from `jsonb_array_elements_text`, so this one statement is SQL; it carries no input.
pub async fn tags(viewer: Option<ViewerScope>) -> laravel::Result<Vec<TagCount>> {
    match viewer {
        None => {
            db::query!(
                "SELECT tag.value AS tag, COUNT(*) AS count
                 FROM notes, jsonb_array_elements_text(notes.tags) AS tag(value)
                 WHERE notes.deleted_at IS NULL
                 GROUP BY tag.value
                 ORDER BY COUNT(*) DESC, lower(tag.value), tag.value"
            )
            .select_as::<TagCount>()
            .await
        }
        Some(viewer) => {
            let user_id = viewer.user_id;
            let person_id = viewer.person_id;

            db::query!(
                "SELECT tag.value AS tag, COUNT(*) AS count
                 FROM notes, jsonb_array_elements_text(notes.tags) AS tag(value)
                 WHERE notes.deleted_at IS NULL
                   AND (
                       notes.created_by = {user_id}
                       OR ({person_id}::uuid IS NOT NULL AND EXISTS (
                           SELECT 1 FROM note_person
                           WHERE note_person.note_id = notes.id
                             AND note_person.person_id = {person_id}
                       ))
                   )
                 GROUP BY tag.value
                 ORDER BY COUNT(*) DESC, lower(tag.value), tag.value"
            )
            .select_as::<TagCount>()
            .await
        }
    }
}

/// One fenced write and its audit entry: `false` when the note was not at that revision, or not in that state.
async fn changed(
    user: &User,
    note: &Note,
    action: &str,
    save: impl IntoFuture<Output = laravel::Result<u64>>,
) -> laravel::Result<bool> {
    db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(false);
        }

        audit::record(user, action, note.id, None).await?;

        Ok(true)
    })
    .await
}

async fn put_back(user: &User, removed: Builder<Note>) -> laravel::Result<Vec<Uuid>> {
    let notes = removed.filter(Note::trashed()).get().await?;

    if notes.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<Uuid> = notes.iter().map(|note| note.id).collect();

    Note::query()
        .filter(Note::id.is_in(&ids))
        .update()
        .increment(Note::revision, 1)
        .deleted_at(None::<Timestamp>)
        .deleted_op_id(None::<Uuid>)
        .updated_by(user.id)
        .await?;

    for id in &ids {
        audit::record(user, "note.restored", *id, None).await?;
    }

    Ok(ids)
}

fn at_revision(note: &Note, revision: i64) -> Builder<Note> {
    Note::query().filter(Note::id.eq(note.id) & Note::revision.eq(revision))
}

fn of_operation(op: Uuid) -> Builder<Note> {
    Note::query().filter(Note::trashed() & Note::deleted_op_id.eq(op))
}

fn searching(query: &NoteQuery) -> bool {
    query.search.as_deref().is_some_and(|search| !search.trim().is_empty())
}

/// NOTES-B02: an archived note shows outside Archived and Trash only to a search.
fn in_view(view: NoteView, searching: bool, today: Date) -> Condition {
    let shown = if searching {
        Note::live()
    } else {
        Note::live() & !Note::archived()
    };

    match view {
        NoteView::All => shown,
        NoteView::ThisWeek => shown & Note::note_date.between(today.saturating_sub(6.days()), today),
        NoteView::Archived => Note::live() & Note::archived(),
        NoteView::Trash => Note::trashed(),
        typed => shown & Note::note_type.eq(typed.note_type()),
    }
}

fn narrowed(query: &NoteQuery) -> Builder<Note> {
    let phrase = query.search.as_deref().map(|search| normalize(search.trim()));

    Note::query()
        .filter(Note::visible_to(query.viewer))
        .filter(
            phrase
                .filter(|phrase| !phrase.is_empty())
                .map(|phrase| Note::search_text.contains(phrase)),
        )
        .filter(Note::note_type.eq_if_some(query.note_type))
        .filter(query.tag.as_deref().map(|tag| Note::tags.json_contains(tag)))
        .filter(
            query
                .person
                .map(|person| Note::participants.exists_where(Person::id.eq(person))),
        )
        .filter(Note::committee_id.eq_if_some(query.committee))
}

#[derive(db::FromRow, Default)]
struct Tally {
    all: Option<i64>,
    this_week: Option<i64>,
    board_meeting: Option<i64>,
    executive_meeting: Option<i64>,
    sector_meeting: Option<i64>,
    one_on_one: Option<i64>,
    personal: Option<i64>,
    other: Option<i64>,
    archived: Option<i64>,
    trash: Option<i64>,
}
