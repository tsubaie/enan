use laravel::auth::Authorizable;
use laravel::db::{self, Builder};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use schemars::JsonSchema;
use serde::Serialize;

use super::CommitteeChoice;
use crate::actions::{audit, embeddings, tasks};
use crate::models::{
    Committee, CommitteeDecision, CommitteePolicy, DecisionStatus, Note, NotePolicy, Task, TaskStatus, User,
    ViewerScope,
};
use crate::support::embeddings::EmbeddingEntity;
use crate::support::json_schema::{Day, Moment};
use crate::support::search::normalize;
use crate::support::tasks::today;

/// What became of a decision write on a committee.
#[derive(Debug, PartialEq, Eq)]
pub enum DecisionWrite {
    Done,
    DuplicateCode,
    Stale,
    CommitteeDeleted,
    InvalidSourceNote,
}

#[laravel::input]
#[validate(authorize(CommitteePolicy::view, route))]
pub struct NewCommitteeDecision {
    #[validate(max_length(64))]
    pub reference_code: Option<String>,
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(max_length(50000))]
    pub rationale: Option<String>,
    pub decision_date: Option<Date>,
    #[serde(default)]
    pub status: DecisionStatus,
    #[validate(exists(Note::id, filter = Note::live()))]
    pub source_note_id: Option<Uuid>,
}

#[laravel::input]
#[validate(authorize(CommitteePolicy::view, route))]
pub struct EditCommitteeDecision {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(64))]
    pub reference_code: Sometimes<String>,
    #[validate(required, max_length(500))]
    pub title: Sometimes<String>,
    #[validate(max_length(50000))]
    pub rationale: Sometimes<Option<String>>,
    pub decision_date: Sometimes<Date>,
    pub status: Sometimes<DecisionStatus>,
    #[validate(exists(Note::id, filter = Note::live()))]
    pub source_note_id: Sometimes<Option<Uuid>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DecisionSourceNote {
    pub id: Uuid,
    pub title: String,
}

/// One formal decision/resolution on a committee.
#[derive(Debug, Serialize, JsonSchema)]
pub struct CommitteeDecisionSummary {
    pub id: Uuid,
    pub revision: i64,
    pub reference_code: String,
    pub title: String,
    pub rationale: Option<String>,
    #[schemars(with = "Day")]
    pub decision_date: Date,
    pub status: DecisionStatus,
    pub source_note: Option<DecisionSourceNote>,
    pub tasks_total: u64,
    pub tasks_completed: u64,
}

/// A decision read by its own ID, with the committee that took it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct DecisionDetail {
    #[serde(flatten)]
    pub row: CommitteeDecisionSummary,
    pub committee: CommitteeChoice,
    #[schemars(with = "Moment")]
    pub created_at: Timestamp,
    #[schemars(with = "Moment")]
    pub updated_at: Timestamp,
    pub can_edit: bool,
}

impl From<CommitteeDecision> for CommitteeDecisionSummary {
    fn from(decision: CommitteeDecision) -> Self {
        Self {
            source_note: decision.source_note.as_ref().map(|note| DecisionSourceNote {
                id: note.id,
                title: note.title.clone(),
            }),
            tasks_total: decision.tasks.count(),
            tasks_completed: decision.completed_tasks.count(),
            id: decision.id,
            revision: decision.revision,
            reference_code: decision.reference_code,
            title: decision.title,
            rationale: decision.rationale,
            decision_date: decision.decision_date,
            status: decision.status,
        }
    }
}

pub async fn add_decision(
    user: &User,
    committee: &Committee,
    input: NewCommitteeDecision,
) -> laravel::Result<DecisionWrite> {
    match create_decision(user, committee, input).await? {
        Ok(_) => Ok(DecisionWrite::Done),
        Err(write) => Ok(write),
    }
}

pub async fn create_decision(
    user: &User,
    committee: &Committee,
    input: NewCommitteeDecision,
) -> laravel::Result<Result<CommitteeDecision, DecisionWrite>> {
    if committee.deleted_at.is_some() {
        return Ok(Err(DecisionWrite::CommitteeDeleted));
    }
    if let Some(note_id) = input.source_note_id
        && !note_belongs_to_committee(note_id, committee.id).await?
    {
        return Ok(Err(DecisionWrite::InvalidSourceNote));
    }

    let decision_date = match input.decision_date {
        Some(date) => date,
        None => today()?,
    };
    let title = input.title.trim().to_owned();
    let rationale = input
        .rationale
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());

    let added = db::transaction(async |_| {
        let reference_code = match input
            .reference_code
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty())
        {
            Some(code) => code.to_owned(),
            None => suggest_decision_code(committee.id, decision_date.year()).await?,
        };

        if is_decision_code_taken(committee.id, &reference_code, None).await? {
            return Ok(Err(DecisionWrite::DuplicateCode));
        }

        let search_text = decision_search_text(&reference_code, &title, rationale.as_deref());
        let source_note = audit::note(input.source_note_id).await?;

        let decision = create!(CommitteeDecision {
            committee_id: committee.id,
            reference_code: reference_code.clone(),
            title: title.clone(),
            rationale,
            decision_date,
            status: input.status,
            source_note_id: input.source_note_id,
            search_text,
            created_by: user.id,
            updated_by: user.id,
        })
        .await?;

        audit::record_diff(
            user,
            "committee.decision_added",
            committee.id,
            audit::Changes::new()
                .named(&committee.name)
                .about("decision", [audit::Reference::new(decision.id, &title)])
                .reference("source_note", None, source_note)
                .added("reference_code", Some(reference_code))
                .added("decision", Some(title)),
        )
        .await?;

        Ok(Ok(decision))
    })
    .await;

    let result = match added {
        Err(error) if db::is_unique_violation(&error) => Ok(Err(DecisionWrite::DuplicateCode)),
        added => added,
    }?;

    if let Ok(decision) = &result {
        embeddings::mark_dirty(EmbeddingEntity::CommitteeDecision, decision.id).await?;
    }

    Ok(result)
}

pub async fn update_decision(
    user: &User,
    committee: &Committee,
    decision: &CommitteeDecision,
    input: EditCommitteeDecision,
) -> laravel::Result<DecisionWrite> {
    if committee.deleted_at.is_some() {
        return Ok(DecisionWrite::CommitteeDeleted);
    }

    let reference_code = input
        .reference_code
        .present()
        .map(|value| value.trim().to_owned())
        .unwrap_or_else(|| decision.reference_code.clone());
    let title = input
        .title
        .present()
        .map(|value| value.trim().to_owned())
        .unwrap_or_else(|| decision.title.clone());
    let rationale = match input.rationale.present() {
        Some(value) => value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned),
        None => decision.rationale.clone(),
    };
    let decision_date = input.decision_date.present().copied().unwrap_or(decision.decision_date);
    let status = input.status.present().copied().unwrap_or(decision.status);
    let source_note_id = match input.source_note_id.present() {
        Some(value) => *value,
        None => decision.source_note_id,
    };

    if source_note_id != decision.source_note_id
        && let Some(note_id) = source_note_id
        && !note_belongs_to_committee(note_id, committee.id).await?
    {
        return Ok(DecisionWrite::InvalidSourceNote);
    }

    let mut diff = audit::Changes::new()
        .named(&committee.name)
        .about("decision", [audit::Reference::new(decision.id, &title)]);
    let mut changed = false;

    if reference_code != decision.reference_code {
        diff = diff.diff(
            "reference_code",
            Some(decision.reference_code.clone()),
            Some(reference_code.clone()),
        );
        changed = true;
    }
    if title != decision.title {
        diff = diff.diff("decision", Some(decision.title.clone()), Some(title.clone()));
        changed = true;
    }
    if rationale != decision.rationale {
        diff = diff.diff("rationale", decision.rationale.clone(), rationale.clone());
        changed = true;
    }
    if decision_date != decision.decision_date {
        diff = diff.diff(
            "decision_date",
            Some(decision.decision_date.to_string()),
            Some(decision_date.to_string()),
        );
        changed = true;
    }
    if status != decision.status {
        diff = diff.diff("status", audit::label(&decision.status), audit::label(&status));
        changed = true;
    }
    if source_note_id != decision.source_note_id {
        diff = diff.reference(
            "source_note",
            audit::note(decision.source_note_id).await?,
            audit::note(source_note_id).await?,
        );
        changed = true;
    }

    if !changed {
        return Ok(DecisionWrite::Done);
    }

    let search_text = decision_search_text(&reference_code, &title, rationale.as_deref());
    let save = CommitteeDecision::query()
        .filter(
            CommitteeDecision::id.eq(decision.id)
                & CommitteeDecision::revision.eq(input.revision)
                & CommitteeDecision::live(),
        )
        .update()
        .reference_code(reference_code.clone())
        .title(title)
        .rationale(rationale)
        .decision_date(decision_date)
        .status(status)
        .source_note_id(source_note_id)
        .search_text(search_text)
        .increment(CommitteeDecision::revision, 1)
        .updated_by(user.id);

    let saved = db::transaction(async |_| {
        if is_decision_code_taken(committee.id, &reference_code, Some(decision.id)).await? {
            return Ok(DecisionWrite::DuplicateCode);
        }
        if save.await? == 0 {
            return Ok(DecisionWrite::Stale);
        }

        audit::record_diff(user, "committee.decision_updated", committee.id, diff).await?;

        Ok(DecisionWrite::Done)
    })
    .await;

    let outcome = match saved {
        Err(error) if db::is_unique_violation(&error) => Ok(DecisionWrite::DuplicateCode),
        saved => saved,
    }?;

    if outcome == DecisionWrite::Done {
        embeddings::mark_dirty(EmbeddingEntity::CommitteeDecision, decision.id).await?;
    }

    Ok(outcome)
}

pub async fn remove_decision(
    user: &User,
    committee: &Committee,
    decision: &CommitteeDecision,
) -> laravel::Result<bool> {
    let delete = CommitteeDecision::query()
        .filter(CommitteeDecision::id.eq(decision.id) & CommitteeDecision::live())
        .update()
        .increment(CommitteeDecision::revision, 1)
        .deleted_at(laravel::now())
        .updated_by(user.id);

    let removed = db::transaction(async |_| {
        if delete.await? == 0 {
            return Ok(false);
        }

        audit::record_diff(
            user,
            "committee.decision_removed",
            committee.id,
            audit::Changes::new()
                .named(&committee.name)
                .about("decision", [audit::Reference::new(decision.id, &decision.title)])
                .removed("reference_code", Some(decision.reference_code.clone())),
        )
        .await?;

        Ok(true)
    })
    .await?;

    if removed {
        embeddings::delete_for(EmbeddingEntity::CommitteeDecision, &[decision.id]).await?;
    }

    Ok(removed)
}

/// ACCESS-I05: only copies `decision.source_note_id` when the caller can view that note, and keeps
/// task creation + decision linking in one transaction.
pub async fn add_decision_task(
    user: &User,
    committee: &Committee,
    decision: &CommitteeDecision,
    title: String,
) -> laravel::Result<Option<Task>> {
    let source_note_id = match decision.source_note_id {
        Some(note_id) => match Note::find(note_id).await? {
            Some(note) if note.deleted_at.is_none() && user.can(NotePolicy::view, &note).await? => Some(note.id),
            _ => None,
        },
        None => None,
    };

    db::transaction(async |_| {
        let Some(task) = tasks::create(
            user,
            tasks::NewTask {
                title,
                description: None,
                status: TaskStatus::default(),
                priority: None,
                due_date: None,
                parent_id: None,
                owner_id: None,
                committee_id: Some(committee.id),
                source_note_id,
            },
        )
        .await?
        else {
            return Ok(None);
        };

        Task::query()
            .filter(Task::id.eq(task.id))
            .update()
            .decision_id(decision.id)
            .await?;

        Ok(Some(task))
    })
    .await
}

pub(super) fn next_code_from<'a>(codes: impl Iterator<Item = &'a str>, year: i16) -> String {
    let prefix = format!("RES-{year}-");
    let max_seq = codes
        .filter_map(|code| {
            code.trim()
                .to_ascii_uppercase()
                .strip_prefix(&prefix)?
                .parse::<u32>()
                .ok()
        })
        .max()
        .unwrap_or(0);

    format!("{prefix}{:02}", max_seq + 1)
}

pub(super) async fn decisions_of(
    committee: &Committee,
    scope: Option<ViewerScope>,
) -> laravel::Result<Vec<CommitteeDecisionSummary>> {
    let rows = held_by(committee, scope)
        .order_by(CommitteeDecision::decision_date.desc())
        .order_by(CommitteeDecision::created_at.desc())
        .order_by(CommitteeDecision::id.desc())
        .get()
        .await?;

    Ok(rows.into_iter().map(CommitteeDecisionSummary::from).collect())
}

/// The committee a decision is read and changed through. A decision is hidden with its committee.
pub async fn committee_of(user: &User, decision: &CommitteeDecision) -> laravel::Result<Committee> {
    let committee = Committee::find_or_fail(decision.committee_id).await?;
    user.authorize(CommitteePolicy::view, &committee).await?;

    Ok(committee)
}

/// `None` when the committee does not list the decision any more.
pub async fn open_decision(
    user: &User,
    committee: &Committee,
    decision: Uuid,
) -> laravel::Result<Option<DecisionDetail>> {
    let Some(decision) = held_by(committee, user.viewer_scope().await?)
        .filter(CommitteeDecision::id.eq(decision))
        .first()
        .await?
    else {
        return Ok(None);
    };

    Ok(Some(DecisionDetail {
        can_edit: committee.deleted_at.is_none() && user.can(CommitteePolicy::update, committee).await?,
        created_at: decision.created_at,
        updated_at: decision.updated_at,
        committee: CommitteeChoice::from(committee),
        row: CommitteeDecisionSummary::from(decision),
    }))
}

/// Authorized change of nothing but a decision's status.
pub async fn change_decision_status(
    user: &User,
    committee: &Committee,
    decision: &CommitteeDecision,
    revision: i64,
    status: DecisionStatus,
) -> laravel::Result<()> {
    user.authorize(CommitteePolicy::update, committee).await?;

    let input = EditCommitteeDecision {
        revision,
        reference_code: Sometimes::Missing,
        title: Sometimes::Missing,
        rationale: Sometimes::Missing,
        decision_date: Sometimes::Missing,
        status: Sometimes::Present(status),
        source_note_id: Sometimes::Missing,
    };

    settle_decision(update_decision(user, committee, decision, input).await?)
}

pub fn settle_decision(write: DecisionWrite) -> laravel::Result<()> {
    match write {
        DecisionWrite::Done => Ok(()),
        DecisionWrite::DuplicateCode => invalid!(reference_code => "duplicate"),
        DecisionWrite::Stale => invalid!(revision => "conflict"),
        DecisionWrite::CommitteeDeleted => invalid!(committee_id => "deleted"),
        DecisionWrite::InvalidSourceNote => invalid!(source_note_id => "invalid"),
    }
}

/// The decisions a committee lists, each with what the viewer may know of its tasks and its note.
fn held_by(committee: &Committee, scope: Option<ViewerScope>) -> Builder<CommitteeDecision> {
    let filter = match (committee.deleted_at, committee.deleted_op_id) {
        (Some(_), Some(op)) => {
            CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::deleted_op_id.eq(op)
        }
        _ => CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::live(),
    };
    let visible = Task::directly_visible_to(scope);

    CommitteeDecision::query()
        .filter(filter)
        .with_count_where(CommitteeDecision::tasks, visible.clone())
        .with_count_where(CommitteeDecision::completed_tasks, visible)
        .with_where(
            CommitteeDecision::source_note,
            db::all([Some(Note::live()), Note::visible_to(scope)]),
        )
}

async fn suggest_decision_code(committee_id: Uuid, year: i16) -> laravel::Result<String> {
    let codes: Vec<String> = CommitteeDecision::query()
        .filter(CommitteeDecision::committee_id.eq(committee_id) & CommitteeDecision::live())
        .pluck(CommitteeDecision::reference_code)
        .await?;

    Ok(next_code_from(codes.iter().map(String::as_str), year))
}

async fn is_decision_code_taken(committee_id: Uuid, code: &str, except: Option<Uuid>) -> laravel::Result<bool> {
    CommitteeDecision::query()
        .filter(
            CommitteeDecision::committee_id.eq(committee_id)
                & CommitteeDecision::live()
                & db::raw!("lower(reference_code) = lower({code})"),
        )
        .filter(except.map(|id| CommitteeDecision::id.ne(id)))
        .exists()
        .await
}

async fn note_belongs_to_committee(note_id: Uuid, committee_id: Uuid) -> laravel::Result<bool> {
    Note::query()
        .filter(Note::id.eq(note_id) & Note::live() & Note::committee_id.eq(committee_id))
        .exists()
        .await
}

pub(crate) fn decision_search_text(reference_code: &str, title: &str, rationale: Option<&str>) -> String {
    let mut parts = vec![normalize(reference_code), normalize(title)];
    if let Some(rationale) = rationale {
        parts.push(normalize(rationale));
    }
    parts.join("\n")
}
