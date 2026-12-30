use std::io::Read;

use app::actions::{ai_settings as ai_actions, exports, notifications, settings as settings_actions};
use app::ai::budget::{self, BudgetRefusal, ReservationRequest, Settlement};
use app::ai::capabilities::{self, ModelPricing};
use app::ai::egress;
use app::ai::model_list;
use app::ai::providers::{self, PolicyRefusal};
use app::http::handlers::{
    ai_connections, ai_run_reconciliations, ai_semantic_search, ai_settings as handler, ai_status, ai_tests, health,
    home, sessions, settings,
};
use app::jobs::WarnRetiringModels;
use app::models::{
    AiModality, AiProviderKind, AiRun, AiSettings, AiSlot, AuditEntry, Committee, CommitteeDecision, Kpi, Note,
    Notification, NotificationKind, Person, Task, User,
};
use laravel::ai;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;

const OPENROUTER_TEXT: [(&str, &str); 3] = [
    ("provider", "openrouter"),
    ("model", "anthropic/claude-sonnet-4.6"),
    ("api_key", "sk-or-sentinel-text-key-99999"),
];

const OPENAI_TEXT: [(&str, &str); 3] = [
    ("provider", "openai"),
    ("model", "gpt-4o-mini"),
    ("api_key", "sk-sentinel-text-key-99999"),
];

const ELEVEN_SPEECH: [(&str, &str); 3] = [
    ("provider", "elevenlabs"),
    ("model", "scribe_v2"),
    ("api_key", "el-sentinel-speech-key-88888"),
];

async fn set_setting(app: &Application, admin: &User, key: &str, value: serde_json::Value) -> laravel::Result<()> {
    app.patch(route!(settings::update)?)
        .from("/")
        .acting_as(admin)
        .json(json!({ "key": key, "value": value }))
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

/// Connects the provider named in `fields`, then chooses its model for `slot`.
async fn save(app: &Application, admin: &User, slot: &str, fields: &[(&str, &str)]) -> laravel::Result<()> {
    let provider = fields.iter().find(|(key, _)| *key == "provider").expect("a provider").1;
    let model = fields.iter().find(|(key, _)| *key == "model").expect("a model").1;
    let connection: Vec<_> = fields
        .iter()
        .filter(|(key, _)| matches!(*key, "api_key" | "base_url"))
        .copied()
        .collect();

    app.put(route!(ai_connections::update, provider)?)
        .from("/")
        .acting_as(admin)
        .form(connection)
        .await
        .assert_redirect_back_without_errors();
    app.put(route!(handler::update, slot)?)
        .from("/")
        .acting_as(admin)
        .form([("provider", provider), ("model", model)])
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

async fn saved_key(provider: AiProviderKind) -> laravel::Result<Option<String>> {
    Ok(providers::load_connection(provider)
        .await?
        .flatten()
        .expect("a connection")
        .api_key
        .map(|key| key.into_inner()))
}

#[laravel::test]
async fn ai_b01_off_by_default_guards_routes_and_toggles_cleanly(app: Application) -> laravel::Result<()> {
    let _lists = client::fake();
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    let fake = ai::fake().prevent_stray_prompts();

    // Guest redirected from /admin/ai.
    app.get(route!(handler::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    // Non-admin member cannot view or mutate /admin/ai or ai.* settings.
    app.get(route!(handler::show)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    app.put(route!(ai_connections::update, "openrouter")?)
        .from("/")
        .acting_as(&member)
        .form([("api_key", "sk-member-forbidden")])
        .await
        .assert_status(403);
    app.delete(route!(ai_connections::destroy, "openrouter")?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.put(route!(handler::update, "text_primary")?)
        .from("/")
        .acting_as(&member)
        .form(OPENROUTER_TEXT)
        .await
        .assert_status(403);
    app.delete(route!(handler::destroy, "text_primary")?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.post(route!(ai_tests::store, "text_primary")?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.patch(route!(settings::update)?)
        .from("/")
        .acting_as(&member)
        .json(json!({ "key": "ai.enabled", "value": true }))
        .await
        .assert_status(403);

    // Off by default: shared prop is false, member AI route returns 404, /health makes zero AI calls.
    app.get(route!(home::show)?)
        .acting_as(&member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("ai_enabled", false);
    app.get(route!(ai_status::show)?)
        .acting_as(&member)
        .await
        .assert_not_found();
    app.get(route!(health::show)?).await.assert_ok();
    fake.assert_nothing_prompted();

    // Admins can still open and configure /admin/ai while AI is off.
    app.get(route!(handler::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Ai");
    save(&app, &admin, "text_primary", &OPENROUTER_TEXT).await?;

    // Turn AI on: shared prop turns true and /ai/status answers 200 with OpenRouter destination.
    set_setting(&app, &admin, "ai.enabled", json!(true)).await?;
    app.get(route!(home::show)?)
        .acting_as(&member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("ai_enabled", true);
    app.get(route!(ai_status::show)?)
        .acting_as(&member)
        .await
        .assert_ok()
        .assert_json_path("enabled", json!(true))
        .assert_json_path("destinations.text.provider", json!("openrouter"))
        .assert_json_path("destinations.text.destination_label", json!("openrouter.ai"));

    // Turn AI back off: member route immediately returns 404 again while /admin/ai stays open.
    set_setting(&app, &admin, "ai.enabled", json!(false)).await?;
    app.get(route!(ai_status::show)?)
        .acting_as(&member)
        .await
        .assert_not_found();
    app.get(route!(handler::show)?).acting_as(&admin).await.assert_ok();

    Ok(())
}

fn with_env_api_keys_ignored() -> Application {
    app::testing::configure()
        .with_envs([
            ("OPENAI_API_KEY", "sk-env-must-never-be-used"),
            ("ANTHROPIC_API_KEY", "sk-ant-env-must-never-be-used"),
            ("OPENROUTER_API_KEY", "sk-or-env-must-never-be-used"),
        ])
        .create()
}

#[laravel::test(app = with_env_api_keys_ignored)]
async fn ai_b02_openrouter_first_independent_slots_in_app_encrypted_keys_and_no_env_fallback(
    app: Application,
) -> laravel::Result<()> {
    let _lists = client::fake();
    let admin = User::factory().admin().create().await?;

    // OpenRouter is the first provider and every cloud provider's canonical default URL includes its API version path.
    assert_eq!(AiProviderKind::ALL[0], AiProviderKind::Openrouter);
    assert_eq!(
        AiProviderKind::Openrouter.default_base_url(),
        Some("https://openrouter.ai/api/v1")
    );
    assert_eq!(
        AiProviderKind::Anthropic.default_base_url(),
        Some("https://api.anthropic.com/v1")
    );
    assert_eq!(
        AiProviderKind::Gemini.default_base_url(),
        Some("https://generativelanguage.googleapis.com/v1beta")
    );
    assert_eq!(
        AiProviderKind::Elevenlabs.default_base_url(),
        Some("https://api.elevenlabs.io/v1")
    );

    // Connecting OpenRouter or OpenAI without a key fails even when env vars are set.
    for provider in ["openrouter", "openai"] {
        app.put(route!(ai_connections::update, provider)?)
            .from("/")
            .acting_as(&admin)
            .form([("api_key", "")])
            .await
            .assert_redirect_back_with_errors(&["api_key"]);
    }
    // A model cannot be chosen from a provider that is not connected.
    app.put(route!(handler::update, "text_primary")?)
        .from("/")
        .acting_as(&admin)
        .form([("provider", "openai"), ("model", "gpt-4o-mini")])
        .await
        .assert_redirect_back_with_errors(&["provider"]);

    // Configure OpenRouter for text and ElevenLabs for speech independently.
    save(&app, &admin, "text_primary", &OPENROUTER_TEXT).await?;
    save(&app, &admin, "speech_primary", &ELEVEN_SPEECH).await?;

    // Modality mismatch is refused (OpenRouter has no speech; ElevenLabs has no text).
    for (slot, fields) in [("speech_primary", OPENROUTER_TEXT), ("text_primary", ELEVEN_SPEECH)] {
        app.put(route!(handler::update, slot)?)
            .from("/")
            .acting_as(&admin)
            .form(&fields[..2])
            .await
            .assert_redirect_back_with_errors(&["provider"]);
    }

    // Stored column is encrypted ciphertext, never plaintext.
    let stored: String = laravel::db::query!("SELECT api_key FROM ai_providers WHERE provider = 'openrouter'")
        .scalar()
        .await?
        .expect("encrypted api key");
    assert!(!stored.contains("sk-or-sentinel-text-key-99999"));

    // Same endpoint with a blank key keeps the saved one.
    app.put(route!(ai_connections::update, "openrouter")?)
        .from("/")
        .acting_as(&admin)
        .form([("api_key", "")])
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        saved_key(AiProviderKind::Openrouter).await?.as_deref(),
        Some("sk-or-sentinel-text-key-99999")
    );

    // A new endpoint never receives the saved key.
    app.put(route!(ai_connections::update, "openrouter")?)
        .from("/")
        .acting_as(&admin)
        .form([("base_url", "https://proxy.example.com/v1")])
        .await
        .assert_redirect_back_with_errors(&["api_key"]);
    save(
        &app,
        &admin,
        "text_primary",
        &[
            ("provider", "openai_compatible"),
            ("model", "custom-model"),
            ("base_url", "https://gateway.example.com/v1"),
        ],
    )
    .await?;
    assert!(saved_key(AiProviderKind::OpenaiCompatible).await?.is_none());

    // A key the provider refuses is not saved.
    let refusing = client::fake().with("*", 401);
    app.put(route!(ai_connections::update, "anthropic")?)
        .from("/")
        .acting_as(&admin)
        .form([("api_key", "sk-ant-wrong")])
        .await
        .assert_invalid_messages(&[("api_key", "auth")]);
    assert!(providers::load_connection(AiProviderKind::Anthropic).await?.is_none());
    drop(refusing);

    // Removing a provider forgets its key and the models chosen from it.
    app.delete(route!(ai_connections::destroy, "openrouter")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    assert!(providers::load_connection(AiProviderKind::Openrouter).await?.is_none());

    // Removing a slot deletes it and records an audit entry.
    app.delete(route!(handler::destroy, "speech_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    assert!(providers::load_slot(AiSlot::SpeechPrimary).await?.is_none());
    assert!(
        AuditEntry::first_where(AuditEntry::action.eq("ai_settings.removed"))
            .await?
            .is_some()
    );

    // Admin page never leaks any key in HTML or Inertia props.
    app.get(route!(handler::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("sk-or-sentinel-text-key-99999")
        .assert_dont_see("el-sentinel-speech-key-88888")
        .assert_dont_see("sk-or-env-must-never-be-used");

    Ok(())
}

#[laravel::test]
async fn ai_b02_app_key_rotation_redirect_refusal_speech_test_and_throttle(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    let lists = client::fake();
    save(&app, &admin, "text_primary", &OPENROUTER_TEXT).await?;
    drop(lists);

    // Simulate a redirect response from OpenRouter: Enan refuses redirects without following them.
    let http = client::fake().with(
        "*",
        client::response()
            .status(302)
            .header("Location", "https://evil.example/steal"),
    );
    app.post(route!(ai_tests::store, "text_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_invalid_messages(&[("ai_test", "redirect_refused")]);
    http.assert_sent(|req| req.url().starts_with("https://openrouter.ai/api/v1/"));
    http.assert_sent_count(1);
    drop(http);

    // Simulate APP_KEY rotation: corrupt ciphertext so decryption fails.
    laravel::db::query!("UPDATE ai_providers SET api_key = 'sealed-with-old-app-key' WHERE provider = 'openrouter'")
        .update()
        .await?;

    // `/admin/ai` still renders, flags credentials as unreadable, and marks destination unusable.
    app.get(route!(handler::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("ai.slots.0.credentials_unreadable", true)
        .equals("ai.destinations.text.unusable_reason", "credentials");
    app.post(route!(ai_tests::store, "text_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_invalid_messages(&[("ai_test", "credentials")]);

    // Reconnecting with a fresh key restores the slot.
    let lists = client::fake();
    save(&app, &admin, "text_primary", &OPENROUTER_TEXT).await?;

    drop(lists);

    // Connection test works while AI is off, invokes the text provider, and settles an `ai_runs` row.
    let fake_prompt = ai::fake().reply::<ai::AnonymousAgent>("OK").prevent_stray_prompts();
    app.post(route!(ai_tests::store, "text_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    fake_prompt.assert_prompted::<ai::AnonymousAgent>(|p| p.text().contains("OK"));
    drop(fake_prompt);

    let text_run = AiRun::query()
        .filter(AiRun::capability.eq("connection_test") & AiRun::provider.eq("openrouter"))
        .order_by(AiRun::created_at.desc())
        .first()
        .await?
        .expect("completed text test run");
    assert_eq!(text_run.status, AiRun::STATUS_COMPLETED);
    assert!(text_run.settled_at.is_some());

    // Speech connection test invokes `ai::transcribe` and settles an `ai_runs` row.
    let lists = client::fake();
    save(&app, &admin, "speech_primary", &ELEVEN_SPEECH).await?;
    drop(lists);
    let fake_speech = ai::fake_transcriptions().reply("").prevent_stray_transcriptions();
    app.post(route!(ai_tests::store, "speech_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    fake_speech.assert_generated_times(1);
    drop(fake_speech);

    // Throttle: 5 total test calls allowed per minute; we already ran 4, so the 5th succeeds and 6th returns 429.
    let fake_speech2 = ai::fake_transcriptions().reply("");
    app.post(route!(ai_tests::store, "speech_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    app.post(route!(ai_tests::store, "speech_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_status(429);
    drop(fake_speech2);

    Ok(())
}

fn with_private_ai_allowed() -> Application {
    app::testing::configure().with_env("AI_ALLOW_PRIVATE", "true").create()
}

fn with_approved_local_endpoint_default_port() -> Application {
    app::testing::configure()
        .with_env("AI_LOCAL_ENDPOINTS", "http://127.0.0.1:80")
        .create()
}

#[laravel::test(app = with_approved_local_endpoint_default_port)]
async fn ai_b02_approved_local_endpoint_canonicalizes_explicit_default_port(app: Application) -> laravel::Result<()> {
    let _lists = client::fake();
    let admin = User::factory().admin().create().await?;

    // `http://127.0.0.1:80/v1` canonicalizes to `http://127.0.0.1/v1` and matches `AI_LOCAL_ENDPOINTS=http://127.0.0.1:80`.
    save(
        &app,
        &admin,
        "text_primary",
        &[
            ("provider", "ollama"),
            ("model", "llama3.2"),
            ("base_url", "http://127.0.0.1:80/v1"),
        ],
    )
    .await?;

    // External URL for Ollama is NOT priced as LocalFree (must be `is_local == true`).
    assert_eq!(
        capabilities::known_pricing(AiProviderKind::Ollama, AiModality::Text, "llama3.2", false),
        None
    );
    assert_eq!(
        capabilities::known_pricing(AiProviderKind::Ollama, AiModality::Text, "llama3.2", true),
        Some(ModelPricing::LocalFree)
    );

    // Direct `validate_endpoint` rejects metadata IPs unconditionally.
    assert_eq!(
        egress::validate_endpoint(
            AiProviderKind::OpenaiCompatible,
            Some("http://169.254.169.254/latest"),
            false,
        ),
        Err(egress::EgressError::MetadataBlocked)
    );

    Ok(())
}

#[laravel::test]
async fn ai_b02_egress_blocks_private_and_metadata_endpoints_by_default(app: Application) -> laravel::Result<()> {
    let _lists = client::fake();
    let admin = User::factory().admin().create().await?;

    for blocked in [
        "http://127.0.0.1:11434/v1",
        "http://localhost:11434/v1",
        "http://169.254.169.254/latest/meta-data",
        "https://metadata.google.internal/computeMetadata/v1",
        "http://10.0.0.5:8080/v1",
        "http://api.openai.com/v1",
    ] {
        app.put(route!(ai_connections::update, "openai_compatible")?)
            .from("/")
            .acting_as(&admin)
            .form([("base_url", blocked)])
            .await
            .assert_redirect_back_with_errors(&["base_url"]);
    }

    assert_eq!(AiSettings::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = with_private_ai_allowed)]
async fn ai_b03_local_only_excludes_external_fallback_and_rechecks_live_policy(
    app: Application,
) -> laravel::Result<()> {
    let _lists = client::fake();
    let admin = User::factory().admin().create().await?;
    let mut member = User::factory().create().await?;

    // Even with AI_ALLOW_PRIVATE=true, cloud metadata endpoints remain unconditionally blocked.
    app.put(route!(ai_connections::update, "openai_compatible")?)
        .from("/")
        .acting_as(&admin)
        .form([("base_url", "http://169.254.169.254/latest/meta-data")])
        .await
        .assert_redirect_back_with_errors(&["base_url"]);

    // Configure local Ollama primary and external OpenRouter fallback.
    save(
        &app,
        &admin,
        "text_primary",
        &[
            ("provider", "ollama"),
            ("model", "llama3.2"),
            ("base_url", "http://127.0.0.1:11434/v1"),
        ],
    )
    .await?;
    save(&app, &admin, "text_fallback", &OPENROUTER_TEXT).await?;

    // While AI is off, planning attempts is refused immediately.
    assert_eq!(
        providers::plan_attempts(AiModality::Text, Some(&member), None)
            .await?
            .unwrap_err(),
        PolicyRefusal::Disabled
    );

    set_setting(&app, &admin, "ai.enabled", json!(true)).await?;

    // Choosing a backup was the opt-in. With failover off, only the primary is planned.
    assert_eq!(settings_actions::get("ai.failover_enabled").await?, json!(true));
    set_setting(&app, &admin, "ai.failover_enabled", json!(false)).await?;
    let single = providers::plan_attempts(AiModality::Text, Some(&member), None)
        .await?
        .expect("primary attempt");
    assert_eq!(single.len(), 1);
    assert_eq!(single[0].slot, AiSlot::TextPrimary);

    // Enable failover without local-only: primary + external fallback are planned.
    set_setting(&app, &admin, "ai.failover_enabled", json!(true)).await?;
    let both = providers::plan_attempts(AiModality::Text, Some(&member), None)
        .await?
        .expect("primary + fallback");
    assert_eq!(both.len(), 2);

    // Enable local-only: external fallback is strictly excluded so local failure can NEVER leak externally.
    set_setting(&app, &admin, "ai.local_only", json!(true)).await?;
    let local_only_plan = providers::plan_attempts(AiModality::Text, Some(&member), None)
        .await?
        .expect("local only");
    assert_eq!(local_only_plan.len(), 1);
    assert!(local_only_plan[0].endpoint.is_local);

    // Deactivating the actor immediately blocks further attempts.
    update!(member { is_active: false }).await?;
    assert_eq!(
        providers::plan_attempts(AiModality::Text, Some(&member), None)
            .await?
            .unwrap_err(),
        PolicyRefusal::ActorInactive
    );

    // Renewed consent required when an approved external destination changes.
    set_setting(&app, &admin, "ai.local_only", json!(false)).await?;
    save(&app, &admin, "text_primary", &OPENAI_TEXT).await?;
    assert_eq!(
        providers::plan_attempts(AiModality::Text, Some(&admin), Some("https://openrouter.ai/api/v1"))
            .await?
            .unwrap_err(),
        PolicyRefusal::DestinationChanged
    );

    Ok(())
}

#[laravel::test]
async fn ai_b04_budget_admission_warning_settlement_http_reconciliation_and_rollover(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    // Set a $1.00 (1_000_000 micros) monthly cap with 80% warning threshold.
    assert!(
        settings_actions::update(&admin, "ai.monthly_budget_micros", &json!(1_000_000))
            .await?
            .is_ok()
    );
    assert!(
        settings_actions::update(&admin, "ai.budget_warning_percent", &json!(80))
            .await?
            .is_ok()
    );

    let req = |cost: Option<u64>| ReservationRequest {
        actor_id: Some(admin.id),
        capability: "note_improve".to_owned(),
        source_type: Some("note".to_owned()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: "openrouter".to_owned(),
        model: "anthropic/claude-sonnet-4.6".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "openrouter.ai".to_owned(),
        max_cost_micros: cost,
    };

    // Unpriced paid calls are refused under a hard cap.
    assert_eq!(
        budget::reserve(req(None)).await?,
        Err(BudgetRefusal::UnpricedUnderHardCap)
    );

    // Reserve 850_000 micros (>= 80% warning threshold).
    let first = budget::reserve(req(Some(850_000))).await?.expect("first reservation");
    assert!(first.approaching_limit);

    // Contending reservations for the remaining 150_000 micros: only one 100_000 request fits.
    let (r1, r2) = tokio::join!(budget::reserve(req(Some(100_000))), budget::reserve(req(Some(100_000))));
    let ok_count = [r1?, r2?].into_iter().filter(Result::is_ok).count();
    assert_eq!(ok_count, 1, "exactly one contender wins the last budget slot");

    // Settle the first reservation with actual cost 200_000 micros -> releases 650_000 unused micros.
    assert!(
        budget::settle(
            first.run_id,
            Settlement::Completed {
                actual_micros: 200_000,
                input_tokens: 1_000,
                output_tokens: 500,
                audio_seconds: 0,
                attempts: 1,
            },
        )
        .await?
    );
    // Settling a second time is an idempotent no-op.
    assert!(
        !budget::settle(
            first.run_id,
            Settlement::Completed {
                actual_micros: 200_000,
                input_tokens: 1_000,
                output_tokens: 500,
                audio_seconds: 0,
                attempts: 1,
            },
        )
        .await?
    );

    // Cancellation releases 100% of its reservation.
    let cancelled = budget::reserve(req(Some(300_000)))
        .await?
        .expect("cancelled reservation");
    assert!(budget::settle(cancelled.run_id, Settlement::Cancelled { attempts: 0 }).await?);

    // Timeout holds uncertain funds until reconciled via the admin reconciliation endpoint.
    let timed_out = budget::reserve(req(Some(250_000)))
        .await?
        .expect("timed out reservation");
    assert!(
        budget::settle(
            timed_out.run_id,
            Settlement::Uncertain {
                held_micros: 250_000,
                attempts: 1,
                error_code: "timeout",
            },
        )
        .await?
    );
    let mid = budget::monthly_summary().await?;
    assert_eq!(mid.uncertain_micros, 250_000);
    assert_eq!(mid.uncertain_run_count, 1);
    assert_eq!(mid.uncertain_runs.len(), 1);

    // Non-admin member cannot reconcile uncertain runs.
    app.post(route!(ai_run_reconciliations::store, timed_out.run_id)?)
        .from("/")
        .acting_as(&member)
        .json(json!({ "confirmed_micros": 50_000 }))
        .await
        .assert_status(403);

    // Admin reconciles the hold via HTTP; audit entry is recorded and funds settle accurately.
    app.post(route!(ai_run_reconciliations::store, timed_out.run_id)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({ "confirmed_micros": 50_000 }))
        .await
        .assert_redirect_back_without_errors();
    let after = budget::monthly_summary().await?;
    assert_eq!(after.uncertain_micros, 0);
    assert_eq!(after.uncertain_runs.len(), 0);
    assert_eq!(after.spent_micros, 250_000);
    assert!(
        AuditEntry::first_where(AuditEntry::action.eq("ai_runs.reconciled"))
            .await?
            .is_some()
    );

    // Month rollover with controlled clock starts a fresh monthly allowance.
    app.travel(35.days());
    let next_month = budget::monthly_summary().await?;
    assert_ne!(next_month.month, after.month);
    assert_eq!(next_month.spent_micros, 0);
    assert_eq!(next_month.reserved_micros, 0);
    let fresh = budget::reserve(req(Some(900_000))).await?;
    assert!(fresh.is_ok());

    Ok(())
}

#[laravel::test]
async fn ai_b10_secrets_and_ai_settings_never_appear_in_audit_runs_or_admin_export(
    app: Application,
) -> laravel::Result<()> {
    let _lists = client::fake();
    let admin = User::factory().admin().create().await?;
    let sentinel = "sk-or-ultra-secret-sentinel-b10-xyz";

    save(
        &app,
        &admin,
        "text_primary",
        &[
            ("provider", "openrouter"),
            ("model", "anthropic/claude-sonnet-4.6"),
            ("api_key", sentinel),
        ],
    )
    .await?;

    // Audit entries contain no API key sentinel.
    let entries = AuditEntry::query().get().await?;
    assert!(entries.iter().any(|entry| entry.action == "ai_settings.saved"));
    for entry in &entries {
        let serialized = serde_json::to_string(entry)?;
        assert!(!serialized.contains(sentinel), "audit entry leaked secret");
    }

    // Export zip excludes `ai_settings.json` and `ai_runs.json` and contains zero occurrences of the secret sentinel.
    let bytes = exports::build(&admin).await?;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("valid export zip");
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).expect("zip entry");
        let name = file.name().expect("zip entry name").into_owned();
        assert_ne!(name, "ai_settings.json");
        assert_ne!(name, "ai_providers.json");
        assert_ne!(name, "ai_runs.json");
        let mut contents = String::new();
        file.read_to_string(&mut contents).expect("utf-8 export entry");
        assert!(!contents.contains(sentinel), "export entry {name} leaked secret");
    }

    // Overview & status never contain the sentinel.
    let overview_json = serde_json::to_string(&ai_actions::overview().await?)?;
    assert!(!overview_json.contains(sentinel));

    // AiRun table stores no secret sentinel.
    let runs = AiRun::query().get().await?;
    for run in runs {
        assert!(!serde_json::to_string(&run)?.contains(sentinel));
    }

    Ok(())
}

#[laravel::test]
async fn ai_b11_model_list_comes_from_the_provider_and_unknown_prices_are_estimated(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let http = client::fake().with(
        "api.openai.com/v1/models",
        json!({ "data": [
            { "id": "gpt-7-nova", "shutdown_date": null },
            { "id": "gpt-5-mini", "shutdown_date": "2026-01-01" },
            { "id": "gpt-transcribe", "shutdown_date": "2999-01-01" },
            { "id": "gpt-live-transcribe", "shutdown_date": null },
            { "id": "gpt-image-9", "shutdown_date": null },
            { "id": "gpt-6.1-terra", "shutdown_date": null },
        ] }),
    );

    save(
        &app,
        &admin,
        "text_primary",
        &[
            ("provider", "openai"),
            ("model", "gpt-7-nova"),
            ("api_key", "sk-sentinel-list-key"),
        ],
    )
    .await?;

    for _ in 0..2 {
        app.get(route!(handler::show)?)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_dont_see("sk-sentinel-list-key")
            .assert_dont_see("gpt-5-mini")
            .assert_dont_see("gpt-live-transcribe")
            .assert_dont_see("gpt-image-9")
            .assert_inertia()
            .equals("ai.slots.0.estimated_price", true);
    }
    // One request to check the key and one for the list, which is kept for a day.
    http.assert_sent_count(2);

    let models = model_list::for_connections().await?;
    let names: Vec<_> = models[0].1.iter().map(|entry| entry.model.as_str()).collect();
    assert_eq!(names, ["gpt-6.1-terra", "gpt-7-nova", "gpt-transcribe"]);

    // The recommended model comes first, at its published price, with real capabilities.
    let catalog = ai_actions::overview().await?.catalog;
    let first = catalog
        .iter()
        .find(|entry| entry.provider == AiProviderKind::Openai && entry.modality == AiModality::Text)
        .map(|entry| {
            (
                entry.model.as_str(),
                entry.recommended,
                entry.estimated_price,
                entry.capabilities.streaming && entry.capabilities.structured_output && entry.capabilities.tools,
            )
        });
    assert_eq!(first, Some(("gpt-6.1-terra", true, false, true)));
    let sonnet = capabilities::capabilities_for(AiProviderKind::Anthropic, AiModality::Text, "claude-sonnet-5-6");
    assert!(sonnet.streaming && sonnet.structured_output && sonnet.tools);

    Ok(())
}

#[laravel::test]
async fn ai_b11_openrouter_pricing_refreshes_cold_cache_and_empty_lists_are_not_cached(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let http = client::fake()
        .with("openrouter.ai/api/v1/key", json!({ "data": {} }))
        .with(
            "openrouter.ai/api/v1/models",
            client::sequence().push(json!({ "data": [] })).push(json!({ "data": [
                    {
                        "id": "deepseek/deepseek-r1",
                        "name": "DeepSeek R1",
                        "pricing": { "prompt": "0.00000015", "completion": "0.0000006" }
                    },
                    {
                        "id": "broken/inf-model",
                        "name": "Broken",
                        "pricing": { "prompt": "Infinity", "completion": "0.000001" }
                    }
                ] })),
        );

    save(
        &app,
        &admin,
        "text_primary",
        &[
            ("provider", "openrouter"),
            ("model", "deepseek/deepseek-r1"),
            ("api_key", "sk-or-pricing-test"),
        ],
    )
    .await?;

    // First overview hits an empty list — must NOT be cached for 24h.
    let first_overview = ai_actions::overview().await?;
    assert!(first_overview.slots[0].estimated_price);

    // Second overview retries, populates the cache BEFORE reading slot pricing, and gets exact Decimal pricing.
    let second_overview = ai_actions::overview().await?;
    assert!(!second_overview.slots[0].estimated_price);
    assert_eq!(
        second_overview.slots[0].pricing,
        Some(ModelPricing::TextTokens {
            input_micros_per_million: 150_000,
            output_micros_per_million: 600_000,
        })
    );
    let broken = second_overview
        .catalog
        .iter()
        .find(|entry| entry.model == "broken/inf-model")
        .expect("broken model listed");
    assert!(broken.estimated_price);
    drop(http);

    // Flush cache (simulating expiry or backup restore) and verify runtime `resolve_slot` refreshes pricing.
    laravel::cache::flush().await?;
    let _refresh = client::fake().with(
        "openrouter.ai/api/v1/models",
        json!({ "data": [
            {
                "id": "deepseek/deepseek-r1",
                "name": "DeepSeek R1",
                "pricing": { "prompt": "0.00000015", "completion": "0.0000006" }
            }
        ] }),
    );
    let attempt = providers::resolve_slot(AiSlot::TextPrimary, false)
        .await?
        .expect("resolved openrouter slot");
    assert_eq!(
        attempt.pricing,
        ModelPricing::TextTokens {
            input_micros_per_million: 150_000,
            output_micros_per_million: 600_000,
        }
    );

    Ok(())
}

#[laravel::test]
async fn ai_b11_an_unavailable_list_falls_back_to_the_built_in_models(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    // The key is accepted, then the list is unavailable.
    let _http = client::fake().with("*", client::sequence().push(200).when_empty(500));

    save(&app, &admin, "text_primary", &OPENAI_TEXT).await?;

    app.get(route!(handler::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("gpt-4o-mini");

    Ok(())
}

#[laravel::test]
async fn ai_b12_administrators_are_told_once_of_a_retiring_model_until_it_is_changed(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    let soon = laravel::now().plus(10.days()).in_tz("UTC")?.date().to_string();
    let _http = client::fake().with(
        "api.openai.com/v1/models",
        json!({ "data": [
            { "id": "gpt-4o-mini", "shutdown_date": soon },
            { "id": "gpt-4o", "shutdown_date": soon },
            { "id": "gpt-6-luna", "shutdown_date": null },
        ] }),
    );
    save(&app, &admin, "text_primary", &OPENAI_TEXT).await?;
    set_setting(&app, &admin, "ai.enabled", json!(true)).await?;

    app.job(WarnRetiringModels).await.assert_succeeded();
    app.job(WarnRetiringModels).await.assert_succeeded();

    let lines = Notification::query()
        .filter(Notification::kind.eq(NotificationKind::AiModelRetiring))
        .get()
        .await?;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].user_id, admin.id);
    assert_eq!(notifications::unread_count(member.id, None).await?, 0);
    assert_eq!(notifications::preview(&admin).await?[0].title, "gpt-4o-mini");

    // Testing the retiring slot (which updates `ai_settings.updated_at`) does not reset the 14-day cooldown.
    let fake_prompt = ai::fake().reply::<ai::AnonymousAgent>("OK");
    app.travel(1.days());
    app.post(route!(ai_tests::store, "text_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    drop(fake_prompt);
    notifications::mark_read(&admin, &lines[0]).await?;
    app.job(WarnRetiringModels).await.assert_succeeded();
    assert_eq!(notifications::unread_count(admin.id, None).await?, 0);

    // Switching to another retiring model clears the old warning, and the next job warns about the new one.
    save(
        &app,
        &admin,
        "text_primary",
        &[("provider", "openai"), ("model", "gpt-4o")],
    )
    .await?;
    assert_eq!(notifications::unread_count(admin.id, None).await?, 0);
    app.job(WarnRetiringModels).await.assert_succeeded();
    assert_eq!(notifications::unread_count(admin.id, None).await?, 1);
    assert_eq!(notifications::preview(&admin).await?[0].title, "gpt-4o");

    save(
        &app,
        &admin,
        "text_primary",
        &[("provider", "openai"), ("model", "gpt-6-luna")],
    )
    .await?;
    assert_eq!(notifications::unread_count(admin.id, None).await?, 0);

    Ok(())
}

#[laravel::test]
async fn ai_b13_administrators_are_told_once_a_month_of_the_warning_level_and_of_a_refusal(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    settings_actions::update(&admin, "ai.monthly_budget_micros", &json!(1_000_000))
        .await?
        .ok();
    let request = |cost: u64| ReservationRequest {
        actor_id: Some(admin.id),
        capability: "connection_test".to_owned(),
        source_type: None,
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: "openai".to_owned(),
        model: "gpt-6-luna".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "api.openai.com".to_owned(),
        max_cost_micros: Some(cost),
    };
    let titles = async || -> laravel::Result<Vec<(NotificationKind, String)>> {
        Ok(notifications::preview(&admin)
            .await?
            .into_iter()
            .map(|notice| (notice.kind, notice.title))
            .collect())
    };

    assert!(budget::reserve(request(100_000)).await?.is_ok());
    assert!(titles().await?.is_empty());

    assert!(budget::reserve(request(700_000)).await?.is_ok());
    assert!(budget::reserve(request(10_000)).await?.is_ok());
    let month = budget::current_month().await?;
    assert_eq!(titles().await?, [(NotificationKind::AiBudgetWarning, month)]);

    assert!(budget::reserve(request(500_000)).await?.is_err());
    assert!(budget::reserve(request(500_000)).await?.is_err());
    assert_eq!(titles().await?.len(), 2);
    assert_eq!(notifications::unread_count(member.id, None).await?, 0);
    let _ = app;

    Ok(())
}

#[laravel::test]
async fn ai_b14_only_those_allowed_see_and_use_ai(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let listed = User::factory().create().await?;
    let unlisted = User::factory().create().await?;
    set_setting(&app, &admin, "ai.enabled", json!(true)).await?;

    for (access, expected) in [
        ("everyone", [true, true, true]),
        ("admins", [true, false, false]),
        ("selected", [true, true, false]),
    ] {
        set_setting(&app, &admin, "ai.access", json!(access)).await?;
        set_setting(&app, &admin, "ai.access_members", json!([listed.id])).await?;

        for (user, may) in [&admin, &listed, &unlisted].into_iter().zip(expected) {
            app.get(route!(home::show)?)
                .acting_as(user)
                .await
                .assert_inertia()
                .equals("ai_enabled", may);
            app.get(route!(ai_status::show)?)
                .acting_as(user)
                .await
                .assert_status(if may { 200 } else { 404 });

            let refusal = providers::plan_attempts(AiModality::Text, Some(user), None)
                .await?
                .unwrap_err();
            assert_eq!(refusal == PolicyRefusal::ActorNotAllowed, !may, "{access}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn ai_b15_embedding_slot_rejects_unsupported_providers_and_validates_dimensions_on_test(
    app: Application,
) -> laravel::Result<()> {
    let _lists = client::fake();
    let admin = User::factory().admin().create().await?;

    // Anthropic and ElevenLabs do not support embeddings.
    app.put(route!(ai_connections::update, "anthropic")?)
        .from("/")
        .acting_as(&admin)
        .form([("api_key", "sk-ant-key")])
        .await
        .assert_redirect_back_without_errors();
    app.put(route!(handler::update, "embedding_primary")?)
        .from("/")
        .acting_as(&admin)
        .form([("provider", "anthropic"), ("model", "claude-sonnet-4-6")])
        .await
        .assert_invalid_messages(&[("provider", "unsupported_modality")]);

    app.put(route!(ai_connections::update, "elevenlabs")?)
        .from("/")
        .acting_as(&admin)
        .form([("api_key", "el-key")])
        .await
        .assert_redirect_back_without_errors();
    app.put(route!(handler::update, "embedding_primary")?)
        .from("/")
        .acting_as(&admin)
        .form([("provider", "elevenlabs"), ("model", "scribe_v2")])
        .await
        .assert_invalid_messages(&[("provider", "unsupported_modality")]);

    // OpenAI supports embeddings and validates 1,024-dim output on synthetic connection test.
    save(
        &app,
        &admin,
        "embedding_primary",
        &[
            ("provider", "openai"),
            ("model", "text-embedding-3-small"),
            ("api_key", "sk-openai-embed-key"),
        ],
    )
    .await?;

    let ok_fake = ai::fake_embeddings();
    app.post(route!(ai_tests::store, "embedding_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors()
        .assert_session_has("inertia.flash_data.ai_test_ok.slot", "embedding_primary");
    ok_fake.assert_generated(|req| req.dimensions == Some(capabilities::EMBEDDING_DIMENSIONS));
    drop(ok_fake);

    // A model returning 768 dimensions instead of 1,024 fails with `dimension_mismatch` and settles the run.
    let bad_fake = ai::fake_embeddings()
        .reply([vec![0.25_f32; 768]])
        .prevent_stray_embeddings();
    app.post(route!(ai_tests::store, "embedding_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_invalid_messages(&[("ai_test", "dimension_mismatch")]);
    bad_fake.assert_generated_times(1);

    let slot = providers::load_slot(AiSlot::EmbeddingPrimary)
        .await?
        .expect("embedding slot");
    assert_eq!(slot.last_test_ok, Some(false));
    assert_eq!(slot.last_test_error.as_deref(), Some("dimension_mismatch"));

    let failed_run = AiRun::query()
        .filter(AiRun::error_code.eq("dimension_mismatch"))
        .first()
        .await?;
    assert!(failed_run.is_some());

    Ok(())
}

#[laravel::test]
async fn ai_b15_semantic_search_consent_reapproval_pause_clear_and_egress_guards(
    app: Application,
) -> laravel::Result<()> {
    let _lists = client::fake();
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    // Non-admin members cannot toggle or clear semantic search.
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&member)
        .json(json!({ "action": "enable" }))
        .await
        .assert_status(403);
    app.delete(route!(ai_semantic_search::destroy)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);

    // Direct PATCH /admin/settings cannot bypass semantic search consent.
    app.patch(route!(settings::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({ "key": "ai.semantic_search_enabled", "value": true }))
        .await
        .assert_invalid_messages(&[("value", "semantic_consent_required")]);
    assert_eq!(settings_actions::get("ai.semantic_search_enabled").await?, json!(false));

    // Enabling without an embedding slot fails.
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({ "action": "enable" }))
        .await
        .assert_invalid_messages(&[("semantic_search", "not_configured")]);

    // Seed one live record per module + one soft-deleted task to verify live eligibility counts.
    let committee = Committee::factory().create().await?;
    let _decision = create!(CommitteeDecision {
        committee: &committee,
        reference_code: "DEC-01",
        title: "Approve Q3 plan",
        decision_date: laravel::time::civil::date(2026, 12, 24),
        ..
    })
    .await?;
    let _task = Task::factory().titled("Live task").create().await?;
    let trashed = Task::factory().titled("Trashed task").create().await?;
    let mut trashed = trashed;
    update!(trashed {
        deleted_at: Some(laravel::now())
    })
    .await?;
    let _note = Note::factory().create().await?;
    let _person = Person::factory().create().await?;
    let _kpi = Kpi::factory().create().await?;

    save(
        &app,
        &admin,
        "embedding_primary",
        &[
            ("provider", "openai"),
            ("model", "text-embedding-3-small"),
            ("api_key", "sk-openai-embed-key"),
        ],
    )
    .await?;

    // SEARCH-B13: a server that gained pgvector after its migrations ran has it available but not
    // enabled. Approving turns it on, with no command to run by hand.
    let conn = laravel::db::default_connection()?;
    conn.query("DROP EXTENSION IF EXISTS vector CASCADE")
        .statement()
        .await?;
    assert!(!app::support::pgvector::status_on(&conn).await?.enabled);
    assert!(ai_actions::overview().await?.semantic_search.pgvector_available);

    // Approving with pgvector + configured embedding slot enables, records one audit entry (no
    // duplicate `setting.updated` noise), and stores the approved destination.
    let audit_before = AuditEntry::query().count().await?;
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({ "action": "enable" }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(AuditEntry::query().count().await?, audit_before + 1);
    assert!(app::support::pgvector::embedding_tables_ready_on(&conn).await?);

    let overview = ai_actions::overview().await?;
    assert!(overview.semantic_search.enabled);
    assert!(!overview.semantic_search.paused);
    assert!(!overview.semantic_search.needs_reapproval);
    assert_eq!(
        settings_actions::get("ai.semantic_approved_destination").await?,
        json!("openai|https://api.openai.com/v1|text-embedding-3-small")
    );
    // Live counts exclude the trashed task (1 task + 1 note + 1 person + 1 committee + 1 decision + 1 kpi = 6).
    assert_eq!(overview.semantic_search.total_eligible_records, 6);
    assert!(overview.semantic_search.estimated_backfill_micros.is_some());

    // Pause, resume, and clear index work and are audited.
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({ "action": "pause" }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(settings_actions::get("ai.semantic_indexing_paused").await?, json!(true));

    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({ "action": "resume" }))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        settings_actions::get("ai.semantic_indexing_paused").await?,
        json!(false)
    );

    app.delete(route!(ai_semantic_search::destroy)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors()
        .assert_session_has("inertia.flash_data.semantic_index_cleared", true);

    // Switching to a different model on the same provider also requires renewed approval (triggers re-indexing).
    app.put(route!(handler::update, "embedding_primary")?)
        .from("/")
        .acting_as(&admin)
        .form([("provider", "openai"), ("model", "text-embedding-3-large")])
        .await
        .assert_redirect_back_without_errors();
    let after_model_switch = ai_actions::overview().await?;
    assert!(after_model_switch.semantic_search.enabled);
    assert!(after_model_switch.semantic_search.needs_reapproval);

    // Switching embedding provider destination also requires renewed approval.
    save(
        &app,
        &admin,
        "embedding_primary",
        &[
            ("provider", "openrouter"),
            ("model", "openai/text-embedding-3-small"),
            ("api_key", "sk-or-embed-key"),
        ],
    )
    .await?;
    let after_switch = ai_actions::overview().await?;
    assert!(after_switch.semantic_search.enabled);
    assert!(after_switch.semantic_search.needs_reapproval);

    // Renewing approval updates approved_destination and clears needs_reapproval.
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({ "action": "enable" }))
        .await
        .assert_redirect_back_without_errors();
    let after_renew = ai_actions::overview().await?;
    assert!(!after_renew.semantic_search.needs_reapproval);
    assert_eq!(
        settings_actions::get("ai.semantic_approved_destination").await?,
        json!("openrouter|https://openrouter.ai/api/v1|openai/text-embedding-3-small")
    );

    // Removing the embedding slot disables semantic search and clears approved destination.
    app.delete(route!(handler::destroy, "embedding_primary")?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(settings_actions::get("ai.semantic_search_enabled").await?, json!(false));
    assert_eq!(
        settings_actions::get("ai.semantic_approved_destination").await?,
        serde_json::Value::Null
    );

    Ok(())
}

#[laravel::test]
async fn ai_b15_provider_model_lists_classify_embedding_models_and_openrouter_pricing(
    app: Application,
) -> laravel::Result<()> {
    let _lists = client::fake()
        .with(
            "api.openai.com/v1/models",
            json!({
                "data": [
                    { "id": "text-embedding-3-small" },
                    { "id": "text-embedding-ada-002" },
                    { "id": "gpt-4o-mini" }
                ]
            }),
        )
        .with(
            "generativelanguage.googleapis.com/v1beta/models*",
            json!({
                "models": [
                    {
                        "name": "models/gemini-embedding-001",
                        "displayName": "Gemini Embedding 001",
                        "supportedGenerationMethods": ["embedContent"]
                    }
                ]
            }),
        )
        .with("openrouter.ai/api/v1/key", json!({}))
        .with(
            "openrouter.ai/api/v1/models",
            json!({
                "data": [
                    {
                        "id": "custom/multilingual-embed",
                        "name": "Custom Multilingual Embed",
                        "architecture": { "output_modalities": ["embeddings"] },
                        "pricing": { "prompt": "0.00000005", "completion": "0" }
                    }
                ]
            }),
        );

    let admin = User::factory().admin().create().await?;
    for (provider, key) in [
        ("openai", "sk-openai-list"),
        ("gemini", "gm-gemini-list"),
        ("openrouter", "sk-or-list"),
    ] {
        app.put(route!(ai_connections::update, provider)?)
            .from("/")
            .acting_as(&admin)
            .form([("api_key", key)])
            .await
            .assert_redirect_back_without_errors();
    }

    let overview = ai_actions::overview().await?;
    let embeddings: Vec<_> = overview
        .catalog
        .iter()
        .filter(|entry| entry.modality == AiModality::Embedding)
        .collect();

    assert!(
        embeddings
            .iter()
            .any(|entry| entry.provider == AiProviderKind::Openai && entry.model == "text-embedding-3-small")
    );
    assert!(
        !embeddings
            .iter()
            .any(|entry| entry.provider == AiProviderKind::Openai && entry.model == "text-embedding-ada-002"),
        "legacy ada-002 rejects 1,024-dim truncation and must not be listed"
    );
    assert!(
        embeddings
            .iter()
            .any(|entry| entry.provider == AiProviderKind::Gemini && entry.model == "gemini-embedding-001")
    );

    let openrouter_embed = embeddings
        .iter()
        .find(|entry| entry.provider == AiProviderKind::Openrouter && entry.model == "custom/multilingual-embed")
        .expect("OpenRouter embedding model parsed");
    assert!(!openrouter_embed.estimated_price);
    assert_eq!(
        openrouter_embed.pricing,
        ModelPricing::EmbeddingTokens {
            input_micros_per_million: 50_000,
        }
    );

    Ok(())
}

#[laravel::test]
async fn ai_b21_only_an_administrator_is_sent_the_months_spending_while_ai_is_on(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("nav.ai_budget", None::<String>);

    set_setting(&app, &admin, "ai.enabled", json!(true)).await?;
    budget::reserve(ReservationRequest {
        actor_id: None,
        capability: "note_plan".into(),
        source_type: None,
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: "openai".into(),
        model: "gpt-4o-mini".into(),
        destination_kind: "cloud".into(),
        destination_label: "OpenAI".into(),
        max_cost_micros: Some(850_000),
    })
    .await?
    .expect("the call fits the limit");

    app.get(route!(home::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("nav.ai_budget.used_micros", 850_000)
        .equals("nav.ai_budget.limit_micros", 50_000_000)
        .equals("nav.ai_budget.approaching_limit", false);

    set_setting(&app, &admin, "ai.monthly_budget_micros", json!(null)).await?;

    app.get(route!(home::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("nav.ai_budget.limit_micros", None::<u64>)
        .equals("nav.ai_budget.limit_reached", false);

    set_setting(&app, &admin, "ai.monthly_budget_micros", json!(1_000_000)).await?;

    app.get(route!(home::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("nav.ai_budget.limit_micros", 1_000_000)
        .equals("nav.ai_budget.approaching_limit", true)
        .equals("nav.ai_budget.limit_reached", false);

    app.get(route!(home::show)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("nav.ai_budget", None::<String>);

    Ok(())
}

#[laravel::test]
async fn ai_b02_a_real_elevenlabs_key_without_permissions_is_not_called_wrong(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    for (status, reason, told) in [
        (401, "invalid_api_key", "auth"),
        (401, "missing_permissions", "key_permissions"),
        (403, "insufficient_permissions", "key_permissions"),
    ] {
        let _provider = client::fake().with(
            "api.elevenlabs.io/v1/models",
            client::response()
                .status(status)
                .body(json!({ "detail": { "status": reason } }).to_string()),
        );
        app.put(route!(ai_connections::update, "elevenlabs")?)
            .from("/")
            .acting_as(&admin)
            .form([("api_key", "el-key")])
            .await
            .assert_invalid_messages(&[("api_key", told)]);
    }

    Ok(())
}
