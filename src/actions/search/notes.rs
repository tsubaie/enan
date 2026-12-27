use super::*;

pub(super) fn note_to_hit(note: Note, phrase: &str, semantic_context: bool) -> Hit {
    Hit {
        kind: SearchKind::Notes,
        revision: note.revision,
        highlights: Vec::new(),
        related: false,
        excerpt: passage(note.content.as_deref(), phrase, semantic_context),
        module: "notes",
        relevance: 0,
        rank: u8::from(!note.search_text.starts_with(phrase)),
        href: format!("/notes?panel={}", note.id),
        id: note.id,
        title: note.title,
        subtitle: Some(note.note_date.to_string()),
    }
}

pub(super) async fn search_notes(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    original: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
    pass: lexical::Pass<'_>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(NotePolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let fuzzy = pass.fuzzy();
    let lexical_limit = CANDIDATE_POOL_LIMIT;

    let lexical_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        let mut condition = pass.matches(phrase, "note");
        if !matches!(pass, lexical::Pass::Aliases(_)) {
            condition |= Note::participants.exists_where(Person::live() & lexical::matches(phrase, fuzzy));
        }
        let rows = Note::query()
            .filter(Note::live() & condition)
            .filter(Note::visible_to(viewer))
            .order_by(db::raw!("lower(title) = lower({original})").desc())
            .order_by(lexical::order(phrase, fuzzy, 1))
            .order_by(Note::note_date.desc())
            .order_by(Note::id.desc())
            .limit(lexical_limit)
            .get()
            .await?;
        Ok::<Vec<Hit>, laravel::Error>(
            rows.into_iter()
                .filter_map(|mut note| {
                    let metadata = normalize(&note.tags.join(" "));
                    let text = std::mem::take(&mut note.search_text);
                    let mut hit = note_to_hit(note, phrase, false);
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
        // Existing notes remain searchable until the new paragraphs replace their chunks atomically.
        let notes_profile = crate::support::embeddings::note_profile(&q.profile);
        let profiles = [q.profile.as_str(), notes_profile.as_str()];
        let distance = db::col("note_chunks.embedding").cosine_distance(&q.vector);
        let min_distance = distance.clone().min();
        let ranked: Vec<RankedRecord> = db::table("notes")
            .join(
                "note_chunks",
                db::col("note_chunks.note_id").eq(Note::id) & db::col("note_chunks.embedding_profile").is_in(profiles),
            )
            .select((
                db::col("notes.id").alias("id"),
                db::col("notes.revision").alias("revision"),
                min_distance.clone().alias("distance"),
            ))
            .filter(Note::live())
            .filter(Note::visible_to(viewer))
            .filter(db::raw!(
                "NOT EXISTS (SELECT 1 FROM embedding_dirty_records WHERE entity_type = 'note' AND entity_id = notes.id)"
            ))
            .filter(distance.le(q.max_distance))
            .group_by([Note::id])
            .order_by(min_distance)
            .order_by(Note::id.desc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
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

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id
                        .remove(&row.id)
                        .filter(|record| record.revision == row.revision)
                        .map(|mut note| {
                            if let (Some(span), Some(content)) = (nearest.get(&row.id), note.content.as_deref()) {
                                note.content = Some(
                                    content
                                        .chars()
                                        .skip(span.char_start as usize)
                                        .take(span.char_end.saturating_sub(span.char_start) as usize)
                                        .collect(),
                                );
                            }
                            SemanticHit {
                                hit: note_to_hit(note, phrase, true),
                                distance: row.distance,
                            }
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
