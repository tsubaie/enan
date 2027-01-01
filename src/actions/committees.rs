mod decisions;
pub(crate) use decisions::decision_search_text;
mod members;

use std::collections::HashSet;

use laravel::auth::Authorizable;
use laravel::db::{self, Builder, Condition};
use laravel::model::{Relation, create};
use laravel::pagination::Paginator;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use schemars::JsonSchema;
use serde::Serialize;

pub use self::decisions::{
    CommitteeDecisionSummary, DecisionDetail, DecisionSourceNote, DecisionWrite, EditCommitteeDecision,
    NewCommitteeDecision, add_decision, add_decision_task, change_decision_status, committee_of, create_decision,
    open_decision, remove_decision, settle_decision, update_decision,
};
pub use self::members::{
    CommitteeMemberSummary, EditCommitteeMember, MemberWrite, NewCommitteeMember, add_member, remove_member,
    update_member,
};
use crate::actions::{audit, embeddings, notes, tasks};
use crate::models::{
    Committee, CommitteeDecision, CommitteeMember, CommitteeMemberRole, CommitteePolicy, CommitteeScope,
    CommitteeStatus, Note, Task, TaskStatus, User, ViewerScope,
};
use crate::support::committees::{CommitteeSort, CommitteeView, search_text};
use crate::support::embeddings::EmbeddingEntity;
use crate::support::json_schema::{Day, Moment};
use crate::support::search::normalize;
use crate::support::tasks::{overdue_before, past_cutoff, today};

const PAGE: u64 = 50;

#[laravel::query]
#[derive(JsonSchema)]
pub struct CommitteeFilters {
    pub view: Option<CommitteeView>,
    #[validate(max_length(500))]
    pub q: Option<String>,
    pub scope: Option<CommitteeScope>,
    pub sort: Option<CommitteeSort>,
    /// The web's open record; the API has an address for each.
    #[schemars(skip)]
    pub panel: Option<Uuid>,
}

impl CommitteeFilters {
    pub fn query(&self, viewer: Option<ViewerScope>) -> CommitteeQuery {
        CommitteeQuery {
            view: self.view.unwrap_or_default(),
            search: self.q.clone(),
            scope: self.scope,
            sort: self.sort,
            viewer,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CommitteeQuery {
    pub view: CommitteeView,
    pub search: Option<String>,
    pub scope: Option<CommitteeScope>,
    pub sort: Option<CommitteeSort>,
    pub viewer: Option<ViewerScope>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CommitteeCounts {
    pub all: u64,
    pub active: u64,
    pub archived: u64,
    pub trash: u64,
    pub overdue: u64,
    pub today: u64,
    pub open: u64,
    pub completed: u64,
}

#[laravel::input(fills = Committee)]
#[validate(authorize(CommitteePolicy::create))]
pub struct NewCommittee {
    #[validate(required, max_length(500))]
    pub name: String,
    #[validate(max_length(50000))]
    pub description: Option<String>,
    #[validate(max_length(500))]
    pub ownership: Option<String>,
    #[serde(default)]
    pub scope: CommitteeScope,
    #[serde(default)]
    pub status: CommitteeStatus,
}

#[laravel::input(fills = Committee)]
#[validate(authorize(CommitteePolicy::view, route))]
pub struct EditCommittee {
    #[fill(skip)]
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    pub name: Sometimes<String>,
    #[validate(max_length(50000))]
    pub description: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub ownership: Sometimes<Option<String>>,
    pub scope: Sometimes<CommitteeScope>,
    pub status: Sometimes<CommitteeStatus>,
}

/// What became of a write that names a committee.
#[derive(Debug, PartialEq, Eq)]
pub enum Write {
    Done,
    /// The record has changed since the reader loaded it.
    Stale,
    /// COMM-I01: another live committee has the name.
    NameTaken,
}

/// COMM-B02: the four task figures a card carries.
#[derive(Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "CommitteeStats")]
pub struct Stats {
    pub open: u64,
    pub completed: u64,
    pub overdue: u64,
    pub today: u64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CommitteeRow {
    pub id: Uuid,
    pub revision: i64,
    pub name: String,
    pub ownership: Option<String>,
    pub scope: CommitteeScope,
    pub status: CommitteeStatus,
    pub stats: Stats,
    #[schemars(with = "Option<Day>")]
    pub last_note_date: Option<Date>,
    pub chair: Option<String>,
    pub member_count: u64,
    #[schemars(with = "Option<Moment>")]
    pub deleted_at: Option<Timestamp>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CommitteeDetail {
    #[serde(flatten)]
    pub row: CommitteeRow,
    pub description: Option<String>,
    pub members: Vec<CommitteeMemberSummary>,
    pub decisions: Vec<CommitteeDecisionSummary>,
    pub next_decision_code: String,
    /// COMM-B03: the committee's open tasks and its notes, as their own lists show them.
    pub tasks: Vec<tasks::TaskRow>,
    pub notes: Vec<notes::NoteRow>,
    pub note_count: u64,
    #[schemars(with = "Moment")]
    pub created_at: Timestamp,
    #[schemars(with = "Moment")]
    pub updated_at: Timestamp,
    pub deleted_op_id: Option<Uuid>,
    pub activity: Vec<audit::Activity>,
    pub can_edit: bool,
    pub can_delete: bool,
}

/// A committee as a task or a note names it, and as their pickers offer it.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct CommitteeChoice {
    pub id: Uuid,
    pub name: String,
    pub status: CommitteeStatus,
    /// COMM-I03: a committee in the trash is still the committee of its work.
    pub deleted: bool,
}

impl From<&Committee> for CommitteeChoice {
    fn from(committee: &Committee) -> Self {
        Self {
            id: committee.id,
            name: committee.name.clone(),
            status: committee.status,
            deleted: committee.deleted_at.is_some(),
        }
    }
}

impl CommitteeRow {
    fn of(committee: Committee, chair: Option<String>, member_count: u64) -> Self {
        Self {
            stats: Stats {
                open: committee.open_tasks.count(),
                completed: committee.completed_tasks.count(),
                overdue: committee.overdue_tasks.count(),
                today: committee.today_tasks.count(),
            },
            last_note_date: committee.notes.max(Note::note_date),
            chair,
            member_count,
            id: committee.id,
            revision: committee.revision,
            name: committee.name,
            ownership: committee.ownership,
            scope: committee.scope,
            status: committee.status,
            deleted_at: committee.deleted_at,
        }
    }
}

pub async fn list(query: &CommitteeQuery, page: Option<u64>) -> laravel::Result<Paginator<CommitteeRow>> {
    list_page(query, PAGE, page).await
}

pub async fn list_page(
    query: &CommitteeQuery,
    per_page: u64,
    page: Option<u64>,
) -> laravel::Result<Paginator<CommitteeRow>> {
    let today = today()?;
    let late_before = overdue_before(today, past_cutoff()?);
    // COMM-B02: internal committees first in every order, so the two groups never interleave.
    let rows = narrowed(query)
        .filter(in_view(query.view, today, late_before, query.viewer))
        .in_order_of(Committee::scope, [CommitteeScope::Internal, CommitteeScope::External]);

    let rows = match query.sort {
        Some(CommitteeSort::Status) => {
            rows.in_order_of(Committee::status, [CommitteeStatus::Active, CommitteeStatus::Archived])
        }
        Some(CommitteeSort::OpenTasks) => {
            let count = match Task::directly_visible_to(query.viewer) {
                Some(scope) => Committee::open_tasks.count_where(scope),
                None => Committee::open_tasks.count(),
            };
            rows.order_by(count.desc())
        }
        Some(CommitteeSort::Manual) => rows.order_by(Committee::sort_order),
        Some(CommitteeSort::Name) | None => rows,
    };

    let page = counted(
        rows.order_by(db::raw!("lower(name)")).order_by(Committee::id),
        today,
        late_before,
        query.viewer,
    )
    .with_count(Committee::members)
    .with(Committee::members.query(|members| {
        members
            .filter(CommitteeMember::role.eq(CommitteeMemberRole::Chair))
            .order_by(CommitteeMember::sort_order)
            .order_by(CommitteeMember::created_at)
            .order_by(CommitteeMember::id)
            .limit(1)
    }))
    .paginate(per_page)
    .page(page)
    .await?;

    Ok(page.map(|committee| {
        let chair = committee
            .members
            .try_loaded()
            .and_then(|rows| rows.first())
            .map(|member| member.name.clone());
        let member_count = committee.members.count();

        CommitteeRow::of(committee, chair, member_count)
    }))
}

pub async fn counts(query: &CommitteeQuery) -> laravel::Result<CommitteeCounts> {
    let today = today()?;
    let late_before = overdue_before(today, past_cutoff()?);
    let count = |sum: Option<i64>| u64::try_from(sum.unwrap_or(0)).unwrap_or(0);

    let views = [
        (CommitteeView::All, "all"),
        (CommitteeView::Active, "active"),
        (CommitteeView::Archived, "archived"),
        (CommitteeView::Trash, "trash"),
        (CommitteeView::Overdue, "overdue"),
        (CommitteeView::Today, "today"),
        (CommitteeView::Open, "open"),
        (CommitteeView::Completed, "completed"),
    ];
    // PostgreSQL does not add up booleans, so each view is counted by its own subquery, in one statement...
    let tally: Option<Tally> = Committee::query()
        .select_column(Committee::id)
        .select(views.map(|(view, name)| {
            db::expr(
                narrowed(query)
                    .filter(in_view(view, today, late_before, query.viewer))
                    .select_column(Committee::id)
                    .select([db::col("*").count()]),
            )
            .alias(name)
        }))
        .first()
        .await?;
    let tally = tally.unwrap_or_default();

    Ok(CommitteeCounts {
        all: count(tally.all),
        active: count(tally.active),
        archived: count(tally.archived),
        trash: count(tally.trash),
        overdue: count(tally.overdue),
        today: count(tally.today),
        open: count(tally.open),
        completed: count(tally.completed),
    })
}

pub async fn detail(committee: Committee, viewer: &User) -> laravel::Result<CommitteeDetail> {
    let scope = viewer.viewer_scope().await?;
    let today = today()?;
    let late_before = overdue_before(today, past_cutoff()?);
    // COMM-B05: the card's figures and the record's are one query's.
    let counted = counted(
        Committee::query().filter(Committee::id.eq(committee.id)),
        today,
        late_before,
        scope,
    )
    .first_or_fail()
    .await?;
    let note_count = counted.notes.count();

    let can_edit = viewer.can(CommitteePolicy::update, &committee).await?;
    let can_delete = viewer.can(CommitteePolicy::delete, &committee).await?;
    let members = members::roster_of(&committee).await?;
    let decisions = decisions::decisions_of(&committee, scope).await?;
    let next_decision_code = decisions::next_code_from(
        decisions.iter().map(|decision| decision.reference_code.as_str()),
        today.year(),
    );
    let chair = members
        .iter()
        .find(|member| member.role == CommitteeMemberRole::Chair)
        .map(|member| member.name.clone());
    let member_count = members.len() as u64;

    Ok(CommitteeDetail {
        tasks: tasks::of_committee(committee.id, scope).await?,
        notes: notes::of_committee(committee.id, scope).await?,
        note_count,
        members,
        decisions,
        next_decision_code,
        activity: audit::history(committee.id, committee.created_at, "", Vec::new()).await?,
        can_edit,
        can_delete,
        description: committee.description,
        created_at: committee.created_at,
        updated_at: committee.updated_at,
        deleted_op_id: committee.deleted_op_id,
        row: CommitteeRow::of(counted, chair, member_count),
    })
}

/// `None` when another live committee has the name (COMM-I01).
pub async fn create(user: &User, input: NewCommittee) -> laravel::Result<Option<Committee>> {
    let search_text = search_text(&input.name, input.description.as_deref(), input.ownership.as_deref());
    let archived = input.status == CommitteeStatus::Archived;

    // Read and written in one transaction, so two creates of one name cannot both miss the other.
    let created = db::transaction(async |_| {
        if is_taken(&input.name, None).await? {
            return Ok(None);
        }

        let last: Option<i64> = Committee::query().max(Committee::sort_order).await?;
        let sort_order = last.map_or(0, |last| last + 1);
        let committee = create!(Committee {
            sort_order,
            search_text,
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await?;

        if archived {
            audit::record(user, "committee.archived", committee.id, None).await?;
        }

        Ok(Some(committee))
    })
    .await;

    // `committees_name_unique` is the backstop for a name that arrived between the check and the write.
    let result = match created {
        Err(error) if db::is_unique_violation(&error) => Ok(None),
        created => created,
    }?;

    if let Some(committee) = &result {
        embeddings::mark_dirty(EmbeddingEntity::Committee, committee.id).await?;
    }

    Ok(result)
}

pub async fn update(user: &User, committee: &Committee, input: EditCommittee) -> laravel::Result<Write> {
    let kept = |sent: &Sometimes<Option<String>>, current: &Option<String>| match sent.present() {
        Some(value) => value.clone(),
        None => current.clone(),
    };
    let name = input.name.present().unwrap_or(&committee.name);
    let description = kept(&input.description, &committee.description);
    let ownership = kept(&input.ownership, &committee.ownership);

    let changed = changes(committee, &input, name);

    // Nothing changed: the record keeps its revision and who last touched it.
    if changed.is_empty() {
        return Ok(Write::Done);
    }

    let save = at_revision(committee, input.revision)
        .filter(Committee::live())
        .update()
        .fill(&input)
        .increment(Committee::revision, 1)
        .updated_by(user.id)
        .search_text(search_text(name, description.as_deref(), ownership.as_deref()));

    let saved = db::transaction(async |_| {
        if is_taken(name, Some(committee.id)).await? {
            return Ok(Write::NameTaken);
        }
        if save.await? == 0 {
            return Ok(Write::Stale);
        }

        for (action, diff) in changed {
            audit::record_diff(user, action, committee.id, diff).await?;
        }

        Ok(Write::Done)
    })
    .await;

    let outcome = match saved {
        Err(error) if db::is_unique_violation(&error) => Ok(Write::NameTaken),
        saved => saved,
    }?;

    if outcome == Write::Done {
        embeddings::mark_dirty(EmbeddingEntity::Committee, committee.id).await?;
    }

    Ok(outcome)
}

/// What a save changes, one audit action a field. COMM-I02: archiving writes to the committee alone.
fn changes(committee: &Committee, input: &EditCommittee, name: &str) -> Vec<(&'static str, audit::Changes)> {
    let mut out = Vec::new();
    let named = || audit::Changes::new().named(name);

    if let Some(next) = input.name.present()
        && *next != committee.name
    {
        out.push((
            "committee.name_changed",
            named().diff("name", Some(committee.name.clone()), Some(next.clone())),
        ));
    }
    if let Some(next) = input.description.present()
        && *next != committee.description
    {
        out.push((
            "committee.description_changed",
            named().diff("description", committee.description.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.ownership.present()
        && *next != committee.ownership
    {
        out.push((
            "committee.ownership_changed",
            named().diff("ownership", committee.ownership.clone(), next.clone()),
        ));
    }
    if let Some(next) = input.scope.present()
        && *next != committee.scope
    {
        out.push((
            "committee.scope_changed",
            named().diff("scope", audit::label(&committee.scope), audit::label(next)),
        ));
    }
    if let Some(next) = input.status.present()
        && *next != committee.status
    {
        let action = match next {
            CommitteeStatus::Archived => "committee.archived",
            CommitteeStatus::Active => "committee.unarchived",
        };
        out.push((
            action,
            named().diff("status", audit::label(&committee.status), audit::label(next)),
        ));
    }

    out
}

pub async fn delete(user: &User, committee: &Committee, revision: i64, op: Uuid) -> laravel::Result<bool> {
    // COMM-I03: the tasks and notes of the committee keep naming it, so a restore puts everything back.
    let now = laravel::now();
    let delete = at_revision(committee, revision)
        .filter(Committee::live())
        .update()
        .increment(Committee::revision, 1)
        .deleted_at(now.clone())
        .deleted_op_id(op)
        .updated_by(user.id);

    let deleted = db::transaction(async |_| {
        if delete.await? == 0 {
            return Ok(false);
        }

        CommitteeMember::query()
            .filter(CommitteeMember::committee_id.eq(committee.id) & CommitteeMember::live())
            .update()
            .deleted_at(now.clone())
            .deleted_op_id(op)
            .updated_by(user.id)
            .await?;

        CommitteeDecision::query()
            .filter(CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::live())
            .update()
            .deleted_at(now)
            .deleted_op_id(op)
            .updated_by(user.id)
            .await?;

        audit::record_diff(
            user,
            "committee.deleted",
            committee.id,
            audit::Changes::new()
                .named(&committee.name)
                .removed("name", Some(committee.name.clone())),
        )
        .await?;

        Ok(true)
    })
    .await?;

    if deleted {
        embeddings::delete_for(EmbeddingEntity::Committee, &[committee.id]).await?;
        let decision_ids: Vec<Uuid> = CommitteeDecision::query()
            .filter(CommitteeDecision::committee_id.eq(committee.id))
            .pluck(CommitteeDecision::id)
            .await?;
        embeddings::delete_for(EmbeddingEntity::CommitteeDecision, &decision_ids).await?;
    }

    Ok(deleted)
}

pub async fn restore(user: &User, committee: &Committee, revision: i64, op: Uuid) -> laravel::Result<Write> {
    let restore = at_revision(committee, revision)
        .filter(Committee::trashed() & Committee::deleted_op_id.eq(op))
        .update()
        .increment(Committee::revision, 1)
        .deleted_at(None::<Timestamp>)
        .deleted_op_id(None::<Uuid>)
        .updated_by(user.id);

    let restored = db::transaction(async |_| {
        // COMM-I01: a name taken while the committee was in the trash keeps it there.
        if is_taken(&committee.name, Some(committee.id)).await? {
            return Ok(Write::NameTaken);
        }
        if restore.await? == 0 {
            return Ok(Write::Stale);
        }

        CommitteeMember::query()
            .filter(
                CommitteeMember::committee_id.eq(committee.id)
                    & CommitteeMember::trashed()
                    & CommitteeMember::deleted_op_id.eq(op),
            )
            .update()
            .deleted_at(None::<Timestamp>)
            .deleted_op_id(None::<Uuid>)
            .updated_by(user.id)
            .await?;

        CommitteeDecision::query()
            .filter(
                CommitteeDecision::committee_id.eq(committee.id)
                    & CommitteeDecision::trashed()
                    & CommitteeDecision::deleted_op_id.eq(op),
            )
            .update()
            .deleted_at(None::<Timestamp>)
            .deleted_op_id(None::<Uuid>)
            .updated_by(user.id)
            .await?;

        audit::record(user, "committee.restored", committee.id, None).await?;

        Ok(Write::Done)
    })
    .await;

    let outcome = match restored {
        Err(error) if db::is_unique_violation(&error) => Ok(Write::NameTaken),
        restored => restored,
    }?;

    if outcome == Write::Done {
        embeddings::mark_dirty(EmbeddingEntity::Committee, committee.id).await?;
        let decision_ids: Vec<Uuid> = CommitteeDecision::query()
            .filter(CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::live())
            .pluck(CommitteeDecision::id)
            .await?;
        embeddings::mark_dirty_many(EmbeddingEntity::CommitteeDecision, &decision_ids).await?;
    }

    Ok(outcome)
}

/// COMM-B04: the committees named take the places they held, in the new order, so the ones the
/// request leaves out (archived, filtered out) never move. `false` when one of them is not a live committee.
pub async fn reorder(user: &User, ids: &[Uuid]) -> laravel::Result<bool> {
    let distinct: HashSet<Uuid> = ids.iter().copied().collect();

    if distinct.len() != ids.len() {
        return Ok(false);
    }

    db::transaction(async |_| {
        let named = Committee::query()
            .filter(Committee::id.is_in(ids) & Committee::live())
            .order_by(Committee::sort_order)
            .order_by(Committee::id)
            .get()
            .await?;

        if named.len() != ids.len() {
            return Ok(false);
        }

        for (id, place) in ids.iter().zip(&named) {
            if *id == place.id {
                continue;
            }

            Committee::query()
                .filter(Committee::id.eq(*id))
                .update()
                .increment(Committee::revision, 1)
                .sort_order(place.sort_order)
                .updated_by(user.id)
                .await?;
            audit::record(user, "committee.reordered", *id, None).await?;
        }

        Ok(true)
    })
    .await
}

/// The committees new work can be given to, by name, and with them the one a list is narrowed to,
/// which may be archived or in the trash: the pickers leave that one out (COMM-I03).
pub async fn choices(current: Option<Uuid>, viewer: Option<ViewerScope>) -> laravel::Result<Vec<CommitteeChoice>> {
    let offered = match current {
        Some(current) => Committee::active() | Committee::id.eq(current),
        None => Committee::active(),
    };
    let committees = Committee::query()
        .filter(offered)
        .filter(Committee::visible_to(viewer))
        .order_by(db::raw!("lower(name)"))
        .order_by(Committee::id)
        .get()
        .await?;

    Ok(committees.iter().map(CommitteeChoice::from).collect())
}

pub async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<CommitteeDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(committee) = Committee::find(id).await? else {
        return Ok(None);
    };

    if !user.can(CommitteePolicy::view, &committee).await? {
        return Ok(None);
    }

    detail(committee, user).await.map(Some)
}

/// COMM-B03, ACCESS-I05: a member must see the committee (otherwise 404, matching missing IDs for
/// scoped members) and it must be active to take new work.
pub async fn authorize_work(user: &User, committee_id: Uuid) -> laravel::Result<()> {
    let Some(committee) = Committee::find(committee_id).await? else {
        if !user.sees_all() {
            laravel::abort!(404);
        }
        invalid!(committee_id => "The selected committee_id is invalid.");
    };

    user.authorize(CommitteePolicy::view, &committee).await?;

    if committee.deleted_at.is_some() || committee.status != CommitteeStatus::Active {
        invalid!(committee_id => "archived");
    }

    Ok(())
}

async fn is_taken(name: &str, except: Option<Uuid>) -> laravel::Result<bool> {
    // Folded by the database on both sides, so the check agrees with the unique index on every letter.
    let name = name.trim();

    Committee::query()
        .filter(Committee::live() & db::raw!("lower(name) = lower({name})"))
        .filter(except.map(|id| Committee::id.ne(id)))
        .exists()
        .await
}

fn counted(
    query: Builder<Committee>,
    today: Date,
    late_before: Date,
    viewer: Option<ViewerScope>,
) -> Builder<Committee> {
    let task_scope = Task::directly_visible_to(viewer);
    let note_scope = Note::visible_to(viewer);

    query
        .with_count_where(Committee::open_tasks, task_scope.clone())
        .with_count_where(Committee::completed_tasks, task_scope.clone())
        .with_count_where(
            Committee::overdue_tasks,
            db::all([Some(Task::due_date.lt(late_before)), task_scope.clone()]),
        )
        .with_count_where(
            Committee::today_tasks,
            db::all([Some(Task::due_date.eq(today)), task_scope]),
        )
        // The notes its tab and the Notes list show: an archived one is in neither.
        .with_count_where(Committee::notes, db::all([Some(!Note::archived()), note_scope.clone()]))
        .with_max(
            Committee::notes.query(|notes| notes.filter(note_scope)),
            Note::note_date,
        )
}

fn at_revision(committee: &Committee, revision: i64) -> Builder<Committee> {
    Committee::query().filter(Committee::id.eq(committee.id) & Committee::revision.eq(revision))
}

fn in_view(view: CommitteeView, today: Date, late_before: Date, viewer: Option<ViewerScope>) -> Condition {
    let open = Task::open() & Task::top_level();
    let task_scope = Task::directly_visible_to(viewer);
    let holding = |tasks: Condition| {
        Committee::live()
            & Committee::id.is_in(
                Task::query()
                    .select_column(Task::committee_id)
                    .filter(tasks)
                    .filter(task_scope.clone()),
            )
    };

    match view {
        CommitteeView::All => Committee::live(),
        CommitteeView::Active => Committee::active(),
        CommitteeView::Archived => Committee::live() & Committee::status.eq(CommitteeStatus::Archived),
        CommitteeView::Trash => Committee::trashed(),
        CommitteeView::Open => holding(open),
        CommitteeView::Overdue => holding(open & Task::due_date.lt(late_before)),
        CommitteeView::Today => holding(open & Task::due_date.eq(today)),
        CommitteeView::Completed => holding(Task::live() & Task::top_level() & Task::status.eq(TaskStatus::Completed)),
    }
}

fn narrowed(query: &CommitteeQuery) -> Builder<Committee> {
    let phrase = query.search.as_deref().map(|search| normalize(search.trim()));

    Committee::query()
        .filter(Committee::visible_to(query.viewer))
        .filter(
            phrase
                .filter(|phrase| !phrase.is_empty())
                .map(|phrase| Committee::search_text.contains(phrase)),
        )
        .filter(Committee::scope.eq_if_some(query.scope))
}

#[derive(db::FromRow, Default)]
struct Tally {
    all: Option<i64>,
    active: Option<i64>,
    archived: Option<i64>,
    trash: Option<i64>,
    overdue: Option<i64>,
    today: Option<i64>,
    open: Option<i64>,
    completed: Option<i64>,
}
