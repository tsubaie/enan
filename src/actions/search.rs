use laravel::db::{self, IntoExpr};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::task;
use serde::Serialize;

use crate::models::{
    Committee, CommitteeDecision, CommitteePolicy, Kpi, KpiPolicy, Note, NotePolicy, Person, PersonPolicy, Task,
    TaskPolicy, User, ViewerScope,
};
use crate::support::search::normalize;

pub const MIN_QUERY_LENGTH: usize = 2;
pub const PER_MODULE_LIMIT: u64 = 5;
pub const DEFAULT_LIMIT: usize = 20;

#[laravel::query]
pub struct SearchQuery {
    #[validate(max_length(200))]
    pub q: Option<String>,
    #[validate(min_value(1), max_value(20))]
    pub limit: Option<usize>,
}

impl SearchQuery {
    pub async fn run(&self, user: &User) -> laravel::Result<SearchResult> {
        let query = self.q.as_deref().unwrap_or_default();

        search(user, query, self.limit.unwrap_or(DEFAULT_LIMIT)).await
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub module: &'static str,
    pub id: Uuid,
    pub title: String,
    pub subtitle: Option<String>,
    pub href: String,
    /// `0` when the normalized title/name starts with the query, `1` for a match anywhere else.
    pub rank: u8,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    pub unavailable: Vec<&'static str>,
}

/// SEARCH-B01..B06: fans out concurrently across all five modules, interleaving hits round-robin.
pub async fn search(user: &User, query: &str, limit: usize) -> laravel::Result<SearchResult> {
    let normalized = normalize(query);
    let phrase = normalized.trim();

    if phrase.chars().count() < MIN_QUERY_LENGTH || limit == 0 {
        return Ok(SearchResult::default());
    }

    let viewer = user.viewer_scope().await?;
    let (tasks, notes, people, committees, kpis) = task::join!(
        search_tasks(user, viewer, phrase),
        search_notes(user, viewer, phrase),
        search_people(user, phrase),
        search_committees(user, viewer, phrase),
        search_kpis(user, viewer, phrase),
    );

    let results: [(&'static str, laravel::Result<Vec<Hit>>); 5] = [
        ("tasks", tasks),
        ("notes", notes),
        ("people", people),
        ("committees", committees),
        ("kpis", kpis),
    ];

    let mut groups = Vec::with_capacity(results.len());
    let mut unavailable = Vec::new();

    for (module, result) in results {
        match result {
            Ok(hits) => groups.push(hits),
            Err(error) => {
                tracing::warn!(module, %error, "global search provider failed");
                unavailable.push(module);
            }
        }
    }

    Ok(SearchResult {
        hits: merge_hits(groups, limit.min(DEFAULT_LIMIT)),
        unavailable,
    })
}

/// SEARCH-B03: sorts each module's hits by prefix-first rank, then interleaves round-robin across
/// modules so every matching module is represented without inventing a cross-module score.
pub fn merge_hits(groups: Vec<Vec<Hit>>, limit: usize) -> Vec<Hit> {
    let queues: Vec<Vec<Hit>> = groups
        .into_iter()
        .filter(|group| !group.is_empty())
        .map(|mut group| {
            group.sort_by_key(|hit| hit.rank);
            group
        })
        .collect();

    let mut merged = Vec::with_capacity(limit.min(queues.iter().map(Vec::len).sum()));

    for round in 0.. {
        let before = merged.len();

        for queue in &queues {
            if let Some(hit) = queue.get(round) {
                merged.push(hit.clone());
                if merged.len() == limit {
                    return merged;
                }
            }
        }

        if merged.len() == before {
            break;
        }
    }

    merged
}

async fn search_tasks(user: &User, viewer: Option<ViewerScope>, phrase: &str) -> laravel::Result<Vec<Hit>> {
    if !user.can(TaskPolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let rows = Task::query()
        .filter(Task::live() & Task::search_text.contains(phrase))
        .filter(Task::directly_visible_to(viewer))
        .with_where(Task::committee, Committee::live())
        .order_by((!Task::search_text.starts_with(phrase)).into_expr())
        .order_by(Task::updated_at.desc())
        .order_by(Task::id.desc())
        .limit(PER_MODULE_LIMIT)
        .get()
        .await?;

    Ok(rows
        .into_iter()
        .map(|task| {
            let subtitle = task
                .committee
                .try_loaded()
                .and_then(Option::as_ref)
                .map(|committee| committee.name.clone())
                .or_else(|| task.due_date.map(|date| date.to_string()));
            let panel = task.parent_id.unwrap_or(task.id);

            Hit {
                module: "tasks",
                rank: u8::from(!task.search_text.starts_with(phrase)),
                href: format!("/tasks?panel={panel}"),
                id: task.id,
                title: task.title,
                subtitle,
            }
        })
        .collect())
}

async fn search_notes(user: &User, viewer: Option<ViewerScope>, phrase: &str) -> laravel::Result<Vec<Hit>> {
    if !user.can(NotePolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let rows = Note::query()
        .filter(
            Note::live()
                & (Note::search_text.contains(phrase)
                    | Note::participants.exists_where(Person::live() & Person::search_text.contains(phrase))),
        )
        .filter(Note::visible_to(viewer))
        .order_by((!Note::search_text.starts_with(phrase)).into_expr())
        .order_by(Note::note_date.desc())
        .order_by(Note::id.desc())
        .limit(PER_MODULE_LIMIT)
        .get()
        .await?;

    Ok(rows
        .into_iter()
        .map(|note| Hit {
            module: "notes",
            rank: u8::from(!note.search_text.starts_with(phrase)),
            href: format!("/notes?panel={}", note.id),
            id: note.id,
            title: note.title,
            subtitle: Some(note.note_date.to_string()),
        })
        .collect())
}

async fn search_people(user: &User, phrase: &str) -> laravel::Result<Vec<Hit>> {
    if !user.can(PersonPolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let rows = Person::query()
        .filter(Person::live() & Person::search_text.contains(phrase))
        .order_by((!Person::search_text.starts_with(phrase)).into_expr())
        .order_by(Person::full_name.asc())
        .order_by(Person::id.asc())
        .limit(PER_MODULE_LIMIT)
        .get()
        .await?;

    Ok(rows
        .into_iter()
        .map(|person| {
            let subtitle = match (person.role_title.as_deref(), person.organization.as_deref()) {
                (Some(role), Some(org)) => Some(format!("{role} · {org}")),
                (Some(role), None) => Some(role.to_owned()),
                (None, Some(org)) => Some(org.to_owned()),
                (None, None) => None,
            };

            Hit {
                module: "people",
                rank: u8::from(!person.search_text.starts_with(phrase)),
                href: format!("/people?panel={}", person.id),
                id: person.id,
                title: person.name().to_owned(),
                subtitle,
            }
        })
        .collect())
}

async fn search_committees(user: &User, viewer: Option<ViewerScope>, phrase: &str) -> laravel::Result<Vec<Hit>> {
    if !user.can(CommitteePolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let rows = Committee::query()
        .filter(Committee::live() & Committee::search_text.contains(phrase))
        .filter(Committee::visible_to(viewer))
        .order_by((!Committee::search_text.starts_with(phrase)).into_expr())
        .order_by(Committee::sort_order.asc())
        .order_by(Committee::id.asc())
        .limit(PER_MODULE_LIMIT)
        .get()
        .await?;

    let mut hits: Vec<Hit> = rows
        .into_iter()
        .map(|committee| Hit {
            module: "committees",
            rank: u8::from(!committee.search_text.starts_with(phrase)),
            href: format!("/committees?panel={}", committee.id),
            id: committee.id,
            title: committee.name,
            subtitle: committee.ownership,
        })
        .collect();

    let decisions = CommitteeDecision::query()
        .filter(CommitteeDecision::live() & CommitteeDecision::search_text.contains(phrase))
        .with_required_where(
            CommitteeDecision::committee,
            db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
        )
        .order_by((!CommitteeDecision::search_text.starts_with(phrase)).into_expr())
        .order_by(CommitteeDecision::decision_date.desc())
        .order_by(CommitteeDecision::id.desc())
        .limit(PER_MODULE_LIMIT)
        .get()
        .await?;

    hits.extend(decisions.into_iter().map(|decision| Hit {
        module: "committees",
        rank: u8::from(!decision.search_text.starts_with(phrase)),
        href: format!("/committees?view=all&panel={}", decision.committee_id),
        id: decision.id,
        title: format!("{} · {}", decision.reference_code, decision.title),
        subtitle: Some(decision.committee.name.clone()),
    }));

    hits.sort_by_key(|hit| hit.rank);
    hits.truncate(PER_MODULE_LIMIT as usize);

    Ok(hits)
}

async fn search_kpis(user: &User, viewer: Option<ViewerScope>, phrase: &str) -> laravel::Result<Vec<Hit>> {
    if !user.can(KpiPolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let rows = Kpi::query()
        .filter(Kpi::live() & Kpi::search_text.contains(phrase))
        .filter(Kpi::visible_to(viewer))
        .order_by((!Kpi::search_text.starts_with(phrase)).into_expr())
        .order_by(Kpi::sort_order.asc())
        .order_by(Kpi::id.asc())
        .limit(PER_MODULE_LIMIT)
        .get()
        .await?;

    Ok(rows
        .into_iter()
        .map(|kpi| Hit {
            module: "kpis",
            rank: u8::from(!kpi.search_text.starts_with(phrase)),
            href: format!("/kpis?panel={}", kpi.id),
            id: kpi.id,
            title: kpi.name,
            subtitle: kpi.category,
        })
        .collect())
}
