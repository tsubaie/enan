use laravel::ai::{self, Tool, tools};
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::actions::settings;
use crate::actions::{notes, search};
use crate::ai::agents::{NotePlannerAgent, VoicePlannerAgent};
use crate::models::{Committee, CommitteeDecision, Note, Person, Task, User, ViewerScope};
use crate::support::search::normalize;

const AGENT_SIMILARITY_LIMIT: u64 = 5;

async fn live_caller(user_id: Uuid) -> laravel::Result<Option<(User, Option<ViewerScope>)>> {
    let Some(user) = User::find(user_id).await? else {
        return Ok(None);
    };
    if !user.is_active {
        return Ok(None);
    }
    let viewer = user.viewer_scope().await?;
    Ok(Some((user, viewer)))
}

/// Viewer-scoped semantic task lookup tool for AI planners (`#187 Stage 5`).
pub fn find_related_tasks<A: ?Sized>(user_id: Uuid) -> Tool<A> {
    tools::similarity_search_using(
        "find_related_tasks",
        "Find existing visible workspace tasks with a similar meaning to check for duplicates or related follow-ups.",
        move |query| async move {
            let Some((user, viewer)) = live_caller(user_id).await? else {
                return Ok(json!({ "tasks": [] }));
            };
            let tasks = search::find_related_tasks(&user, viewer, &query, false, false, AGENT_SIMILARITY_LIMIT).await?;
            Ok(json!({ "tasks": tasks }))
        },
    )
}

/// Viewer-scoped semantic note lookup tool for AI planners (`#187 Stage 5`).
pub fn find_related_notes<A: ?Sized>(user_id: Uuid, exclude_note_id: Option<Uuid>, approval: String) -> Tool<A> {
    tools::similarity_search_using(
        "find_related_notes",
        "Find existing visible workspace notes or meeting minutes covering a related topic for grounding context.",
        move |query| {
            let approval = approval.clone();
            async move {
                if settings::get("ai.search_text_approval").await?.as_str() != Some(approval.as_str()) {
                    return Ok(json!({ "notes": [] }));
                }
                let Some((user, viewer)) = live_caller(user_id).await? else {
                    return Ok(json!({ "notes": [] }));
                };
                let notes =
                    search::find_related_notes(&user, viewer, &query, exclude_note_id, AGENT_SIMILARITY_LIMIT).await?;
                Ok(json!({ "notes": notes }))
            }
        },
    )
}

/// Viewer-scoped semantic committee decision lookup tool for AI planners (`#187 Stage 5`).
pub fn find_related_decisions<A: ?Sized>(user_id: Uuid, committee_id: Option<Uuid>) -> Tool<A> {
    tools::similarity_search_using(
        "find_related_decisions",
        "Find existing visible formal committee decisions with a similar meaning to avoid logging duplicate decisions.",
        move |query| async move {
            let Some((user, viewer)) = live_caller(user_id).await? else {
                return Ok(json!({ "decisions": [] }));
            };
            let decisions =
                search::find_related_decisions(&user, viewer, &query, committee_id, false, AGENT_SIMILARITY_LIMIT)
                    .await?;
            Ok(json!({ "decisions": decisions }))
        },
    )
}

async fn query_people(query: Option<&str>) -> laravel::Result<Value> {
    let needle = query.map(normalize).filter(|value| !value.is_empty());

    let people = Person::query()
        .filter(Person::live())
        .filter(Person::search_text.contains_if_some(needle))
        .order_by(Person::full_name)
        .order_by(Person::id)
        .limit(30)
        .get()
        .await?;

    let matches: Vec<Value> = people
        .into_iter()
        .map(|person| {
            json!({
                "id": person.id,
                "full_name": person.full_name,
                "display_name": person.display_name,
                "is_assignable": person.is_assignable,
            })
        })
        .collect();

    Ok(json!({ "people": matches }))
}

/// Search live people in the workspace directory (name and whether they can be assigned tasks).
#[ai::tool]
pub async fn lookup_people(
    _agent: &NotePlannerAgent,
    /// Optional partial name to search for (leave blank to list active assignable people).
    query: Option<String>,
) -> laravel::Result<Value> {
    query_people(query.as_deref()).await
}

/// Search live people in the workspace directory while planning a voice capture (`VOICE-B08`).
#[ai::tool]
pub async fn lookup_voice_people(
    _agent: &VoicePlannerAgent,
    /// Optional partial name to search for (leave blank to list active assignable people).
    query: Option<String>,
) -> laravel::Result<Value> {
    query_people(query.as_deref()).await
}

async fn query_workspace_tags(viewer: Option<ViewerScope>) -> laravel::Result<Value> {
    let tags: Vec<String> = notes::tags(viewer).await?.into_iter().map(|entry| entry.tag).collect();

    Ok(json!({ "tags": tags }))
}

/// List existing live note tags visible to the caller while planning a voice capture (`VOICE-B08`).
#[ai::tool]
pub async fn lookup_voice_workspace_tags(agent: &VoicePlannerAgent) -> laravel::Result<Value> {
    query_workspace_tags(agent.viewer).await
}

/// List tasks already linked to the current note (scoped to what the caller can see) to avoid duplicates.
#[ai::tool]
pub async fn lookup_existing_note_tasks(agent: &NotePlannerAgent) -> laravel::Result<Value> {
    let Some(note) = Note::query()
        .filter(Note::id.eq(agent.note_id) & Note::live())
        .filter(Note::visible_to(agent.viewer))
        .first()
        .await?
    else {
        return Ok(json!({ "tasks": [] }));
    };

    let tasks = note
        .tasks()
        .filter(Task::directly_visible_to(agent.viewer))
        .order_by(Task::created_at)
        .order_by(Task::id)
        .limit(50)
        .get()
        .await?;

    let items: Vec<Value> = tasks
        .into_iter()
        .map(|task| {
            json!({
                "id": task.id,
                "title": task.title,
                "status": task.status,
                "due_date": task.due_date.map(|date| date.to_string()),
            })
        })
        .collect();

    Ok(json!({ "tasks": items }))
}

/// List existing live note tags visible to the caller so suggestions reuse existing workspace tags.
#[ai::tool]
pub async fn lookup_workspace_tags(agent: &NotePlannerAgent) -> laravel::Result<Value> {
    query_workspace_tags(agent.viewer).await
}

/// List recent formal decisions on the note's committee (when visible to the caller) to avoid duplicates.
#[ai::tool]
pub async fn lookup_committee_decisions(agent: &NotePlannerAgent) -> laravel::Result<Value> {
    let Some(committee_id) = agent.committee_id else {
        return Ok(json!({ "decisions": [] }));
    };

    let visible = Committee::query()
        .filter(Committee::id.eq(committee_id) & Committee::live())
        .filter(Committee::visible_to(agent.viewer))
        .exists()
        .await?;
    if !visible {
        return Ok(json!({ "decisions": [] }));
    }

    let decisions = CommitteeDecision::query()
        .filter(CommitteeDecision::committee_id.eq(committee_id) & CommitteeDecision::live())
        .order_by(CommitteeDecision::decision_date.desc())
        .order_by(CommitteeDecision::id)
        .limit(30)
        .get()
        .await?;

    let items: Vec<Value> = decisions
        .into_iter()
        .map(|decision| {
            json!({
                "reference_code": decision.reference_code,
                "title": decision.title,
                "decision_date": decision.decision_date.to_string(),
                "status": decision.status,
            })
        })
        .collect();

    Ok(json!({ "decisions": items }))
}
