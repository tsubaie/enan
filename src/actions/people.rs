use laravel::auth::Authorizable;
use laravel::db::{self, Builder, Condition};
use laravel::model::create;
use laravel::pagination::Paginator;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::Sometimes;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::tasks::Progress;
use crate::actions::{audit, comments, embeddings};
use crate::models::{
    Note, Person, PersonKind, PersonPolicy, Role, Task, TaskPriority, TaskStatus, User, UserPolicy, ViewerScope,
};
use crate::support::embeddings::EmbeddingEntity;
use crate::support::json_schema::{Day, Moment};
use crate::support::people::{PersonView, search_text};
use crate::support::search::normalize;
use crate::support::tasks::{Band, band_of, overdue_before, past_cutoff, today};

const PAGE: u64 = 20;

const ASSIGNED_SHOWN: u64 = 5;
const NOTES_SHOWN: u64 = 5;

#[laravel::query]
#[derive(JsonSchema)]
pub struct PersonFilters {
    pub view: Option<PersonView>,
    #[validate(max_length(200))]
    pub q: Option<String>,
    #[validate(max_length(50))]
    pub tag: Option<String>,
    #[validate(max_length(500))]
    pub organization: Option<String>,
    /// The web's open record; the API has an address for each.
    #[schemars(skip)]
    pub panel: Option<Uuid>,
}

impl PersonFilters {
    pub fn query(&self, viewer: Option<ViewerScope>) -> PersonQuery {
        PersonQuery {
            view: self.view.unwrap_or_default(),
            search: self.q.clone(),
            tag: self.tag.clone(),
            organization: self.organization.clone(),
            viewer,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PersonQuery {
    pub view: PersonView,
    pub search: Option<String>,
    pub tag: Option<String>,
    pub organization: Option<String>,
    pub viewer: Option<ViewerScope>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PersonCounts {
    pub all: u64,
    pub assignable: u64,
    pub internal: u64,
    pub external: u64,
    pub trash: u64,
}

#[laravel::input(fills = Person)]
#[validate(authorize(PersonPolicy::create))]
pub struct NewPerson {
    #[validate(required, max_length(500))]
    pub full_name: String,
    #[serde(default)]
    pub kind: PersonKind,
    #[serde(default)]
    pub is_assignable: bool,
    #[validate(max_length(50000))]
    pub notes: Option<String>,
    /// PEOPLE-I01: the member has seen that the name is taken and wants a second person of that name.
    #[fill(skip)]
    #[serde(default)]
    pub confirm_duplicate: bool,
}

#[laravel::input(fills = Person)]
#[validate(authorize(PersonPolicy::update, route))]
pub struct EditPerson {
    #[fill(skip)]
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    pub full_name: Sometimes<String>,
    #[validate(max_length(500))]
    pub display_name: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub honorific: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub organization: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub role_title: Sometimes<Option<String>>,
    pub kind: Sometimes<PersonKind>,
    #[validate(email, max_length(500))]
    pub email: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub phone: Sometimes<Option<String>>,
    #[validate(max_length(50000))]
    pub notes: Sometimes<Option<String>>,
    #[fill(skip)]
    #[validate(max_items(5), each(required, max_length(50)))]
    pub tags: Sometimes<Vec<String>>,
    pub is_assignable: Sometimes<bool>,
    #[validate(min_value(0), max_value(359))]
    pub color_hue: Sometimes<Option<i64>>,
    #[validate(max_length(2))]
    pub initials: Sometimes<Option<String>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PersonRow {
    pub id: Uuid,
    pub revision: i64,
    pub full_name: String,
    pub display_name: Option<String>,
    pub honorific: Option<String>,
    pub organization: Option<String>,
    pub role_title: Option<String>,
    pub kind: PersonKind,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub tags: Vec<String>,
    pub is_assignable: bool,
    pub color_hue: Option<i64>,
    pub initials: Option<String>,
    /// PEOPLE-B02: the live tasks this person owns that are not completed, and how many of those are late.
    pub open_tasks: u64,
    pub late_tasks: u64,
    /// The live notes that mention this person (NOTES-B15).
    pub note_count: u64,
}

/// NOTES-B15: a note as the record of someone it mentions lists it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct MentioningNote {
    pub id: Uuid,
    pub title: String,
    #[schemars(with = "Day")]
    pub note_date: Date,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PersonAccount {
    pub id: Uuid,
    pub email: String,
    pub role: Role,
    pub is_active: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PersonDetail {
    #[serde(flatten)]
    pub row: PersonRow,
    pub notes: Option<String>,
    /// NOTES-B15: the latest notes that mention this person.
    pub recent_notes: Vec<MentioningNote>,
    pub tasks: Vec<AssignedTask>,
    /// PEOPLE-B03: the completed tasks of theirs the Tasks list's Completed view shows.
    pub completed_tasks: u64,
    #[schemars(with = "Moment")]
    pub created_at: Timestamp,
    #[schemars(with = "Moment")]
    pub updated_at: Timestamp,
    #[schemars(with = "Option<Moment>")]
    pub deleted_at: Option<Timestamp>,
    pub deleted_op_id: Option<Uuid>,
    pub activity: Vec<audit::Activity>,
    pub comments: Vec<comments::Posted>,
    pub can_comment: bool,
    pub can_edit: bool,
    pub can_delete: bool,
    pub max_pinned_comments: usize,
    /// ADMIN-B06: linked workspace account, shown only to administrators.
    pub account: Option<PersonAccount>,
    /// ADMIN-B06: whether the viewer may grant workspace access to this person.
    pub can_grant_access: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AssignedTask {
    pub id: Uuid,
    pub revision: i64,
    pub title: String,
    pub status: TaskStatus,
    pub priority: Option<TaskPriority>,
    #[schemars(with = "Option<Day>")]
    pub due_date: Option<Date>,
    pub band: Option<Band>,
    /// How far its own subtasks are, when it has any.
    pub subtasks: Option<Progress>,
    /// For a subtask, the task whose checklist it is on: the record it is opened in.
    pub parent: Option<AssignedParent>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AssignedParent {
    pub id: Uuid,
    pub title: String,
}

/// Someone a task can be given to, as the owner picker and the owner facet name them.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Assignee {
    pub id: Uuid,
    pub name: String,
    /// PEOPLE-B15: what their mark is drawn from.
    pub full_name: String,
    pub color_hue: Option<i64>,
    pub initials: Option<String>,
}

#[derive(Debug, Serialize, db::FromRow)]
pub struct TagCount {
    pub tag: String,
    pub count: i64,
}

impl From<Person> for Assignee {
    fn from(person: Person) -> Self {
        Self {
            name: person.name().to_owned(),
            id: person.id,
            color_hue: person.color_hue,
            initials: person.initials,
            full_name: person.full_name,
        }
    }
}

impl PersonRow {
    fn of(person: Person, open_tasks: u64, late_tasks: u64, note_count: u64) -> Self {
        Self {
            id: person.id,
            revision: person.revision,
            full_name: person.full_name,
            display_name: person.display_name,
            honorific: person.honorific,
            organization: person.organization,
            role_title: person.role_title,
            kind: person.kind,
            email: person.email,
            phone: person.phone,
            tags: person.tags.0,
            is_assignable: person.is_assignable,
            color_hue: person.color_hue,
            initials: person.initials,
            open_tasks,
            late_tasks,
            note_count,
        }
    }
}

pub async fn list(query: &PersonQuery, page: Option<u64>) -> laravel::Result<Paginator<PersonRow>> {
    let today = today()?;
    let late_before = overdue_before(today, past_cutoff()?);
    let task_scope = Task::directly_visible_to(query.viewer);
    let note_scope = Note::visible_to(query.viewer);

    let page = narrowed(query)
        .filter(in_view(query.view))
        .order_by(db::raw!("lower(full_name)"))
        .order_by(Person::id)
        .with_count_where(Person::open_tasks, task_scope.clone())
        .with_count_where(
            Person::late_tasks,
            db::all([Some(Task::due_date.lt(late_before)), task_scope]),
        )
        .with_count_where(Person::mentioned_in, note_scope)
        .paginate(PAGE)
        .page(page)
        .await?;

    Ok(page.map(|person| {
        let (open, late, notes) = (
            person.open_tasks.count(),
            person.late_tasks.count(),
            person.mentioned_in.count(),
        );

        PersonRow::of(person, open, late, notes)
    }))
}

pub async fn counts(query: &PersonQuery) -> laravel::Result<PersonCounts> {
    let count = |sum: Option<i64>| u64::try_from(sum.unwrap_or(0)).unwrap_or(0);

    let tally: Tally = narrowed(query)
        .select_column(Person::id)
        .select([
            db::raw!("count(*) filter (where deleted_at is null)").alias("all"),
            db::raw!("count(*) filter (where deleted_at is null and is_assignable = true)").alias("assignable"),
            db::raw!("count(*) filter (where deleted_at is null and kind = 'internal')").alias("internal"),
            db::raw!("count(*) filter (where deleted_at is null and kind = 'external')").alias("external"),
            db::raw!("count(*) filter (where deleted_at is not null)").alias("trash"),
        ])
        .first()
        .await?
        .unwrap_or_default();

    Ok(PersonCounts {
        all: count(tally.all),
        assignable: count(tally.assignable),
        internal: count(tally.internal),
        external: count(tally.external),
        trash: count(tally.trash),
    })
}

pub async fn detail(person: Person, viewer: &User, can_comment: bool) -> laravel::Result<PersonDetail> {
    let today = today()?;
    let scope = viewer.viewer_scope().await?;
    let owned = || {
        Task::query()
            .filter(Task::owner_id.eq(person.id) & open_task())
            .filter(Task::directly_visible_to(scope))
    };

    let open = owned().count().await?;
    let completed_tasks = Task::query()
        .filter(
            Task::owner_id.eq(person.id) & Task::live() & Task::top_level() & Task::status.eq(TaskStatus::Completed),
        )
        .filter(Task::directly_visible_to(scope))
        .count()
        .await?;
    let past_cutoff = past_cutoff()?;
    let late = owned()
        .filter(Task::due_date.lt(overdue_before(today, past_cutoff)))
        .count()
        .await?;
    let shown = owned()
        .order_by(db::raw!("due_date is null"))
        .order_by(Task::due_date)
        .order_by(Task::id.desc())
        .with_count((Task::subtasks, Task::done_subtasks))
        .limit(ASSIGNED_SHOWN)
        .get()
        .await?;
    let parent_ids: Vec<Uuid> = shown.iter().filter_map(|task| task.parent_id).collect();
    let parents = Task::query().filter(Task::id.is_in(&parent_ids)).get().await?;
    let tasks = shown
        .into_iter()
        .map(|task| AssignedTask {
            band: band_of(false, task.due_date, today, past_cutoff),
            parent: parents
                .iter()
                .find(|parent| Some(parent.id) == task.parent_id)
                .map(|parent| AssignedParent {
                    id: parent.id,
                    title: parent.title.clone(),
                }),
            subtasks: Progress::of(&task),
            id: task.id,
            revision: task.revision,
            status: task.status,
            priority: task.priority,
            title: task.title,
            due_date: task.due_date,
        })
        .collect();

    let mentioning = person.mentioned_in().query().filter(Note::visible_to(scope));
    let note_count = mentioning.clone().count().await?;
    let recent_notes = mentioning
        .order_by(Note::note_date.desc())
        .order_by(Note::created_at.desc())
        .order_by(Note::id.desc())
        .limit(NOTES_SHOWN)
        .get()
        .await?
        .into_iter()
        .map(|note| MentioningNote {
            id: note.id,
            title: note.title,
            note_date: note.note_date,
        })
        .collect();

    let account = match (viewer.can(UserPolicy::view_any, ()).await?, person.user_id) {
        (true, Some(user_id)) => User::find(user_id).await?.map(|member| PersonAccount {
            id: member.id,
            email: member.email,
            role: member.role,
            is_active: member.is_active,
        }),
        _ => None,
    };
    let can_grant_access =
        viewer.can(UserPolicy::create, ()).await? && person.deleted_at.is_none() && person.user_id.is_none();

    let can_edit = viewer.can(PersonPolicy::update, &person).await?;
    let can_delete = viewer.can(PersonPolicy::delete, &person).await?;

    Ok(PersonDetail {
        tasks,
        completed_tasks,
        recent_notes,
        activity: audit::history(person.id, person.created_at, "", Vec::new()).await?,
        comments: comments::list("person", person.id, viewer).await?,
        can_comment,
        can_edit,
        can_delete,
        max_pinned_comments: comments::max_pinned(),
        account,
        can_grant_access,
        notes: person.notes.clone(),
        created_at: person.created_at,
        updated_at: person.updated_at,
        deleted_at: person.deleted_at,
        deleted_op_id: person.deleted_op_id,
        row: PersonRow::of(person, open, late, note_count),
    })
}

/// `None` when the name is already in the directory and the member has not confirmed a second person of that name.
pub async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<PersonDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(person) = Person::find(id).await? else {
        return Ok(None);
    };

    if !user.can(PersonPolicy::view, &person).await? {
        return Ok(None);
    }

    let can_comment = user.can(PersonPolicy::comment, &person).await?;

    detail(person, user, can_comment).await.map(Some)
}

pub async fn create(user: &User, input: NewPerson) -> laravel::Result<Option<Person>> {
    // PEOPLE-I01: read and written in one transaction, so two creates of one name cannot both miss the other.
    let created = db::transaction(async |_| {
        if !input.confirm_duplicate && has_namesake(&input.full_name).await? {
            return Ok(None);
        }

        let search_text = search_text(&input.full_name, [None; 4]);
        let person = create!(Person {
            search_text,
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await?;

        Ok(Some(person))
    })
    .await?;

    if let Some(person) = &created {
        embeddings::mark_dirty(EmbeddingEntity::Person, person.id).await?;
    }

    Ok(created)
}

/// NOTES-B08: a name typed after `@` that is nobody's yet becomes a person from outside, who is given
/// no tasks. `None` when the directory already holds the name.
pub async fn mention(user: &User, name: &str) -> laravel::Result<Option<Person>> {
    create(
        user,
        NewPerson {
            full_name: name.trim().to_owned(),
            kind: PersonKind::External,
            is_assignable: false,
            notes: None,
            confirm_duplicate: false,
        },
    )
    .await
}

/// Whether the edit was saved: `false` means the record has changed since the reader loaded it.
pub async fn update(user: &User, person: &Person, input: EditPerson) -> laravel::Result<bool> {
    let kept = |sent: &Sometimes<Option<String>>, current: &Option<String>| match sent.present() {
        Some(value) => value.clone(),
        None => current.clone(),
    };
    let name = input.full_name.present().unwrap_or(&person.full_name);
    let searched = [
        kept(&input.display_name, &person.display_name),
        kept(&input.organization, &person.organization),
        kept(&input.role_title, &person.role_title),
        kept(&input.email, &person.email),
    ];

    let mut save = at_revision(person, input.revision)
        .filter(Person::live())
        .update()
        .fill(&input)
        .increment(Person::revision, 1)
        .updated_by(user.id)
        .search_text(search_text(name, searched.each_ref().map(Option::as_deref)));

    let mut changed = changes(person, &input, name);

    if let Some(tags) = input.tags.present() {
        let tags = distinct(tags);

        if tags != person.tags.0 {
            changed.push((
                "person.tags_changed",
                audit::Changes::new().named(name).diff(
                    "tags",
                    (!person.tags.0.is_empty()).then(|| person.tags.0.join(", ")),
                    (!tags.is_empty()).then(|| tags.join(", ")),
                ),
            ));
        }
        save = save.tags(tags);
    }
    // Nothing changed: the record keeps its revision and who last touched it.
    if changed.is_empty() {
        return Ok(true);
    }

    let saved = db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(false);
        }

        for (action, diff) in changed {
            audit::record_diff(user, action, person.id, diff).await?;
        }

        Ok(true)
    })
    .await?;

    if saved {
        embeddings::mark_dirty(EmbeddingEntity::Person, person.id).await?;
    }

    Ok(saved)
}

/// What a save changes, one audit action a field, so History says what was edited and not only that something was.
fn changes(person: &Person, input: &EditPerson, name: &str) -> Vec<(&'static str, audit::Changes)> {
    let mut out = Vec::new();
    let named = || audit::Changes::new().named(name);

    if let Some(next) = input.full_name.present()
        && *next != person.full_name
    {
        out.push((
            "person.name_changed",
            named().diff("full_name", Some(person.full_name.clone()), Some(next.clone())),
        ));
    }
    if let Some(next) = input.display_name.present()
        && *next != person.display_name
    {
        out.push((
            "person.display_name_changed",
            named().diff("display_name", person.display_name.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.honorific.present()
        && *next != person.honorific
    {
        out.push((
            "person.honorific_changed",
            named().diff("honorific", person.honorific.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.organization.present()
        && *next != person.organization
    {
        out.push((
            "person.organization_changed",
            named().diff("organization", person.organization.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.role_title.present()
        && *next != person.role_title
    {
        out.push((
            "person.role_title_changed",
            named().diff("role_title", person.role_title.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.kind.present()
        && *next != person.kind
    {
        out.push((
            "person.kind_changed",
            named().diff("kind", audit::label(&person.kind), audit::label(next)),
        ));
    }
    if let Some(next) = input.email.present()
        && *next != person.email
    {
        out.push((
            "person.email_changed",
            named().diff("email", person.email.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.phone.present()
        && *next != person.phone
    {
        out.push((
            "person.phone_changed",
            named().diff("phone", person.phone.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.notes.present()
        && *next != person.notes
    {
        out.push((
            "person.notes_changed",
            named().diff("notes", person.notes.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.is_assignable.present()
        && *next != person.is_assignable
    {
        out.push((
            "person.assignment_changed",
            named().diff("is_assignable", audit::label(&person.is_assignable), audit::label(next)),
        ));
    }
    let hue_changed = input.color_hue.present().is_some_and(|v| v != &person.color_hue);
    let initials_changed = input.initials.present().is_some_and(|v| v != &person.initials);
    if hue_changed || initials_changed {
        let mut diff = named();
        if let Some(next) = input.initials.present() {
            diff = diff.diff("initials", person.initials.clone(), next.clone());
        }
        out.push(("person.mark_changed", diff));
    }

    out
}

pub async fn delete(user: &User, person: &Person, revision: i64, op: Uuid) -> laravel::Result<bool> {
    // PEOPLE-I05: the tasks this person owns keep their owner, so a restore puts everything back.
    let delete = at_revision(person, revision)
        .filter(Person::live())
        .update()
        .increment(Person::revision, 1)
        .deleted_at(laravel::now())
        .deleted_op_id(op)
        .updated_by(user.id);

    let deleted = db::transaction(async |_| {
        if delete.await? == 0 {
            return Ok(false);
        }

        audit::record_diff(
            user,
            "person.deleted",
            person.id,
            audit::Changes::new()
                .named(&person.full_name)
                .removed("full_name", Some(person.full_name.clone())),
        )
        .await?;

        Ok(true)
    })
    .await?;

    if deleted {
        embeddings::delete_for(EmbeddingEntity::Person, &[person.id]).await?;
    }

    Ok(deleted)
}

pub async fn restore(user: &User, person: &Person, revision: i64, op: Uuid) -> laravel::Result<bool> {
    let restored = db::transaction(async |_| {
        let removed = at_revision(person, revision).filter(Person::deleted_op_id.eq(op));

        Ok(put_back(user, removed).await?.len() == 1)
    })
    .await?;

    if restored {
        embeddings::mark_dirty(EmbeddingEntity::Person, person.id).await?;
    }

    Ok(restored)
}

pub async fn delete_many(user: &User, op: Uuid, ids: &[Uuid]) -> laravel::Result<u64> {
    // A delete loses nothing a reader wrote and can be undone, so it does not name revisions...
    let delete = Person::query()
        .filter(Person::id.is_in(ids) & Person::live())
        .update()
        .increment(Person::revision, 1)
        .deleted_at(laravel::now())
        .deleted_op_id(op)
        .updated_by(user.id);

    let (deleted, deleted_ids) = db::transaction(async |_| {
        let deleted = delete.await?;

        // A request that arrives twice has nothing left to delete, and must not audit the first one's rows again.
        if deleted == 0 {
            return Ok((0, Vec::new()));
        }

        let people = of_operation(op).get().await?;
        let deleted_ids: Vec<Uuid> = people.iter().map(|person| person.id).collect();
        for person in people {
            audit::record_diff(
                user,
                "person.deleted",
                person.id,
                audit::Changes::new()
                    .named(&person.full_name)
                    .removed("full_name", Some(person.full_name.clone())),
            )
            .await?;
        }

        Ok((deleted, deleted_ids))
    })
    .await?;

    if !deleted_ids.is_empty() {
        embeddings::delete_for(EmbeddingEntity::Person, &deleted_ids).await?;
    }

    Ok(deleted)
}

pub async fn restore_operation(user: &User, op: Uuid) -> laravel::Result<u64> {
    let ids = db::transaction(async |_| put_back(user, of_operation(op)).await).await?;
    if !ids.is_empty() {
        embeddings::mark_dirty_many(EmbeddingEntity::Person, &ids).await?;
    }

    Ok(ids.len() as u64)
}

/// PEOPLE-B10: the tags in use on people not in the trash, most used first.
// The query builder cannot read from `jsonb_array_elements_text`, so this one statement is SQL; it carries no input...
pub async fn tags() -> laravel::Result<Vec<TagCount>> {
    db::query!(
        "SELECT tag.value AS tag, COUNT(*) AS count
         FROM people, jsonb_array_elements_text(people.tags) AS tag(value)
         WHERE people.deleted_at IS NULL
         GROUP BY tag.value
         ORDER BY COUNT(*) DESC, lower(tag.value), tag.value"
    )
    .select_as::<TagCount>()
    .await
}

pub async fn organizations() -> laravel::Result<Vec<String>> {
    let named = Person::query()
        .filter(Person::live() & Person::organization.is_not_null())
        .distinct()
        .order_by(Person::organization)
        .pluck(Person::organization)
        .await?;

    Ok(named.into_iter().flatten().collect())
}

/// PEOPLE-I03: the people a task can be given to.
pub async fn assignable() -> laravel::Result<Vec<Assignee>> {
    let people = Person::query()
        .filter(Person::assignable())
        .order_by(db::raw!("lower(full_name)"))
        .order_by(Person::id)
        .get()
        .await?;

    Ok(people.into_iter().map(Assignee::from).collect())
}

/// NOTES-B08, EP-B54: everyone a note or a comment can mention.
pub async fn directory() -> laravel::Result<Vec<Assignee>> {
    let people = Person::query()
        .filter(Person::live())
        .order_by(db::raw!("lower(full_name)"))
        .order_by(Person::id)
        .get()
        .await?;

    Ok(people.into_iter().map(Assignee::from).collect())
}

async fn has_namesake(name: &str) -> laravel::Result<bool> {
    // The folded name search already keeps, so a hamza, a diacritic or a capital does not hide a namesake.
    Person::query()
        .filter(Person::live() & Person::search_text.starts_with(format!("{}\n", normalize(name.trim()))))
        .exists()
        .await
}

async fn put_back(user: &User, removed: Builder<Person>) -> laravel::Result<Vec<Uuid>> {
    let people = removed.filter(Person::trashed()).get().await?;

    if people.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<Uuid> = people.iter().map(|person| person.id).collect();

    Person::query()
        .filter(Person::id.is_in(&ids))
        .update()
        .increment(Person::revision, 1)
        .deleted_at(None::<Timestamp>)
        .deleted_op_id(None::<Uuid>)
        .updated_by(user.id)
        .await?;

    for id in &ids {
        audit::record(user, "person.restored", *id, None).await?;
    }

    Ok(ids)
}

/// The first spelling of each tag, compared without case.
pub fn distinct(tags: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();

    for tag in tags.iter().map(|tag| tag.trim()).filter(|tag| !tag.is_empty()) {
        if !kept.iter().any(|other| other.to_lowercase() == tag.to_lowercase()) {
            kept.push(tag.to_owned());
        }
    }

    kept
}

fn open_task() -> Condition {
    Task::open()
}

fn at_revision(person: &Person, revision: i64) -> Builder<Person> {
    Person::query().filter(Person::id.eq(person.id) & Person::revision.eq(revision))
}

fn of_operation(op: Uuid) -> Builder<Person> {
    Person::query().filter(Person::trashed() & Person::deleted_op_id.eq(op))
}

fn in_view(view: PersonView) -> Condition {
    match view {
        PersonView::All => Person::live(),
        PersonView::Assignable => Person::assignable(),
        PersonView::Internal => Person::live() & Person::kind.eq(PersonKind::Internal),
        PersonView::External => Person::live() & Person::kind.eq(PersonKind::External),
        PersonView::Trash => Person::trashed(),
    }
}

fn narrowed(query: &PersonQuery) -> Builder<Person> {
    let phrase = query.search.as_deref().map(|search| normalize(search.trim()));

    Person::query()
        .filter(
            phrase
                .filter(|phrase| !phrase.is_empty())
                .map(|phrase| Person::search_text.contains(phrase)),
        )
        .filter(query.tag.as_deref().map(|tag| Person::tags.json_contains(tag)))
        .filter(Person::organization.eq_if_some(query.organization.as_deref()))
}

#[derive(db::FromRow, Default)]
struct Tally {
    all: Option<i64>,
    assignable: Option<i64>,
    internal: Option<i64>,
    external: Option<i64>,
    trash: Option<i64>,
}
