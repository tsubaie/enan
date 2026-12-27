use super::*;

pub(super) fn task_to_hit(task: Task, phrase: &str, semantic_context: bool) -> Hit {
    let subtitle = task
        .committee
        .try_loaded()
        .and_then(Option::as_ref)
        .map(|committee| committee.name.clone())
        .or_else(|| task.due_date.map(|date| date.to_string()));
    let panel = task.parent_id.unwrap_or(task.id);

    Hit {
        kind: SearchKind::Tasks,
        revision: task.revision,
        related: false,
        excerpt: passage(task.description.as_deref(), phrase, semantic_context),
        module: "tasks",
        relevance: 0,
        rank: u8::from(!task.search_text.starts_with(phrase)),
        href: format!("/tasks?panel={panel}"),
        id: task.id,
        title: task.title,
        subtitle,
    }
}

pub(super) async fn search_tasks(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    original: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
    pass: lexical::Pass<'_>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(TaskPolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let fuzzy = pass.fuzzy();
    let lexical_limit = CANDIDATE_POOL_LIMIT;

    let lexical_fut = async {
        let parent_live = matches!(pass, lexical::Pass::Aliases(_)).then(|| {
            db::all([db::raw!(
                "(tasks.parent_id IS NULL OR EXISTS
                    (SELECT FROM tasks p WHERE p.id=tasks.parent_id AND p.deleted_at IS NULL))"
            )])
        });
        if !run_lexical {
            return Ok(Vec::new());
        }
        let rows = Task::query()
            .filter(Task::live() & pass.matches(phrase, "task"))
            .filter(parent_live)
            .filter(Task::directly_visible_to(viewer))
            .with_where(
                Task::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .order_by(db::raw!("lower(title) = lower({original})").desc())
            .order_by(lexical::order(phrase, fuzzy, 1))
            .order_by((!Task::open()).into_expr())
            .order_by(Task::updated_at.desc())
            .order_by(Task::id.desc())
            .limit(lexical_limit)
            .get()
            .await?;
        Ok::<Vec<Hit>, laravel::Error>(
            rows.into_iter()
                .filter_map(|mut task| {
                    let metadata = String::new();
                    let text = std::mem::take(&mut task.search_text);
                    let mut hit = task_to_hit(task, phrase, false);
                    hit.rank = u8::from(!text.starts_with(phrase));
                    lexical::grade(&mut hit, phrase, original, &text, &metadata, fuzzy);
                    (hit.relevance > 0).then_some(hit)
                })
                .collect(),
        )
    };

    let semantic_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        let distance = db::col("task_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedRecord> = db::table("tasks")
            .join(
                "task_embeddings",
                db::col("task_embeddings.task_id").eq(Task::id)
                    & db::col("task_embeddings.embedding_profile").eq(q.profile.as_str())
                    & db::col("task_embeddings.source_revision").eq(Task::revision),
            )
            .select((
                db::col("tasks.id").alias("id"),
                db::col("tasks.revision").alias("revision"),
                distance.clone().alias("distance"),
            ))
            .filter(Task::live())
            .filter(Task::directly_visible_to(viewer))
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(Task::updated_at.desc())
            .order_by(Task::id.desc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, Task> = Task::query()
            .filter(Task::id.is_in(&ids) & Task::live())
            .filter(Task::directly_visible_to(viewer))
            .with_where(
                Task::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .get()
            .await?
            .into_iter()
            .map(|task| (task.id, task))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id
                        .remove(&row.id)
                        .filter(|record| record.revision == row.revision)
                        .map(|task| SemanticHit {
                            hit: task_to_hit(task, phrase, true),
                            distance: row.distance,
                        })
                })
                .collect(),
        )
    };

    let (lexical, semantic) = task::join!(lexical_fut, semantic_fut);
    let mut lexical = lexical?;
    let semantic = semantic_or_empty(semantic);
    lexical.sort_by_key(|hit| std::cmp::Reverse(hit.relevance));
    Ok(ModuleCandidates {
        lexical,
        semantic,
        ..Default::default()
    })
}
