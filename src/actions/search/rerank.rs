use super::*;
use crate::ai::egress;
use laravel::http::client;
use serde_json::json;

pub(crate) const APPROVAL: &str = "ai.search_rerank_approval";
pub(crate) const MODEL: &str = "cohere/rerank-4-fast";
const BASE: &str = "https://openrouter.ai/api/v1";
const PROVIDER: AiProviderKind = AiProviderKind::Openrouter;
const MAX_CANDIDATES: usize = 12;
const UNIT_MICROS: u64 = 2200;
// Provisional for this model only. See SEARCH-B28 for the synthetic trial.
const MIN_SCORE: f64 = 0.60;

pub(crate) fn approval_key() -> String {
    crate::support::embeddings::sha256_hex(&ai_settings::semantic_approval_target(PROVIDER, BASE, MODEL))
}

pub(crate) async fn connection(local_only: bool) -> laravel::Result<Option<String>> {
    if local_only {
        return Ok(None);
    }
    let Some(Some(saved)) = providers::load_connection(PROVIDER).await? else {
        return Ok(None);
    };
    let Ok(endpoint) = egress::validate_endpoint(PROVIDER, saved.base_url.as_deref(), local_only) else {
        return Ok(None);
    };
    if endpoint.canonical_url != BASE || saved.verified_at.is_none() {
        return Ok(None);
    }
    Ok(saved.api_key.map(|key| key.into_inner()).filter(|key| !key.is_empty()))
}

async fn authorized(user: &User, viewer: Option<ViewerScope>) -> laravel::Result<bool> {
    let Some(current) = User::find(user.id).await? else {
        return Ok(false);
    };
    let Some(policy) = search_policy(&current).await? else {
        return Ok(false);
    };
    Ok(!policy.local_only
        && policy.rerank
        && current.live_viewer_scope().await? == viewer
        && semantic::resolve_semantic_slot(&current).await?.is_some())
}

fn candidates(groups: &[ModuleCandidates]) -> Vec<Hit> {
    let mut seen: HashSet<_> = groups
        .iter()
        .flat_map(|g| &g.lexical)
        .filter(|h| !h.related)
        .map(Hit::identity)
        .collect();
    let mut vectors: Vec<_> = groups.iter().flat_map(|g| &g.semantic).collect();
    vectors.sort_by(|a, b| a.distance.total_cmp(&b.distance).then_with(|| a.hit.id.cmp(&b.hit.id)));
    groups
        .iter()
        .flat_map(|g| &g.lexical)
        .filter(|h| h.related)
        .chain(vectors.into_iter().map(|v| &v.hit))
        .filter(|h| seen.insert(h.identity()))
        .take(MAX_CANDIDATES)
        .cloned()
        .collect()
}

#[derive(Deserialize)]
struct Score {
    index: usize,
    relevance_score: f64,
}

fn ranked(mut scores: Vec<Score>, candidates: &[Hit]) -> Option<Vec<Hit>> {
    let mut seen = HashSet::new();
    if scores.len() != candidates.len()
        || scores
            .iter()
            .any(|s| s.index >= candidates.len() || !seen.insert(s.index) || !(0.0..=1.0).contains(&s.relevance_score))
    {
        return None;
    }
    scores.sort_by(|a, b| {
        b.relevance_score
            .total_cmp(&a.relevance_score)
            .then_with(|| a.index.cmp(&b.index))
    });
    Some(
        scores
            .into_iter()
            .filter(|s| s.relevance_score >= MIN_SCORE)
            .map(|s| {
                let mut hit = candidates[s.index].clone();
                hit.related = true;
                hit.rank = 1;
                hit
            })
            .collect(),
    )
}

async fn request(key: String, phrase: &str, hits: &[Hit], run: Uuid) -> laravel::Result<Option<Vec<Hit>>> {
    let documents: Vec<_> = hits
        .iter()
        .map(|h| {
            let title = h.title.chars().take(160).collect::<String>();
            match &h.excerpt {
                Some(text) => format!("{title}\n{}", text.chars().take(220).collect::<String>()),
                None => title,
            }
        })
        .collect();
    let response = client::post(format!("{BASE}/rerank"))
        .token(key)
        .timeout(2.seconds())
        .json(
            json!({"model":MODEL,"query":phrase,"documents":documents,"top_n":hits.len(),
            "provider":{"max_price":{"request":0.0022,"prompt":0,"completion":0}}}),
        )
        .await;
    let status = response.as_ref().ok().map(|r| r.status().as_u16());
    let Some(response) = response.ok().filter(|r| r.status().is_success()) else {
        let error_code = providers::classify_status(status);
        let settlement = if matches!(status, Some(400..=499)) && status != Some(408) {
            Settlement::Failed {
                actual_micros: 0,
                input_tokens: 0,
                output_tokens: 0,
                audio_seconds: 0,
                attempts: 1,
                error_code,
            }
        } else {
            Settlement::Uncertain {
                held_micros: UNIT_MICROS,
                attempts: 1,
                error_code,
            }
        };
        budget::settle(run, settlement).await?;
        return Ok(None);
    };
    let body = response.json::<serde_json::Value>().unwrap_or_default();
    let actual_micros = body["usage"]["cost"]
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map(|cost| (cost * 1_000_000.0).ceil() as u64)
        .unwrap_or(UNIT_MICROS);
    budget::settle(
        run,
        Settlement::Completed {
            actual_micros,
            input_tokens: 0,
            output_tokens: 0,
            audio_seconds: 0,
            attempts: 1,
        },
    )
    .await?;
    Ok(serde_json::from_value(body["results"].clone())
        .ok()
        .and_then(|scores| ranked(scores, hits)))
}

pub(super) async fn run(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    groups: &[ModuleCandidates],
) -> laravel::Result<Option<Vec<Hit>>> {
    let hits = candidates(groups);
    if hits.is_empty() || !authorized(user, viewer).await? {
        return Ok(None);
    }
    let Ok(reservation) = budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: "search_cohere_rerank".into(),
        source_type: Some("search_query".into()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: PROVIDER.as_str().into(),
        model: MODEL.into(),
        destination_kind: "external".into(),
        destination_label: "openrouter.ai".into(),
        max_cost_micros: Some(UNIT_MICROS),
    })
    .await?
    else {
        return Ok(None);
    };
    let run = reservation.run_id;
    let Some(key) = connection(false).await.unwrap_or_default() else {
        budget::settle(run, Settlement::Cancelled { attempts: 0 }).await?;
        return Ok(None);
    };
    let count = hits.len();
    let hits = visibility::retain_current(user, viewer, hits).await.unwrap_or_default();
    if hits.len() != count || !authorized(user, viewer).await.unwrap_or(false) {
        budget::settle(run, Settlement::Cancelled { attempts: 0 }).await?;
        return Ok(None);
    }
    let result = request(key, phrase, &hits, run).await?;
    if !authorized(user, viewer).await? {
        return Ok(None);
    }
    Ok(result)
}
