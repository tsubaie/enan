use super::ranking::SEMANTIC_RELATIVE_BAND;
use super::*;

#[derive(Debug, Clone, Serialize)]
pub struct RelatedTask {
    pub id: Uuid,
    pub title: String,
    pub status: TaskStatus,
    pub due_date: Option<String>,
    pub similarity: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RelatedNote {
    pub id: Uuid,
    pub title: String,
    pub note_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    pub similarity: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RelatedDecision {
    pub id: Uuid,
    pub committee_id: Uuid,
    pub committee_name: String,
    pub reference_code: String,
    pub title: String,
    pub decision_date: String,
    pub status: DecisionStatus,
    pub similarity: f64,
}

#[derive(Debug, db::FromRow)]
struct RankedIdRow {
    id: Uuid,
    distance: f64,
}

fn similarity_score(distance: f64) -> f64 {
    ((1.0 - distance).clamp(0.0, 1.0) * 100.0).round() / 100.0
}

/// Viewer-scoped semantic task lookup for AI agents and duplicate detection (#187 Stage 5).
pub async fn find_related_tasks(
    user: &User,
    viewer: Option<ViewerScope>,
    query: &str,
    open_only: bool,
    duplicate_only: bool,
    limit: u64,
) -> laravel::Result<Vec<RelatedTask>> {
    let normalized = normalize(query);
    let cleaned = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    let phrase = cleaned.as_str();
    if phrase.chars().count() < MIN_SEMANTIC_QUERY_LENGTH || limit == 0 {
        return Ok(Vec::new());
    }
    if !user.can(TaskPolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let Some(q) = embed_search_query(user, phrase).await.ok().flatten() else {
        return Ok(Vec::new());
    };
    let max_distance = if duplicate_only {
        q.duplicate_max_distance
    } else {
        q.max_distance
    };

    let distance = db::col("task_embeddings.embedding").cosine_distance(&q.vector);
    let mut query_builder = db::table("tasks")
        .join(
            "task_embeddings",
            db::col("task_embeddings.task_id").eq(Task::id)
                & db::col("task_embeddings.embedding_profile").eq(q.profile.as_str())
                & db::col("task_embeddings.source_revision").eq(Task::revision),
        )
        .select((db::col("tasks.id").alias("id"), distance.clone().alias("distance")))
        .filter(Task::live())
        .filter(tasks::live_parent())
        .filter(Task::directly_visible_to(viewer))
        .filter(distance.clone().le(max_distance));
    if open_only {
        query_builder = query_builder.filter(Task::open());
    }

    let mut ranked: Vec<RankedIdRow> = query_builder
        .order_by(distance)
        .order_by(Task::updated_at.desc())
        .order_by(Task::id.desc())
        .limit(limit)
        .get()
        .await?;

    if ranked.is_empty() {
        return Ok(Vec::new());
    }
    if !duplicate_only {
        let cutoff = ranked[0].distance + SEMANTIC_RELATIVE_BAND;
        ranked.retain(|row| row.distance <= cutoff);
    }

    let ids: Vec<Uuid> = ranked.iter().map(|row| row.id).collect();
    let mut hydrate = Task::query()
        .filter(Task::id.is_in(&ids) & Task::live())
        .filter(tasks::live_parent())
        .filter(Task::directly_visible_to(viewer));
    if open_only {
        hydrate = hydrate.filter(Task::open());
    }
    let mut by_id: HashMap<Uuid, Task> = hydrate.get().await?.into_iter().map(|task| (task.id, task)).collect();

    Ok(ranked
        .into_iter()
        .filter_map(|row| {
            by_id.remove(&row.id).map(|task| RelatedTask {
                id: task.id,
                title: task.title,
                status: task.status,
                due_date: task.due_date.map(|date| date.to_string()),
                similarity: similarity_score(row.distance),
            })
        })
        .collect())
}

/// Viewer-scoped semantic note lookup for AI agents (#187 Stage 5).
pub async fn find_related_notes(
    user: &User,
    viewer: Option<ViewerScope>,
    query: &str,
    exclude_note_id: Option<Uuid>,
    limit: u64,
) -> laravel::Result<Vec<RelatedNote>> {
    let normalized = normalize(query);
    let cleaned = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    let phrase = cleaned.as_str();
    if phrase.chars().count() < MIN_SEMANTIC_QUERY_LENGTH || limit == 0 {
        return Ok(Vec::new());
    }
    if !user.can(NotePolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let Some(q) = embed_search_query(user, phrase).await.ok().flatten() else {
        return Ok(Vec::new());
    };
    let notes_profile = crate::support::embeddings::note_profile(&q.profile);
    let profiles = [q.profile.as_str(), notes_profile.as_str()];
    let distance = db::col("note_chunks.embedding").cosine_distance(&q.vector);
    let min_distance = distance.clone().min();

    let mut query_builder = db::table("notes")
        .join(
            "note_chunks",
            db::col("note_chunks.note_id").eq(Note::id) & db::col("note_chunks.embedding_profile").is_in(profiles),
        )
        .select((db::col("notes.id").alias("id"), min_distance.clone().alias("distance")))
        .filter(Note::live())
        .filter(Note::visible_to(viewer))
        .filter(distance.le(q.max_distance));
    if let Some(excluded) = exclude_note_id {
        query_builder = query_builder.filter(Note::id.ne(excluded));
    }

    let mut ranked: Vec<RankedIdRow> = query_builder
        .group_by([Note::id])
        .order_by(min_distance)
        .order_by(Note::id.desc())
        .limit(limit)
        .get()
        .await?;

    if ranked.is_empty() {
        return Ok(Vec::new());
    }
    let cutoff = ranked[0].distance + SEMANTIC_RELATIVE_BAND;
    ranked.retain(|row| row.distance <= cutoff);

    let ids: Vec<Uuid> = ranked.iter().map(|row| row.id).collect();
    #[derive(db::FromRow)]
    struct Span {
        note_id: Uuid,
        char_start: i32,
        char_end: i32,
    }
    let spans: Vec<Span> = db::table("note_chunks")
        .select((db::col("note_id"), db::col("char_start"), db::col("char_end")))
        .filter(db::col("embedding_profile").is_in(profiles))
        .filter(db::col("note_id").is_in(&ids))
        .order_by(db::col("embedding").cosine_distance(&q.vector))
        .order_by(db::col("chunk_index"))
        .get()
        .await?;
    let mut nearest = HashMap::new();
    for span in spans {
        nearest.entry(span.note_id).or_insert(span);
    }

    let mut by_id: HashMap<Uuid, Note> = Note::query()
        .filter(Note::id.is_in(&ids) & Note::live())
        .filter(Note::visible_to(viewer))
        .get()
        .await?
        .into_iter()
        .map(|note| (note.id, note))
        .collect();

    Ok(ranked
        .into_iter()
        .filter_map(|row| {
            by_id.remove(&row.id).map(|note| {
                let chunk_text = match (nearest.get(&row.id), note.content.as_deref()) {
                    (Some(span), Some(content)) => Some(
                        content
                            .chars()
                            .skip(span.char_start.max(0) as usize)
                            .take(span.char_end.saturating_sub(span.char_start.max(0)).max(0) as usize)
                            .collect::<String>(),
                    ),
                    _ => note.content.clone(),
                };
                RelatedNote {
                    id: note.id,
                    title: note.title,
                    note_date: note.note_date.to_string(),
                    excerpt: passage(chunk_text.as_deref(), phrase, true),
                    similarity: similarity_score(row.distance),
                }
            })
        })
        .collect())
}

/// Viewer-scoped semantic committee decision lookup for AI agents and duplicate detection (#187 Stage 5).
pub async fn find_related_decisions(
    user: &User,
    viewer: Option<ViewerScope>,
    query: &str,
    committee_id: Option<Uuid>,
    duplicate_only: bool,
    limit: u64,
) -> laravel::Result<Vec<RelatedDecision>> {
    let normalized = normalize(query);
    let cleaned = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    let phrase = cleaned.as_str();
    if phrase.chars().count() < MIN_SEMANTIC_QUERY_LENGTH || limit == 0 {
        return Ok(Vec::new());
    }
    if !user.can(CommitteePolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let Some(q) = embed_search_query(user, phrase).await.ok().flatten() else {
        return Ok(Vec::new());
    };
    let max_distance = if duplicate_only {
        q.duplicate_max_distance
    } else {
        q.max_distance
    };

    let distance = db::col("committee_decision_embeddings.embedding").cosine_distance(&q.vector);
    let mut query_builder = db::table("committee_decisions")
        .join(
            "committee_decision_embeddings",
            db::col("committee_decision_embeddings.committee_decision_id").eq(CommitteeDecision::id)
                & db::col("committee_decision_embeddings.embedding_profile").eq(q.profile.as_str())
                & db::col("committee_decision_embeddings.source_revision").eq(CommitteeDecision::revision),
        )
        .join(
            "committees",
            Committee::id.eq(CommitteeDecision::committee_id) & Committee::live(),
        )
        .select((
            db::col("committee_decisions.id").alias("id"),
            distance.clone().alias("distance"),
        ))
        .filter(CommitteeDecision::live())
        .filter(Committee::visible_to(viewer))
        .filter(distance.clone().le(max_distance));
    if let Some(cid) = committee_id {
        query_builder = query_builder.filter(CommitteeDecision::committee_id.eq(cid));
    }

    let mut ranked: Vec<RankedIdRow> = query_builder
        .order_by(distance)
        .order_by(CommitteeDecision::decision_date.desc())
        .order_by(CommitteeDecision::id.desc())
        .limit(limit)
        .get()
        .await?;

    if ranked.is_empty() {
        return Ok(Vec::new());
    }
    if !duplicate_only {
        let cutoff = ranked[0].distance + SEMANTIC_RELATIVE_BAND;
        ranked.retain(|row| row.distance <= cutoff);
    }

    let ids: Vec<Uuid> = ranked.iter().map(|row| row.id).collect();
    let mut by_id: HashMap<Uuid, CommitteeDecision> = CommitteeDecision::query()
        .filter(CommitteeDecision::id.is_in(&ids) & CommitteeDecision::live())
        .with_required_where(
            CommitteeDecision::committee,
            db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
        )
        .get()
        .await?
        .into_iter()
        .map(|decision| (decision.id, decision))
        .collect();

    Ok(ranked
        .into_iter()
        .filter_map(|row| {
            by_id.remove(&row.id).map(|decision| RelatedDecision {
                id: decision.id,
                committee_id: decision.committee_id,
                committee_name: decision.committee.name.clone(),
                reference_code: decision.reference_code,
                title: decision.title,
                decision_date: decision.decision_date.to_string(),
                status: decision.status,
                similarity: similarity_score(row.distance),
            })
        })
        .collect())
}
