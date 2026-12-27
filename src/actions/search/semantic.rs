use super::*;

/// Calibrated cosine-similarity floor per embedding provider/model family (#187 Stage 4).
/// Gemini models sit much higher in cosine space (unrelated text often scores ~0.55-0.60),
/// while OpenAI text-embedding-3 models sit lower (~0.20-0.30 for unrelated text).
pub fn min_similarity_for(provider: AiProviderKind, model: &str) -> f64 {
    let lower = model.to_ascii_lowercase();
    match provider {
        AiProviderKind::Gemini => 0.62,
        AiProviderKind::Openai => 0.35,
        AiProviderKind::Openrouter if lower.contains("gemini") => 0.62,
        AiProviderKind::Openrouter if lower.contains("openai/") || lower.contains("text-embedding-3") => 0.35,
        AiProviderKind::Ollama | AiProviderKind::OpenaiCompatible => 0.42,
        _ => 0.40,
    }
}

/// Stricter cosine-similarity floor for flagging likely duplicate tasks and decisions in AI planning.
pub fn duplicate_min_similarity_for(provider: AiProviderKind, model: &str) -> f64 {
    let lower = model.to_ascii_lowercase();
    match provider {
        AiProviderKind::Gemini => 0.78,
        AiProviderKind::Openai => 0.68,
        AiProviderKind::Openrouter if lower.contains("gemini") => 0.78,
        AiProviderKind::Openrouter if lower.contains("openai/") || lower.contains("text-embedding-3") => 0.68,
        AiProviderKind::Ollama | AiProviderKind::OpenaiCompatible => 0.72,
        _ => 0.72,
    }
}

pub(super) struct SearchPolicy {
    pub(super) local_only: bool,
    embedding: String,
    pub(super) rerank: bool,
    pub(super) aliases: Option<String>,
    pub(super) text: Option<String>,
}

// Consent can be revoked while a provider call is in flight. Bypass the workspace settings cache...
pub(super) async fn search_policy(user: &User) -> laravel::Result<Option<SearchPolicy>> {
    use crate::models::Setting;
    let rows = Setting::query()
        .filter(Setting::owner.eq(Setting::WORKSPACE))
        .filter(Setting::key.is_in([
            "ai.enabled",
            "ai.local_only",
            aliases::APPROVAL,
            rerank::APPROVAL,
            "ai.access",
            "ai.access_members",
            "ai.semantic_search_enabled",
            "ai.semantic_approved_destination",
            "ai.search_text_approval",
        ]))
        .get()
        .await?;
    let values: HashMap<_, _> = rows.into_iter().map(|row| (row.key, row.value)).collect();
    let text = |key: &str| values.get(key).and_then(serde_json::Value::as_str);
    let enabled = |key: &str| values.get(key).and_then(serde_json::Value::as_bool) == Some(true);
    if !user.is_active
        || !enabled("ai.enabled")
        || !enabled("ai.semantic_search_enabled")
        || !providers::allows_from(user, text("ai.access"), values.get("ai.access_members"))
    {
        return Ok(None);
    }
    Ok(text("ai.semantic_approved_destination").map(|target| SearchPolicy {
        local_only: enabled("ai.local_only"),
        embedding: target.to_owned(),
        rerank: text(rerank::APPROVAL) == Some(rerank::approval_key().as_str()),
        aliases: text(aliases::APPROVAL).map(str::to_owned),
        text: text("ai.search_text_approval").map(str::to_owned),
    }))
}

pub(super) async fn resolve_semantic_slot(user: &User) -> laravel::Result<Option<providers::ResolvedAttempt>> {
    let Some(policy) = search_policy(user).await? else {
        return Ok(None);
    };
    let conn = db::default_connection()?;
    let pg = pgvector::status_on(&conn).await?;
    if !pg.enabled || !pgvector::embedding_tables_ready_on(&conn).await? {
        return Ok(None);
    }

    let Ok(attempt) = providers::resolve_slot(AiSlot::EmbeddingPrimary, policy.local_only).await? else {
        return Ok(None);
    };

    let expected =
        ai_settings::semantic_approval_target(attempt.provider, &attempt.endpoint.canonical_url, &attempt.model);
    if policy.embedding != expected {
        return Ok(None);
    }

    Ok(Some(attempt))
}

/// AI-B16: passages from other notes go to a text model only when an administrator approved that model.
pub async fn note_passage_approval(attempt: &providers::ResolvedAttempt) -> laravel::Result<Option<String>> {
    let key = ai_settings::refinement_key(attempt);
    use crate::models::Setting;
    let approved = Setting::query()
        .filter(Setting::owner.eq(Setting::WORKSPACE) & Setting::key.eq("ai.search_text_approval"))
        .first()
        .await?;
    Ok(approved
        .filter(|row| row.value.as_str() == Some(key.as_str()))
        .map(|_| key))
}

/// Cheap live check whether semantic retrieval is currently active and permitted for `user`.
pub async fn semantic_search_available_for(user: &User) -> laravel::Result<bool> {
    Box::pin(async move { Ok(resolve_semantic_slot(user).await?.is_some()) }).await
}

/// Reserve budget (`embedding_search`), check all live governance gates (`AI-B01`, `AI-B03`, `AI-B04`,
/// `AI-B14`, `AI-B15`), and embed the search query with 24-hour caching and a 2-second timeout.
/// Silently returns `Ok(None)` when disabled, disallowed, unapproved, over budget, or timed out.
pub(super) async fn embed_search_query(user: &User, query_text: &str) -> laravel::Result<Option<QueryEmbedding>> {
    let Some(attempt) = resolve_semantic_slot(user).await? else {
        return Ok(None);
    };

    let worst_case_tokens = estimate_worst_case_tokens(query_text);
    let max_cost_micros = capabilities::embedding_cost_micros(attempt.pricing, worst_case_tokens);

    let reservation = match budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: "embedding_search".to_owned(),
        source_type: Some("search_query".to_owned()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: attempt.provider.as_str().to_owned(),
        model: attempt.model.clone(),
        destination_kind: attempt.endpoint.destination_kind().to_owned(),
        destination_label: attempt.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?
    {
        Ok(reservation) => reservation,
        Err(refusal) => {
            tracing::warn!(
                reason = refusal.code(),
                "Semantic search query refused by budget; falling back to lexical search"
            );
            return Ok(None);
        }
    };

    let approved = async {
        let current = User::find(user.id).await?.filter(|current| current.is_active);
        let Some(current) = current else {
            return Ok(false);
        };
        let live = resolve_semantic_slot(&current).await?;
        Ok::<_, laravel::Error>(live.is_some_and(|target| {
            target.provider == attempt.provider
                && target.endpoint.canonical_url == attempt.endpoint.canonical_url
                && target.model == attempt.model
        }))
    };
    if !approved.await.unwrap_or_default() {
        budget::settle(reservation.run_id, Settlement::Cancelled { attempts: 0 }).await?;
        return Ok(None);
    }
    let mut request = ai::embed(query_text)
        .provider(attempt.target)
        .model(attempt.model.as_str())
        .for_query()
        .cache_for(24.hours())
        .timeout(2.seconds());
    if capabilities::supports_dimension_truncation(attempt.provider) {
        request = request.dimensions(EMBEDDING_DIMENSIONS);
    }

    let response = match request.await {
        Ok(response) => response,
        Err(error) => {
            let reason = providers::classify_provider_error(&error);
            if reason == "timeout" {
                budget::settle(
                    reservation.run_id,
                    Settlement::Uncertain {
                        held_micros: reservation.reserved_micros,
                        attempts: 1,
                        error_code: reason,
                    },
                )
                .await?;
            } else {
                budget::settle(
                    reservation.run_id,
                    Settlement::Failed {
                        actual_micros: 0,
                        input_tokens: 0,
                        output_tokens: 0,
                        audio_seconds: 0,
                        attempts: 1,
                        error_code: reason,
                    },
                )
                .await?;
            }
            tracing::warn!(run_id = %reservation.run_id, reason, "Semantic search query failed; falling back to lexical");
            return Ok(None);
        }
    };

    let input_tokens = if response.cached {
        0
    } else {
        response.usage.input_tokens
    };
    let actual_micros = if response.cached {
        0
    } else {
        capabilities::embedding_cost_micros(attempt.pricing, input_tokens).unwrap_or(0)
    };

    if response.embedding.as_slice().len() != EMBEDDING_DIMENSIONS as usize {
        budget::settle(
            reservation.run_id,
            Settlement::Failed {
                actual_micros,
                input_tokens,
                output_tokens: 0,
                audio_seconds: 0,
                attempts: 1,
                error_code: "dimension_mismatch",
            },
        )
        .await?;
        return Ok(None);
    }

    budget::settle(
        reservation.run_id,
        Settlement::Completed {
            actual_micros,
            input_tokens,
            output_tokens: 0,
            audio_seconds: 0,
            attempts: 1,
        },
    )
    .await?;

    let Some(current) = User::find(user.id).await?.filter(|current| current.is_active) else {
        return Ok(None);
    };
    let Some(live) = resolve_semantic_slot(&current).await? else {
        return Ok(None);
    };
    if live.provider != attempt.provider
        || live.model != attempt.model
        || live.endpoint.canonical_url != attempt.endpoint.canonical_url
    {
        return Ok(None);
    }
    let profile = embedding_profile(attempt.provider, &attempt.model);
    let min_sim = min_similarity_for(attempt.provider, &attempt.model);
    let dup_min_sim = duplicate_min_similarity_for(attempt.provider, &attempt.model);
    Ok(Some(QueryEmbedding {
        vector: Vector::from(response.embedding.into_vec()),
        profile,
        max_distance: (1.0 - min_sim).clamp(0.0, 2.0),
        duplicate_max_distance: (1.0 - dup_min_sim).clamp(0.0, 2.0),
    }))
}
