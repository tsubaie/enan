use super::*;

pub(super) fn kpi_to_hit(kpi: Kpi, phrase: &str, semantic_context: bool) -> Hit {
    Hit {
        kind: SearchKind::Kpis,
        revision: kpi.revision,
        highlights: Vec::new(),
        related: false,
        excerpt: passage(kpi.notes.as_deref(), phrase, semantic_context),
        module: "kpis",
        relevance: 0,
        rank: u8::from(!kpi.search_text.starts_with(phrase)),
        href: format!("/kpis?panel={}", kpi.id),
        id: kpi.id,
        title: kpi.name,
        subtitle: kpi.category,
    }
}

pub(super) async fn search_kpis(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    original: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
    pass: lexical::Pass<'_>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(KpiPolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let fuzzy = pass.fuzzy();
    let lexical_limit = CANDIDATE_POOL_LIMIT;

    let lexical_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        let rows = Kpi::query()
            .filter(Kpi::live() & pass.matches(phrase, "kpi"))
            .filter(Kpi::visible_to(viewer))
            .order_by(db::raw!("lower(name) = lower({original})").desc())
            .order_by(lexical::order(phrase, fuzzy, 1))
            .order_by(Kpi::sort_order.asc())
            .order_by(Kpi::id.asc())
            .limit(lexical_limit)
            .get()
            .await?;
        Ok::<Vec<Hit>, laravel::Error>(
            rows.into_iter()
                .filter_map(|mut kpi| {
                    let metadata = normalize(kpi.category.as_deref().unwrap_or_default());
                    let text = std::mem::take(&mut kpi.search_text);
                    let mut hit = kpi_to_hit(kpi, phrase, false);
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
        let distance = db::col("kpi_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedRecord> = db::table("kpis")
            .join(
                "kpi_embeddings",
                db::col("kpi_embeddings.kpi_id").eq(Kpi::id)
                    & db::col("kpi_embeddings.embedding_profile").eq(q.profile.as_str())
                    & db::col("kpi_embeddings.source_revision").eq(Kpi::revision),
            )
            .select((
                db::col("kpis.id").alias("id"),
                db::col("kpis.revision").alias("revision"),
                distance.clone().alias("distance"),
            ))
            .filter(Kpi::live())
            .filter(Kpi::visible_to(viewer))
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(Kpi::sort_order.asc())
            .order_by(Kpi::id.asc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, Kpi> = Kpi::query()
            .filter(Kpi::id.is_in(&ids) & Kpi::live())
            .filter(Kpi::visible_to(viewer))
            .get()
            .await?
            .into_iter()
            .map(|kpi| (kpi.id, kpi))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id
                        .remove(&row.id)
                        .filter(|record| record.revision == row.revision)
                        .map(|kpi| SemanticHit {
                            hit: kpi_to_hit(kpi, phrase, true),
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
