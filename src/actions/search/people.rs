use super::*;

pub(super) fn person_to_hit(person: Person, phrase: &str) -> Hit {
    let subtitle = match (person.role_title.as_deref(), person.organization.as_deref()) {
        (Some(role), Some(org)) => Some(format!("{role} · {org}")),
        (Some(role), None) => Some(role.to_owned()),
        (None, Some(org)) => Some(org.to_owned()),
        (None, None) => None,
    };

    Hit {
        kind: SearchKind::People,
        revision: person.revision,
        highlights: Vec::new(),
        related: false,
        excerpt: None,
        module: "people",
        relevance: 0,
        rank: u8::from(!person.search_text.starts_with(phrase)),
        href: format!("/people?panel={}", person.id),
        id: person.id,
        title: person.name().to_owned(),
        subtitle,
    }
}

pub(super) async fn search_people(
    user: &User,
    phrase: &str,
    original: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
    pass: lexical::Pass<'_>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(PersonPolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let fuzzy = pass.fuzzy();
    let lexical_limit = CANDIDATE_POOL_LIMIT;

    let lexical_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        let rows = Person::query()
            .filter(Person::live() & pass.matches(phrase, "person"))
            .order_by(db::raw!("lower(coalesce(display_name,full_name)) = lower({original})").desc())
            .order_by(lexical::order(phrase, fuzzy, 1))
            .order_by(Person::full_name.asc())
            .order_by(Person::id.asc())
            .limit(lexical_limit)
            .get()
            .await?;
        Ok::<Vec<Hit>, laravel::Error>(
            rows.into_iter()
                .filter_map(|mut person| {
                    let metadata = person.search_text.clone();
                    let text = std::mem::take(&mut person.search_text);
                    let mut hit = person_to_hit(person, phrase);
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
        let distance = db::col("person_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedRecord> = db::table("people")
            .join(
                "person_embeddings",
                db::col("person_embeddings.person_id").eq(Person::id)
                    & db::col("person_embeddings.embedding_profile").eq(q.profile.as_str())
                    & db::col("person_embeddings.source_revision").eq(Person::revision),
            )
            .select((
                db::col("people.id").alias("id"),
                db::col("people.revision").alias("revision"),
                distance.clone().alias("distance"),
            ))
            .filter(Person::live())
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(Person::full_name.asc())
            .order_by(Person::id.asc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, Person> = Person::query()
            .filter(Person::id.is_in(&ids) & Person::live())
            .get()
            .await?
            .into_iter()
            .map(|person| (person.id, person))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id
                        .remove(&row.id)
                        .filter(|record| record.revision == row.revision)
                        .map(|person| SemanticHit {
                            hit: person_to_hit(person, phrase),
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
