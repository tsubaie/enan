use std::str::FromStr;

use laravel::db;
use laravel::model::{Relation, create, update};
use laravel::str::Uuid;
use laravel::task;
use laravel::time::{Dates, Timestamp, ToSpan};
use serde::Serialize;
use serde_json::json;

use crate::actions::search::{aliases, rerank};
use crate::actions::{audit, notifications, settings};
use crate::ai::budget::{self, MonthlyUsageSummary};
use crate::ai::capabilities::{self, ModelCapabilities, ModelPricing, QUALIFIED_MODELS, RECOMMENDED};
use crate::ai::egress;
use crate::ai::model_list::{self, ListedModel};
use crate::ai::providers::{self, ConnectionTestOutcome};
use crate::config::ai::AiDeployment;
use crate::models::{
    AiConnection, AiModality, AiProviderKind, AiSettings, AiSlot, AuditEntry, Committee, CommitteeDecision, Kpi, Note,
    Notification, NotificationKind, NotificationSubject, Person, Task, User,
};
use crate::support::pgvector;

/// AI-B02: one connected provider. Never carries the API key, only whether the saved one is readable.
#[derive(Debug, Clone, Serialize)]
pub struct ConnectionStatus {
    pub provider: AiProviderKind,
    pub credentials_unreadable: bool,
    pub endpoint_blocked_reason: Option<String>,
    pub destination_label: Option<String>,
    pub base_url: Option<String>,
    pub is_local: bool,
}

/// The model chosen for one job, as `/admin/ai` shows it.
#[derive(Debug, Clone, Serialize)]
pub struct SlotStatus {
    pub slot: AiSlot,
    pub modality: AiModality,
    pub configured: bool,
    pub credentials_unreadable: bool,
    pub endpoint_blocked_reason: Option<String>,
    pub provider: Option<AiProviderKind>,
    pub model: Option<String>,
    pub destination_label: Option<String>,
    pub is_local: bool,
    pub capabilities: Option<ModelCapabilities>,
    pub pricing: Option<ModelPricing>,
    pub estimated_price: bool,
    pub last_tested_at: Option<Timestamp>,
    pub last_test_ok: Option<bool>,
    pub last_test_error: Option<String>,
    pub updated_at: Option<Timestamp>,
}

/// AI-B03: visible summary of where audio, text, and workspace context are sent.
#[derive(Debug, Clone, Serialize)]
pub struct DestinationEntry {
    pub configured: bool,
    pub blocked_by_local_only: bool,
    pub unusable_reason: Option<String>,
    pub provider: Option<AiProviderKind>,
    pub model: Option<String>,
    pub destination_kind: Option<&'static str>,
    pub destination_label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DestinationsSummary {
    pub local_only: bool,
    pub failover_enabled: bool,
    pub text: DestinationEntry,
    pub speech: DestinationEntry,
    pub embedding: DestinationEntry,
}

#[derive(Debug, Clone, Serialize)]
pub struct EligibleModuleCount {
    pub module: &'static str,
    pub count: u64,
}

/// AI-B15: admin consent, egress summary, eligibility counts, and controls for semantic search & indexing.
#[derive(Debug, Clone, Serialize)]
pub struct SemanticSearchOverview {
    pub refinement_target: Option<String>,
    pub refinement_enabled: bool,
    pub rerank_target: Option<String>,
    pub rerank_enabled: bool,
    pub aliases_enabled: bool,
    pub aliases_indexed: u64,
    pub pgvector_enabled: bool,
    pub enabled: bool,
    pub paused: bool,
    pub needs_reapproval: bool,
    pub eligible_modules: Vec<EligibleModuleCount>,
    pub total_eligible_records: u64,
    pub indexed_records: u64,
    pub indexing_in_progress: bool,
    pub estimated_backfill_micros: Option<u64>,
    pub estimated_price: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticSearchAction {
    ApproveAndEnable,
    Disable,
    Pause,
    Resume,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiOverview {
    pub connections: Vec<ConnectionStatus>,
    pub slots: Vec<SlotStatus>,
    pub destinations: DestinationsSummary,
    pub semantic_search: SemanticSearchOverview,
    pub usage: MonthlyUsageSummary,
    pub catalog: Vec<CatalogModel>,
    pub allow_private: bool,
    pub approved_local_endpoints: Vec<String>,
    /// Active members who are not administrators: who `selected` access can name.
    pub members: Vec<AccessMember>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessMember {
    pub id: Uuid,
    pub name: String,
}

/// AI-B11: one model an administrator can choose.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogModel {
    pub provider: AiProviderKind,
    pub modality: AiModality,
    pub model: String,
    pub label: String,
    pub retires_on: Option<String>,
    pub capabilities: ModelCapabilities,
    pub pricing: ModelPricing,
    pub estimated_price: bool,
    pub recommended: bool,
}

/// Member-facing AI status returned by `/ai/status` only when `ai.enabled = true` (AI-B01, AI-B03).
#[derive(Debug, Clone, Serialize)]
pub struct MemberAiStatus {
    pub enabled: bool,
    pub destinations: DestinationsSummary,
}

pub struct ConnectInput {
    pub provider: AiProviderKind,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    Endpoint(&'static str),
    ApiKeyRequired,
    /// The provider did not accept the connection; a safe code says how.
    Refused(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChooseError {
    UnsupportedModality,
    NotConnected,
    Endpoint(&'static str),
}

/// AI-B01: whether in-app AI is enabled for members. Off by default.
pub async fn enabled() -> laravel::Result<bool> {
    Ok(settings::get("ai.enabled").await?.as_bool().unwrap_or(false))
}

/// Complete admin overview for `/admin/ai`.
pub async fn overview() -> laravel::Result<AiOverview> {
    let policy = providers::live_policy().await?;
    let loaded_connections = providers::load_all_connections().await?;
    let loaded_slots = AiSettings::query().get().await?;
    let connections = build_connections(&loaded_connections);
    // Populate provider model lists before reading slot prices so OpenRouter models never show
    // estimated pricing on a cold cache.
    let catalog = catalog_for(&loaded_connections, &connections, policy.local_only).await?;

    let mut slots = Vec::with_capacity(AiSlot::ALL.len());
    for slot in AiSlot::ALL {
        let saved = loaded_slots.iter().find(|row| row.slot == slot.as_str());
        slots.push(slot_status_from(slot, saved, &loaded_connections).await?);
    }

    let text_dest = destination_for(&slots, AiSlot::TextPrimary, policy.local_only);
    let speech_dest = destination_for(&slots, AiSlot::SpeechPrimary, policy.local_only);
    let embedding_dest = destination_for(&slots, AiSlot::EmbeddingPrimary, policy.local_only);
    let semantic_search = semantic_search_overview(&slots, &loaded_connections).await?;
    let usage = budget::monthly_summary().await?;
    let config = laravel::config();
    let deployment = config.section::<AiDeployment>();

    Ok(AiOverview {
        connections,
        members: User::query()
            .filter(User::is_active.eq(true))
            .order_by(User::name.asc())
            .get()
            .await?
            .into_iter()
            .filter(|user| !user.is_admin())
            .map(|user| AccessMember {
                id: user.id,
                name: user.name,
            })
            .collect(),
        slots,
        destinations: DestinationsSummary {
            local_only: policy.local_only,
            failover_enabled: policy.failover_enabled,
            text: text_dest,
            speech: speech_dest,
            embedding: embedding_dest,
        },
        semantic_search,
        usage,
        catalog,
        allow_private: deployment.allow_private,
        approved_local_endpoints: deployment.approved_local_endpoints(),
    })
}

/// A provider's own list replaces the built-in models; the built-in entries still supply verified
/// prices and capabilities, and stand in while a provider cannot be listed.
async fn catalog_for(
    loaded_connections: &[(AiProviderKind, Option<AiConnection>)],
    connections: &[ConnectionStatus],
    local_only: bool,
) -> laravel::Result<Vec<CatalogModel>> {
    let lists = model_list::for_loaded_connections(loaded_connections, local_only).await?;
    let is_local_of = |provider: AiProviderKind| {
        connections
            .iter()
            .find(|each| each.provider == provider)
            .is_some_and(|each| each.is_local)
    };

    let suggested = RECOMMENDED
        .iter()
        .map(|entry| (entry.provider, entry.modality, entry.model, entry.label));
    let verified = QUALIFIED_MODELS
        .iter()
        .filter(|entry| capabilities::recommendation(entry.provider, entry.modality, entry.model).is_none())
        .map(|entry| (entry.provider, entry.modality, entry.model, entry.label));
    let mut catalog: Vec<CatalogModel> = suggested
        .chain(verified)
        .filter(|(provider, modality, ..)| {
            connections.iter().any(|each| each.provider == *provider)
                && !lists.iter().any(|(listed, models)| {
                    listed == provider && models.iter().any(|model| model.modality == *modality)
                })
        })
        .map(|(provider, modality, model, label)| {
            let listed = ListedModel {
                modality,
                model: model.to_owned(),
                label: label.to_owned(),
                retires_on: None,
                pricing: None,
            };
            choice(provider, listed, is_local_of(provider))
        })
        .collect();

    for (provider, models) in &lists {
        let local = is_local_of(*provider);
        catalog.extend(models.iter().cloned().map(|listed| choice(*provider, listed, local)));
    }
    catalog.sort_by_key(|entry| {
        capabilities::recommendation(entry.provider, entry.modality, &entry.model)
            .map_or(usize::MAX, |(position, _)| position)
    });

    Ok(catalog)
}

fn choice(provider: AiProviderKind, listed: ListedModel, is_local: bool) -> CatalogModel {
    let verified = capabilities::find_qualified(provider, listed.modality, &listed.model);
    let suggested = capabilities::recommendation(provider, listed.modality, &listed.model).map(|(_, entry)| entry);
    let price = capabilities::known_pricing(provider, listed.modality, &listed.model, is_local).or(listed.pricing);
    let label = verified
        .map(|entry| entry.label)
        .or(suggested.map(|entry| entry.label))
        .map_or(listed.label, str::to_owned);

    CatalogModel {
        provider,
        modality: listed.modality,
        capabilities: capabilities::capabilities_for(provider, listed.modality, &listed.model),
        estimated_price: price.is_none(),
        pricing: price.unwrap_or_else(|| capabilities::estimated_pricing(listed.modality)),
        recommended: suggested.is_some(),
        label,
        model: listed.model,
        retires_on: listed.retires_on,
    }
}

pub async fn member_status() -> laravel::Result<MemberAiStatus> {
    let policy = providers::live_policy().await?;
    let loaded_connections = providers::load_all_connections().await?;
    let loaded_slots = AiSettings::query()
        .filter(AiSettings::slot.is_in([
            AiSlot::TextPrimary.as_str(),
            AiSlot::SpeechPrimary.as_str(),
            AiSlot::EmbeddingPrimary.as_str(),
        ]))
        .get()
        .await?;
    let mut slots = Vec::with_capacity(3);
    for slot in [AiSlot::TextPrimary, AiSlot::SpeechPrimary, AiSlot::EmbeddingPrimary] {
        let saved = loaded_slots.iter().find(|row| row.slot == slot.as_str());
        slots.push(slot_status_from(slot, saved, &loaded_connections).await?);
    }

    Ok(MemberAiStatus {
        enabled: policy.enabled,
        destinations: DestinationsSummary {
            local_only: policy.local_only,
            failover_enabled: policy.failover_enabled,
            text: destination_for(&slots, AiSlot::TextPrimary, policy.local_only),
            speech: destination_for(&slots, AiSlot::SpeechPrimary, policy.local_only),
            embedding: destination_for(&slots, AiSlot::EmbeddingPrimary, policy.local_only),
        },
    })
}

async fn semantic_search_overview(
    slots: &[SlotStatus],
    loaded_connections: &[(AiProviderKind, Option<AiConnection>)],
) -> laravel::Result<SemanticSearchOverview> {
    let pg = pgvector::status_on(&db::default_connection()?).await?;
    let enabled = settings::get("ai.semantic_search_enabled")
        .await?
        .as_bool()
        .unwrap_or(false);
    let paused = settings::get("ai.semantic_indexing_paused")
        .await?
        .as_bool()
        .unwrap_or(false);
    let approved_destination = settings::get("ai.semantic_approved_destination")
        .await?
        .as_str()
        .map(str::to_owned);

    let (tasks, notes, people, committees, decisions, kpis) = task::try_join!(
        Task::query().filter(Task::live()).count(),
        Note::query().filter(Note::live()).count(),
        Person::query().filter(Person::live()).count(),
        Committee::query().filter(Committee::live()).count(),
        CommitteeDecision::query()
            .filter(CommitteeDecision::live() & CommitteeDecision::committee.exists_where(Committee::live()))
            .count(),
        Kpi::query().filter(Kpi::live()).count(),
    )?;

    let eligible_modules = vec![
        EligibleModuleCount {
            module: "tasks",
            count: tasks,
        },
        EligibleModuleCount {
            module: "notes",
            count: notes,
        },
        EligibleModuleCount {
            module: "people",
            count: people,
        },
        EligibleModuleCount {
            module: "committees",
            count: committees,
        },
        EligibleModuleCount {
            module: "committee_decisions",
            count: decisions,
        },
        EligibleModuleCount {
            module: "kpis",
            count: kpis,
        },
    ];
    let total_eligible_records = tasks + notes + people + committees + decisions + kpis;

    // Conservative per-record token budget for initial backfill estimate (notes include chunks).
    let estimated_tokens = tasks
        .saturating_mul(250)
        .saturating_add(notes.saturating_mul(900))
        .saturating_add(people.saturating_mul(150))
        .saturating_add(committees.saturating_mul(250))
        .saturating_add(decisions.saturating_mul(250))
        .saturating_add(kpis.saturating_mul(250));

    let embedding_slot = slots.iter().find(|entry| entry.slot == AiSlot::EmbeddingPrimary);
    let current_target = embedding_slot.and_then(|slot| {
        let provider = slot.provider?;
        let model = slot.model.as_deref()?;
        loaded_connections
            .iter()
            .find(|(kind, _)| *kind == provider)
            .and_then(|(_, saved)| saved.as_ref())
            .and_then(|conn| egress::validate_endpoint(provider, conn.base_url.as_deref(), false).ok())
            .map(|endpoint| semantic_approval_target(provider, &endpoint.canonical_url, model))
    });
    let needs_reapproval = enabled && current_target.as_deref() != approved_destination.as_deref();
    let estimated_backfill_micros = embedding_slot
        .and_then(|slot| slot.pricing)
        .and_then(|pricing| capabilities::embedding_cost_micros(pricing, estimated_tokens));

    let active_profile = embedding_slot.and_then(|slot| {
        let provider = slot.provider?;
        let model = slot.model.as_deref()?;
        Some(crate::support::embeddings::embedding_profile(provider, model))
    });
    let indexed_records = match (pg.enabled, active_profile.as_deref()) {
        (true, Some(profile)) => crate::actions::embeddings::count_indexed_records(profile)
            .await?
            .min(total_eligible_records),
        _ => 0,
    };
    let ai_enabled = settings::get("ai.enabled").await?.as_bool().unwrap_or(false);
    let local_only = settings::get("ai.local_only").await?.as_bool().unwrap_or(false);
    let blocked_by_local_only = embedding_slot.is_some_and(|slot| local_only && !slot.is_local);
    let indexing_in_progress = pg.enabled
        && ai_enabled
        && enabled
        && !paused
        && !needs_reapproval
        && !blocked_by_local_only
        && active_profile.is_some()
        && crate::actions::embeddings::has_in_flight_work().await?;

    let refinement_target = if enabled {
        let policy = providers::live_policy().await?;
        providers::resolve_slot(AiSlot::TextPrimary, policy.local_only)
            .await?
            .ok()
            .map(|attempt| refinement_key(&attempt))
    } else {
        None
    };
    let approval = settings::get("ai.search_text_approval").await?;
    let refinement_enabled = refinement_target.is_some() && approval.as_str() == refinement_target.as_deref();
    let aliases_enabled =
        refinement_target.is_some() && settings::get(aliases::APPROVAL).await?.as_str() == refinement_target.as_deref();
    let aliases_indexed = if aliases_enabled {
        let profile = aliases::profile(refinement_target.as_deref().unwrap_or_default());
        db::query!(
            "SELECT count(*) FROM search_aliases a
             JOIN search_alias_sources s USING(entity_type,entity_id,source_revision)
             WHERE a.profile={profile} AND a.failures=0"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or_default() as u64
    } else {
        0
    };
    let rerank_target = if enabled && !needs_reapproval && rerank::connection(local_only).await?.is_some() {
        Some(rerank::approval_key())
    } else {
        None
    };
    let rerank_enabled = settings::get(rerank::APPROVAL).await?.as_str() == Some(rerank::approval_key().as_str());
    Ok(SemanticSearchOverview {
        rerank_target,
        rerank_enabled,
        aliases_enabled,
        aliases_indexed,
        refinement_target,
        refinement_enabled,
        pgvector_enabled: pg.enabled,
        enabled,
        paused,
        needs_reapproval,
        eligible_modules,
        total_eligible_records,
        indexed_records,
        indexing_in_progress,
        estimated_backfill_micros,
        estimated_price: embedding_slot.is_some_and(|slot| slot.estimated_price),
    })
}

fn build_connections(loaded: &[(AiProviderKind, Option<AiConnection>)]) -> Vec<ConnectionStatus> {
    loaded
        .iter()
        .map(|(provider, saved)| {
            // Unreadable after APP_KEY rotation: the page stays open so an admin can reconnect or remove it.
            let Some(saved) = saved else {
                return ConnectionStatus {
                    provider: *provider,
                    credentials_unreadable: true,
                    endpoint_blocked_reason: None,
                    destination_label: None,
                    base_url: None,
                    is_local: false,
                };
            };
            let (endpoint, blocked) = match egress::validate_endpoint(*provider, saved.base_url.as_deref(), false) {
                Ok(endpoint) => (Some(endpoint), None),
                Err(error) => (None, Some(error.code().to_owned())),
            };

            ConnectionStatus {
                provider: *provider,
                credentials_unreadable: false,
                endpoint_blocked_reason: blocked,
                destination_label: endpoint.as_ref().map(|endpoint| endpoint.destination_label.clone()),
                base_url: saved.base_url.clone(),
                is_local: endpoint.map_or(saved.is_local, |endpoint| endpoint.is_local),
            }
        })
        .collect()
}

async fn slot_status_from(
    slot: AiSlot,
    saved: Option<&AiSettings>,
    loaded_connections: &[(AiProviderKind, Option<AiConnection>)],
) -> laravel::Result<SlotStatus> {
    let mut status = SlotStatus {
        slot,
        modality: slot.modality(),
        configured: false,
        credentials_unreadable: false,
        endpoint_blocked_reason: None,
        provider: None,
        model: None,
        destination_label: None,
        is_local: false,
        capabilities: None,
        pricing: None,
        estimated_price: false,
        last_tested_at: None,
        last_test_ok: None,
        last_test_error: None,
        updated_at: None,
    };
    let Some(saved) = saved else {
        return Ok(status);
    };

    let provider = AiProviderKind::from_str(&saved.provider).ok();
    status.configured = true;
    status.provider = provider;
    status.model = Some(saved.model.clone());
    status.last_tested_at = saved.last_tested_at;
    status.last_test_ok = saved.last_test_ok;
    status.last_test_error = saved.last_test_error.clone();
    status.updated_at = Some(saved.updated_at);

    let Some(provider) = provider else {
        status.endpoint_blocked_reason = Some("not_configured".to_owned());
        return Ok(status);
    };
    status.capabilities = Some(capabilities::capabilities_for(provider, slot.modality(), &saved.model));

    let connection = match loaded_connections.iter().find(|(kind, _)| *kind == provider) {
        Some((_, Some(connection))) => connection,
        Some((_, None)) => {
            status.credentials_unreadable = true;
            return Ok(status);
        }
        None => {
            status.endpoint_blocked_reason = Some("not_configured".to_owned());
            return Ok(status);
        }
    };

    match egress::validate_endpoint(provider, connection.base_url.as_deref(), false) {
        Ok(endpoint) => {
            // `overview()` already warmed the cache via `catalog_for()`; never trigger a duplicate
            // upstream fetch here (or any upstream fetch during `member_status()`).
            let (pricing, estimated) =
                model_list::price(provider, slot.modality(), &saved.model, &endpoint, None).await?;
            status.pricing = Some(pricing);
            status.estimated_price = estimated;
            status.is_local = endpoint.is_local;
            status.destination_label = Some(endpoint.destination_label);
        }
        Err(error) => status.endpoint_blocked_reason = Some(error.code().to_owned()),
    }

    Ok(status)
}

fn destination_for(slots: &[SlotStatus], slot: AiSlot, local_only: bool) -> DestinationEntry {
    let Some(status) = slots.iter().find(|entry| entry.slot == slot && entry.configured) else {
        return DestinationEntry {
            configured: false,
            blocked_by_local_only: false,
            unusable_reason: None,
            provider: None,
            model: None,
            destination_kind: None,
            destination_label: None,
        };
    };

    if status.credentials_unreadable {
        return DestinationEntry {
            configured: true,
            blocked_by_local_only: false,
            unusable_reason: Some("credentials".to_owned()),
            provider: None,
            model: None,
            destination_kind: None,
            destination_label: None,
        };
    }

    if let Some(reason) = &status.endpoint_blocked_reason {
        return DestinationEntry {
            configured: true,
            blocked_by_local_only: false,
            unusable_reason: Some(reason.clone()),
            provider: status.provider,
            model: status.model.clone(),
            destination_kind: None,
            destination_label: None,
        };
    }

    let blocked = local_only && !status.is_local;

    DestinationEntry {
        configured: true,
        blocked_by_local_only: blocked,
        unusable_reason: None,
        provider: status.provider,
        model: status.model.clone(),
        destination_kind: Some(if status.is_local { "local" } else { "external" }),
        destination_label: status.destination_label.clone(),
    }
}

/// AI-B02: connect a provider, or replace its key or endpoint. The provider is asked first, and nothing
/// is saved unless it accepts.
///
/// - Keys are stored encrypted in `ai_providers` only, never read from `.env`.
/// - A blank key keeps the saved one only for the same canonical endpoint, so a secret is never sent
///   to a replacement destination.
pub async fn connect(actor: &User, input: ConnectInput) -> laravel::Result<Result<(), ConnectError>> {
    let policy = providers::live_policy().await?;
    let custom_url = input
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let validated = match egress::validate_endpoint(input.provider, custom_url, policy.local_only) {
        Ok(endpoint) => endpoint,
        Err(error) => return Ok(Err(ConnectError::Endpoint(error.code()))),
    };
    let stored_base_url = custom_url.map(|_| validated.canonical_url.clone());

    let previous = providers::load_connection(input.provider).await?;
    let replaces_unreadable = matches!(previous, Some(None));
    let previous = previous.flatten();
    let same_endpoint = previous.as_ref().is_some_and(|saved| {
        egress::validate_endpoint(input.provider, saved.base_url.as_deref(), false)
            .is_ok_and(|endpoint| endpoint.canonical_url == validated.canonical_url)
    });
    let kept = previous
        .as_ref()
        .filter(|_| same_endpoint)
        .and_then(|saved| saved.api_key.clone())
        .map(|sealed| sealed.into_inner());
    let key = input
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or(kept);

    if input.provider.requires_api_key() && key.is_none() {
        return Ok(Err(ConnectError::ApiKeyRequired));
    }
    if let Err(code) = model_list::verify(input.provider, &validated, key.as_deref().unwrap_or_default()).await {
        return Ok(Err(ConnectError::Refused(code)));
    }

    model_list::forget(input.provider, &validated).await?;
    let name = input.provider.as_str();

    db::transaction(async |_| {
        if input.provider == AiProviderKind::Openrouter && !same_endpoint {
            settings::write_quiet(Some(actor), rerank::APPROVAL, &json!(null)).await?;
        }
        if replaces_unreadable {
            AiConnection::query()
                .filter(AiConnection::provider.eq(name))
                .delete()
                .await?;
        }

        match previous {
            Some(mut saved) => {
                update!(saved {
                    base_url: stored_base_url.clone(),
                    api_key: key,
                    is_local: validated.is_local,
                    verified_at: Some(laravel::now()),
                })
                .await?;
            }
            None => {
                create!(AiConnection {
                    provider: name,
                    base_url: stored_base_url.clone(),
                    api_key: key,
                    is_local: validated.is_local,
                    verified_at: Some(laravel::now()),
                })
                .await?;
            }
        }

        // A test result belongs to the key and endpoint it was run with.
        for mut slot in AiSettings::query().filter(AiSettings::provider.eq(name)).get().await? {
            update!(slot {
                is_local: validated.is_local,
                last_tested_at: None::<Timestamp>,
                last_test_ok: None::<bool>,
                last_test_error: None::<String>,
            })
            .await?;
        }

        // Audited strictly without the API key (AI-B10).
        audit::record_change(
            Some(actor),
            "ai_settings.added",
            AuditEntry::WORKSPACE,
            json!({ "provider": name, "destination": validated.destination_label, "is_local": validated.is_local }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Forget a provider's key, and the models chosen from it.
pub async fn disconnect(actor: &User, provider: AiProviderKind) -> laravel::Result<()> {
    let name = provider.as_str();

    db::transaction(async |_| {
        if provider == AiProviderKind::Openrouter {
            settings::write_quiet(Some(actor), rerank::APPROVAL, &json!(null)).await?;
        }
        let removed_slots = AiSettings::query().filter(AiSettings::provider.eq(name)).get().await?;
        let removes_embedding = removed_slots
            .iter()
            .any(|slot| slot.slot == AiSlot::EmbeddingPrimary.as_str());
        if removed_slots
            .iter()
            .any(|slot| slot.slot == AiSlot::TextPrimary.as_str())
        {
            revoke_search_text(actor).await?;
        }
        for slot in removed_slots {
            notifications::clear(&[NotificationKind::AiModelRetiring], slot.id).await?;
        }
        AiSettings::query()
            .filter(AiSettings::provider.eq(name))
            .delete()
            .await?;
        AiConnection::query()
            .filter(AiConnection::provider.eq(name))
            .delete()
            .await?;
        follow_backups(actor).await?;
        if removes_embedding {
            disable_semantic_search_in_tx(actor).await?;
        }

        audit::record_change(
            Some(actor),
            "ai_settings.removed",
            AuditEntry::WORKSPACE,
            json!({ "provider": name }),
        )
        .await
    })
    .await
}

/// AI-B02, AI-B03: choose a connected provider's model for one job. Choosing a backup is the opt-in
/// to failover.
pub async fn choose_model(
    actor: &User,
    slot: AiSlot,
    provider: AiProviderKind,
    model: &str,
) -> laravel::Result<Result<(), ChooseError>> {
    if !provider.supports_modality(slot.modality()) {
        return Ok(Err(ChooseError::UnsupportedModality));
    }
    let Some(Some(connection)) = providers::load_connection(provider).await? else {
        return Ok(Err(ChooseError::NotConnected));
    };
    let policy = providers::live_policy().await?;
    let validated = match egress::validate_endpoint(provider, connection.base_url.as_deref(), policy.local_only) {
        Ok(endpoint) => endpoint,
        Err(error) => return Ok(Err(ChooseError::Endpoint(error.code()))),
    };

    let model = model.trim().to_owned();
    let slot_name = slot.as_str();

    db::transaction(async |_| {
        match providers::load_slot(slot).await? {
            Some(mut saved) => {
                if saved.provider != provider.as_str() || saved.model != model {
                    if slot == AiSlot::TextPrimary {
                        revoke_search_text(actor).await?;
                    }
                    Notification::query()
                        .filter(
                            Notification::kind.eq(NotificationKind::AiModelRetiring)
                                & Notification::subject_id.eq(saved.id),
                        )
                        .delete()
                        .await?;
                }

                update!(saved {
                    provider: provider.as_str(),
                    model: &model,
                    is_local: validated.is_local,
                    last_tested_at: None::<Timestamp>,
                    last_test_ok: None::<bool>,
                    last_test_error: None::<String>,
                })
                .await?;
            }
            None => {
                create!(AiSettings {
                    slot: slot_name,
                    provider: provider.as_str(),
                    model: &model,
                    is_local: validated.is_local,
                    last_tested_at: None::<Timestamp>,
                    last_test_ok: None::<bool>,
                    last_test_error: None::<String>,
                })
                .await?;
            }
        }
        if slot.is_fallback() {
            follow_backups(actor).await?;
        }

        audit::record_change(
            Some(actor),
            "ai_settings.saved",
            AuditEntry::WORKSPACE,
            json!({
                "slot": slot_name,
                "provider": provider.as_str(),
                "model": model,
                "destination": validated.destination_label,
                "is_local": validated.is_local,
            }),
        )
        .await?;

        Ok(Ok(()))
    })
    .await
}

/// Failover is on exactly while a backup model is chosen.
async fn follow_backups(actor: &User) -> laravel::Result<()> {
    let chosen = AiSettings::query()
        .filter(AiSettings::slot.is_in([AiSlot::TextFallback.as_str(), AiSlot::SpeechFallback.as_str()]))
        .exists()
        .await?;
    settings::update(actor, "ai.failover_enabled", &json!(chosen))
        .await?
        .ok();

    Ok(())
}

/// How far ahead of a shutdown administrators are told, and how often they are told again.
const WARN_DAYS: i64 = 60;
const REPEAT_DAYS: i64 = 14;

/// AI-B12: a line for each active administrator about each selected model that its provider retires
/// soon or no longer lists. A provider that cannot be listed says nothing.
pub async fn warn_retiring_models() -> laravel::Result<()> {
    if !enabled().await? {
        return Ok(());
    }

    let lists = model_list::for_connections().await?;
    let horizon = laravel::now().plus(WARN_DAYS.days()).in_tz("UTC")?.date().to_string();

    for slot in AiSlot::ALL {
        let Some(saved) = providers::load_slot(slot).await? else {
            continue;
        };
        let Some((provider, models)) = lists.iter().find(|(provider, _)| provider.as_str() == saved.provider) else {
            continue;
        };
        // A self-hosted server's list is not the whole of what it serves.
        if !provider.requires_api_key() {
            continue;
        }
        let listed = models
            .iter()
            .find(|entry| entry.modality == slot.modality() && entry.model == saved.model);
        let retiring = listed.is_none_or(|entry| entry.retires_on.as_ref().is_some_and(|date| *date <= horizon));

        if retiring {
            tell_administrators(saved.id).await?;
        }
    }

    Ok(())
}

async fn tell_administrators(slot_id: Uuid) -> laravel::Result<()> {
    let told: Vec<Uuid> = Notification::query()
        .filter(
            Notification::kind.eq(NotificationKind::AiModelRetiring)
                & Notification::subject_id.eq(slot_id)
                & Notification::created_at.gt(laravel::now().minus(REPEAT_DAYS.days())),
        )
        .pluck(Notification::user_id)
        .await?;
    let admins: Vec<Uuid> = User::query().filter(User::active_admins()).pluck(User::id).await?;
    let untold: Vec<Uuid> = admins.into_iter().filter(|id| !told.contains(id)).collect();

    notifications::emit_to_users(
        None,
        NotificationKind::AiModelRetiring,
        (NotificationSubject::AiSlot, slot_id),
        &untold,
    )
    .await
}

/// Remove one job's model.
pub async fn remove_slot(actor: &User, slot: AiSlot) -> laravel::Result<()> {
    let slot_name = slot.as_str();

    db::transaction(async |_| {
        if let Some(saved) = providers::load_slot(slot).await? {
            notifications::clear(&[NotificationKind::AiModelRetiring], saved.id).await?;
        }
        AiSettings::query()
            .filter(AiSettings::slot.eq(slot_name))
            .delete()
            .await?;
        if slot.is_fallback() {
            follow_backups(actor).await?;
        }
        if slot == AiSlot::TextPrimary {
            revoke_search_text(actor).await?;
        }
        if slot == AiSlot::EmbeddingPrimary {
            disable_semantic_search_in_tx(actor).await?;
        }

        audit::record_change(
            Some(actor),
            "ai_settings.removed",
            AuditEntry::WORKSPACE,
            json!({ "slot": slot_name }),
        )
        .await
    })
    .await
}

pub(crate) fn semantic_approval_target(provider: AiProviderKind, canonical_url: &str, model: &str) -> String {
    format!("{}|{}|{}", provider.as_str(), canonical_url, model)
}

pub(crate) fn refinement_key(attempt: &providers::ResolvedAttempt) -> String {
    crate::support::embeddings::sha256_hex(&semantic_approval_target(
        attempt.provider,
        &attempt.endpoint.canonical_url,
        &attempt.model,
    ))
}

async fn revoke_search_text(actor: &User) -> laravel::Result<()> {
    settings::write_quiet(Some(actor), "ai.search_text_approval", &json!(null)).await?;
    settings::write_quiet(Some(actor), aliases::APPROVAL, &json!(null)).await?;
    db::table("search_aliases").delete().await?;
    Ok(())
}

pub async fn approve_search_text(actor: &User, target: Option<&str>) -> laravel::Result<Result<(), &'static str>> {
    approve_text_use(actor, target, "ai.search_text_approval", "semantic_search.refinement").await
}

pub async fn approve_aliases(actor: &User, target: Option<&str>) -> laravel::Result<Result<(), &'static str>> {
    let result = approve_text_use(actor, target, aliases::APPROVAL, "semantic_search.aliases").await?;
    if result.is_ok() && target.is_some() {
        crate::jobs::PlanSearchAliases.dispatch().await?;
    }
    Ok(result)
}

pub async fn approve_rerank(actor: &User, target: Option<&str>) -> laravel::Result<Result<(), &'static str>> {
    approve_text_use(actor, target, rerank::APPROVAL, "semantic_search.rerank").await
}

async fn approve_text_use(
    actor: &User,
    target: Option<&str>,
    key: &str,
    event: &str,
) -> laravel::Result<Result<(), &'static str>> {
    db::transaction(async |_| {
        if let Some(target) = target {
            let policy = providers::live_policy().await?;
            if !policy.enabled || settings::get("ai.semantic_search_enabled").await? != true {
                return Ok(Err("semantic_not_enabled"));
            }
            let expected = if key == rerank::APPROVAL {
                if rerank::connection(policy.local_only).await?.is_none()
                    || !crate::actions::search::semantic_search_available_for(actor).await?
                {
                    return Ok(Err("destination_changed"));
                }
                rerank::approval_key()
            } else {
                let attempt = match providers::resolve_slot(AiSlot::TextPrimary, policy.local_only).await? {
                    Ok(attempt) => attempt,
                    Err(reason) => return Ok(Err(reason.code())),
                };
                refinement_key(&attempt)
            };
            if expected != target {
                return Ok(Err("destination_changed"));
            }
        }
        settings::write_quiet(Some(actor), key, &json!(target)).await?;
        if key == aliases::APPROVAL && target.is_none() {
            db::table("search_aliases").delete().await?;
        }
        audit::record_change(
            Some(actor),
            event,
            AuditEntry::WORKSPACE,
            json!({"enabled":target.is_some(),"target":target}),
        )
        .await?;
        Ok(Ok(()))
    })
    .await
}

async fn disable_semantic_search_in_tx(actor: &User) -> laravel::Result<()> {
    let was_enabled = settings::get("ai.semantic_search_enabled")
        .await?
        .as_bool()
        .unwrap_or(false);
    let had_approval = !settings::get("ai.semantic_approved_destination").await?.is_null();
    if !was_enabled && !had_approval {
        return Ok(());
    }

    revoke_search_text(actor).await?;
    settings::write_quiet(Some(actor), rerank::APPROVAL, &json!(null)).await?;
    settings::write_quiet(Some(actor), "ai.semantic_search_enabled", &json!(false)).await?;
    settings::write_quiet(Some(actor), "ai.semantic_indexing_paused", &json!(false)).await?;
    settings::write_quiet(
        Some(actor),
        "ai.semantic_approved_destination",
        &serde_json::Value::Null,
    )
    .await?;

    if was_enabled {
        audit::record_change(
            Some(actor),
            "semantic_search.disabled",
            AuditEntry::WORKSPACE,
            json!({ "reason": "embedding_slot_removed" }),
        )
        .await?;
    }

    Ok(())
}

/// AI-B15: approve/enable, disable, pause, or resume semantic search and indexing.
pub async fn update_semantic_search(
    actor: &User,
    action: SemanticSearchAction,
) -> laravel::Result<Result<(), &'static str>> {
    match action {
        SemanticSearchAction::ApproveAndEnable => {
            let conn = db::default_connection()?;
            let pg = pgvector::status_on(&conn).await?;
            if !pg.enabled {
                return Ok(Err("pgvector_unavailable"));
            }
            pgvector::ensure_embedding_tables_on(&conn).await?;

            let policy = providers::live_policy().await?;
            let attempt = match providers::resolve_slot(AiSlot::EmbeddingPrimary, policy.local_only).await? {
                Ok(attempt) => attempt,
                Err(refusal) => return Ok(Err(refusal.code())),
            };

            db::transaction(async |_| {
                settings::write_quiet(Some(actor), "ai.semantic_search_enabled", &json!(true)).await?;
                settings::write_quiet(Some(actor), "ai.semantic_indexing_paused", &json!(false)).await?;
                settings::write_quiet(
                    Some(actor),
                    "ai.semantic_approved_destination",
                    &json!(semantic_approval_target(
                        attempt.provider,
                        &attempt.endpoint.canonical_url,
                        &attempt.model,
                    )),
                )
                .await?;

                audit::record_change(
                    Some(actor),
                    "semantic_search.enabled",
                    AuditEntry::WORKSPACE,
                    json!({
                        "provider": attempt.provider.as_str(),
                        "model": attempt.model,
                        "destination": attempt.endpoint.destination_label,
                        "is_local": attempt.endpoint.is_local,
                    }),
                )
                .await
            })
            .await?;

            if policy.enabled {
                let _ = crate::jobs::BackfillEmbeddings.dispatch().await?;
            }

            Ok(Ok(()))
        }
        SemanticSearchAction::Disable => {
            db::transaction(async |_| {
                revoke_search_text(actor).await?;
                settings::write_quiet(Some(actor), rerank::APPROVAL, &json!(null)).await?;
                settings::write_quiet(Some(actor), "ai.semantic_search_enabled", &json!(false)).await?;
                settings::write_quiet(Some(actor), "ai.semantic_indexing_paused", &json!(false)).await?;
                audit::record_change(
                    Some(actor),
                    "semantic_search.disabled",
                    AuditEntry::WORKSPACE,
                    json!({}),
                )
                .await
            })
            .await?;

            Ok(Ok(()))
        }
        SemanticSearchAction::Pause | SemanticSearchAction::Resume => {
            let currently_enabled = settings::get("ai.semantic_search_enabled")
                .await?
                .as_bool()
                .unwrap_or(false);
            if !currently_enabled {
                return Ok(Err("semantic_not_enabled"));
            }
            let paused = action == SemanticSearchAction::Pause;
            let audit_action = if paused {
                "semantic_search.paused"
            } else {
                "semantic_search.resumed"
            };

            db::transaction(async |_| {
                settings::write_quiet(Some(actor), "ai.semantic_indexing_paused", &json!(paused)).await?;
                audit::record_change(Some(actor), audit_action, AuditEntry::WORKSPACE, json!({})).await
            })
            .await?;

            if !paused && providers::live_policy().await?.enabled {
                aliases::schedule().await?;
                let _ = crate::jobs::PlanEmbeddingBatch.dispatch().await?;
                let _ = crate::jobs::BackfillEmbeddings.dispatch().await?;
            }

            Ok(Ok(()))
        }
    }
}

/// AI-B15: clear the semantic search index across all companion vector tables and pending dirty markers.
pub async fn clear_semantic_index(actor: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        crate::actions::embeddings::clear_all().await?;
        audit::record_change(
            Some(actor),
            "semantic_search.index_cleared",
            AuditEntry::WORKSPACE,
            json!({}),
        )
        .await
    })
    .await
}

/// Run an explicit administrator connection test on a slot and record the result.
pub async fn test_slot(actor: &User, slot: AiSlot) -> laravel::Result<Result<ConnectionTestOutcome, &'static str>> {
    let outcome = providers::run_connection_test(actor, slot).await?;
    let now = laravel::now();

    if let Some(mut saved) = providers::load_slot(slot).await? {
        let (ok, err_code) = match &outcome {
            Ok(_) => (true, None),
            Err(reason) => (false, Some((*reason).to_owned())),
        };

        update!(saved {
            last_tested_at: Some(now),
            last_test_ok: Some(ok),
            last_test_error: err_code,
        })
        .await?;
    }

    let details = match &outcome {
        Ok(result) => json!({
            "slot": slot.as_str(),
            "provider": result.provider.as_str(),
            "model": result.model,
            "destination": result.destination_label,
            "ok": true,
        }),
        Err(reason) => json!({
            "slot": slot.as_str(),
            "ok": false,
            "reason": reason,
        }),
    };

    audit::record_change(Some(actor), "ai_settings.tested", AuditEntry::WORKSPACE, details).await?;

    Ok(outcome)
}
