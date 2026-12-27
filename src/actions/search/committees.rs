use super::*;

pub(super) fn committee_to_hit(committee: Committee, phrase: &str, semantic_context: bool) -> Hit {
    Hit {
        kind: SearchKind::Committees,
        revision: committee.revision,
        highlights: Vec::new(),
        related: false,
        excerpt: passage(committee.description.as_deref(), phrase, semantic_context),
        module: "committees",
        relevance: 0,
        rank: u8::from(!committee.search_text.starts_with(phrase)),
        href: format!("/committees?panel={}", committee.id),
        id: committee.id,
        title: committee.name,
        subtitle: committee.ownership,
    }
}

pub(super) fn decision_to_hit(decision: CommitteeDecision, phrase: &str, semantic_context: bool) -> Hit {
    Hit {
        kind: SearchKind::Decisions,
        revision: decision.revision,
        highlights: Vec::new(),
        related: false,
        excerpt: passage(decision.rationale.as_deref(), phrase, semantic_context),
        module: "committees",
        relevance: 0,
        rank: u8::from(!decision.search_text.starts_with(phrase)),
        href: format!("/committees?view=all&panel={}", decision.committee_id),
        id: decision.id,
        title: format!("{} · {}", decision.reference_code, decision.title),
        subtitle: Some(decision.committee.name.clone()),
    }
}

pub(super) async fn search_committees(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    original: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
    pass: lexical::Pass<'_>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(CommitteePolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let fuzzy = pass.fuzzy();
    let lexical_limit = CANDIDATE_POOL_LIMIT;

    let lex_committees_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        Committee::query()
            .filter(Committee::live() & pass.matches(phrase, "committee"))
            .filter(Committee::visible_to(viewer))
            .order_by(db::raw!("lower(name) = lower({original})").desc())
            .order_by(lexical::order(phrase, fuzzy, 1))
            .order_by(Committee::sort_order.asc())
            .order_by(Committee::id.asc())
            .limit(lexical_limit)
            .get()
            .await
    };

    let lex_decisions_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        CommitteeDecision::query()
            .filter(CommitteeDecision::live() & pass.matches(phrase, "committee_decision"))
            .with_required_where(
                CommitteeDecision::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .order_by(db::raw!("split_part(search_text, chr(10), 1) = {phrase}").desc())
            .order_by(db::raw!("lower(title) = lower({original})").desc())
            .order_by(db::raw!("split_part(search_text, chr(10), 2) = {phrase}").desc())
            .order_by(lexical::order(phrase, fuzzy, 2))
            .order_by(CommitteeDecision::decision_date.desc())
            .order_by(CommitteeDecision::id.desc())
            .limit(lexical_limit)
            .get()
            .await
    };

    let sem_committees_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        let distance = db::col("committee_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedRecord> = db::table("committees")
            .join(
                "committee_embeddings",
                db::col("committee_embeddings.committee_id").eq(Committee::id)
                    & db::col("committee_embeddings.embedding_profile").eq(q.profile.as_str())
                    & db::col("committee_embeddings.source_revision").eq(Committee::revision),
            )
            .select((
                db::col("committees.id").alias("id"),
                db::col("committees.revision").alias("revision"),
                distance.clone().alias("distance"),
            ))
            .filter(Committee::live())
            .filter(Committee::visible_to(viewer))
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(Committee::sort_order.asc())
            .order_by(Committee::id.asc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, Committee> = Committee::query()
            .filter(Committee::id.is_in(&ids) & Committee::live())
            .filter(Committee::visible_to(viewer))
            .get()
            .await?
            .into_iter()
            .map(|c| (c.id, c))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id
                        .remove(&row.id)
                        .filter(|record| record.revision == row.revision)
                        .map(|c| SemanticHit {
                            hit: committee_to_hit(c, phrase, true),
                            distance: row.distance,
                        })
                })
                .collect(),
        )
    };

    let sem_decisions_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        let distance = db::col("committee_decision_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedRecord> = db::table("committee_decisions")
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
                db::col("committee_decisions.revision").alias("revision"),
                distance.clone().alias("distance"),
            ))
            .filter(CommitteeDecision::live())
            .filter(Committee::visible_to(viewer))
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(CommitteeDecision::decision_date.desc())
            .order_by(CommitteeDecision::id.desc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, CommitteeDecision> = CommitteeDecision::query()
            .filter(CommitteeDecision::id.is_in(&ids) & CommitteeDecision::live())
            .with_required_where(
                CommitteeDecision::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .get()
            .await?
            .into_iter()
            .map(|d| (d.id, d))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id
                        .remove(&row.id)
                        .filter(|record| record.revision == row.revision)
                        .map(|d| SemanticHit {
                            hit: decision_to_hit(d, phrase, true),
                            distance: row.distance,
                        })
                })
                .collect(),
        )
    };

    let (lex_committees, lex_decisions, sem_committees, sem_decisions) = task::join!(
        lex_committees_fut,
        lex_decisions_fut,
        sem_committees_fut,
        sem_decisions_fut,
    );
    let lex_committees = lex_committees?;
    let lex_decisions = lex_decisions?;
    let sem_committees = semantic_or_empty(sem_committees);
    let sem_decisions = semantic_or_empty(sem_decisions);

    let mut lexical: Vec<Hit> = lex_committees
        .into_iter()
        .filter_map(|mut c| {
            let metadata = normalize(c.ownership.as_deref().unwrap_or_default());
            let text = std::mem::take(&mut c.search_text);
            let mut hit = committee_to_hit(c, phrase, false);
            hit.rank = u8::from(!text.starts_with(phrase));
            lexical::grade(&mut hit, phrase, original, &text, &metadata, fuzzy);
            (hit.relevance > 0).then_some(hit)
        })
        .chain(lex_decisions.into_iter().filter_map(|mut d| {
            let metadata = String::new();
            let text = std::mem::take(&mut d.search_text);
            let exact_title = normalize(&d.title) == phrase;
            let original_title = d.title.to_lowercase() == original.trim().to_lowercase();
            let mut hit = decision_to_hit(d, phrase, false);
            hit.rank = u8::from(!text.starts_with(phrase));
            lexical::grade(&mut hit, phrase, original, &text, &metadata, fuzzy);
            if exact_title && hit.relevance < 12 {
                hit.relevance = if original_title { 11 } else { 10 };
            }
            (hit.relevance > 0).then_some(hit)
        }))
        .collect();
    lexical.sort_by_key(|hit| std::cmp::Reverse(hit.relevance));
    lexical.truncate(lexical_limit as usize);

    // Sort combined committee and decision semantic hits by true cosine distance ascending so a
    // strong decision match always outranks a weak committee match.
    let mut semantic = sem_committees;
    semantic.extend(sem_decisions);
    semantic.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    semantic.truncate(CANDIDATE_POOL_LIMIT as usize);

    Ok(ModuleCandidates {
        lexical,
        semantic,
        ..Default::default()
    })
}
