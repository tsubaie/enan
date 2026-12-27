use super::*;
use app::http::handlers::ai_semantic_search;

async fn setup(admin: &User) -> laravel::Result<(String, String)> {
    let profile = enable_semantic_search(admin).await?;
    let _http = client::fake()
        .with("openrouter.ai/api/v1/key", json!({ "data": {} }))
        .with("openrouter.ai/api/v1/models", json!({"data":[]}))
        .with("api.openai.com/v1/models", json!({"data":[]}));
    ai_settings::connect(
        admin,
        ConnectInput {
            provider: AiProviderKind::Openrouter,
            api_key: Some("synthetic-key".to_owned()),
            base_url: None,
        },
    )
    .await?
    .expect("verified");
    let info = ai_settings::overview().await?.semantic_search;
    assert!(!info.rerank_enabled);
    Ok((profile, info.rerank_target.expect("rerank destination")))
}

async fn candidate(owner: &User, profile: &str, title: &'static str, axis: usize) -> laravel::Result<Task> {
    let task = create!(Task::factory().titled(title){created_by:owner.id}).await?;
    db::table("task_embeddings")
        .insert(values! {
            task_id:task.id,embedding:Vector::from(basis_vec(axis)),embedding_profile:profile,
            source_revision:task.revision,content_hash:"d".repeat(64),embedded_at:laravel::now()
        })
        .await?;
    Ok(task)
}

#[laravel::test]
async fn search_b28_ai_b21_one_scoped_request_preserves_exact_and_accounts_for_cost(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let (profile, target) = setup(&admin).await?;
    let direct = candidate(&member, &profile, "Contract extension", 0).await?;
    let related = candidate(&member, &profile, "تمديد العقد", 1).await?;
    candidate(&admin, &profile, "Hidden contract details", 0).await?;
    candidate(&member, &profile, "Catering", 0).await?;
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({"action":"rerank","target":"wrong"}))
        .await
        .assert_invalid_messages(&[("semantic_search", "destination_changed")]);
    assert!(
        settings_actions::update(&admin, "ai.search_rerank_approval", &json!(target))
            .await?
            .is_err()
    );
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({"action":"rerank","target":target}))
        .await
        .assert_redirect_to("/");
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]);
    let _text = ai::fake().prevent_stray_prompts();
    let http = client::fake().with(
        "openrouter.ai/api/v1/rerank",
        json!({
            "results":[{"index":0,"relevance_score":0.19},{"index":1,"relevance_score":0.88}],
            "usage":{"cost":0.002}
        }),
    );
    for url in [
        "/search?q=contract+extension&mode=keyword",
        "/search?q=REF-135&mode=hybrid",
    ] {
        app.get(url).acting_as(&member).await.assert_ok();
    }
    http.assert_nothing_sent();
    let body = app
        .get("/search?q=contract+extension&mode=hybrid")
        .acting_as(&member)
        .await
        .assert_ok()
        .json();
    assert_eq!(body["reranked"], true, "{body}");
    assert_eq!(body["hits"].as_array().unwrap().len(), 2);
    assert_eq!(body["hits"][0]["id"], json!(direct.id));
    assert_eq!(body["hits"][1]["id"], json!(related.id));
    assert_eq!(body["hits"][1]["related"], true);
    http.assert_sent_count(1);
    http.assert_sent(|req| {
        let data = req.data();
        data["model"] == "cohere/rerank-4-fast"
            && data["query"] == "contract extension"
            && data["documents"] == json!(["Catering", "تمديد العقد"])
            && data["top_n"] == 2
            && !data.to_string().contains(&related.id.to_string())
    });
    let run = AiRun::query()
        .filter(AiRun::capability.eq("search_cohere_rerank"))
        .first()
        .await?
        .unwrap();
    assert_eq!(run.actual_micros, 2000);
    assert_eq!(run.status, "completed");
    Ok(())
}

#[laravel::test]
async fn search_b28_ai_b21_failure_uses_normal_cutoff_and_low_scores_can_be_empty(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let (profile, target) = setup(&admin).await?;
    ai_settings::approve_rerank(&admin, Some(&target)).await?.unwrap();
    let near = candidate(&admin, &profile, "Polar expeditions", 0).await?;
    candidate(&admin, &profile, "Piano lessons", 1).await?;
    let _vectors = ai::fake_embeddings()
        .reply([basis_vec(0)])
        .reply([basis_vec(0)])
        .reply([basis_vec(0)]);
    let _text = ai::fake().prevent_stray_prompts();
    {
        let http = client::fake().with(
            "openrouter.ai/api/v1/rerank",
            json!({"results":[{"index":1,"relevance_score":0.9},{"index":1,"relevance_score":0.99}]}),
        );
        let body = app
            .get("/search?q=polar+research")
            .acting_as(&admin)
            .await
            .assert_ok()
            .json();
        http.assert_sent_count(1);
        assert_eq!(body["hits"].as_array().unwrap().len(), 1);
        assert_eq!(body["hits"][0]["id"], json!(near.id));
        assert!(body.get("reranked").is_none());
    }
    {
        let http = client::fake().with(
            "openrouter.ai/api/v1/rerank",
            json!({"results":[{"index":0,"relevance_score":0.35},{"index":1,"relevance_score":0.15}]}),
        );
        let body = app
            .get("/search?q=highway+inspection")
            .acting_as(&admin)
            .await
            .assert_ok()
            .json();
        http.assert_sent_count(1);
        assert_eq!(body["hits"], json!([]));
        assert_eq!(body["reranked"], true);
    }
    let http = client::fake().with("openrouter.ai/api/v1/rerank", client::failed_connection());
    let body = app
        .get("/search?q=glacier+surveys")
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    http.assert_sent_count(1);
    assert_eq!(body["hits"][0]["id"], json!(near.id));
    assert_eq!(
        AiRun::query()
            .filter(AiRun::capability.eq("search_cohere_rerank") & AiRun::status.eq("uncertain"))
            .count()
            .await?,
        1
    );
    Ok(())
}

#[laravel::test]
async fn search_b28_ai_b21_revocation_prevents_sending_candidates_after_reservation(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let (profile, target) = setup(&admin).await?;
    ai_settings::approve_rerank(&admin, Some(&target)).await?.unwrap();
    candidate(&admin, &profile, "Board meeting", 1).await?;
    db::query!(
        "CREATE FUNCTION revoke_rerank() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN DELETE FROM settings WHERE key='ai.search_rerank_approval'; RETURN NEW; END $$"
    )
    .statement()
    .await?;
    db::query!(
        "CREATE TRIGGER revoke_rerank AFTER INSERT ON ai_runs FOR EACH ROW
        WHEN (NEW.capability='search_cohere_rerank') EXECUTE FUNCTION revoke_rerank()"
    )
    .statement()
    .await?;
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]);
    let http = client::fake();
    let body = app.get("/search?q=council").acting_as(&admin).await.assert_ok().json();
    http.assert_nothing_sent();
    assert_eq!(body["hits"], json!([]));
    assert_eq!(
        AiRun::query()
            .filter(AiRun::capability.eq("search_cohere_rerank") & AiRun::status.eq("cancelled"))
            .count()
            .await?,
        1
    );
    Ok(())
}

#[laravel::test]
async fn search_b28_ai_b21_caps_documents_and_rejects_over_budget_or_local_only(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let (profile, target) = setup(&admin).await?;
    settings_actions::update(&admin, "ai.local_only", &json!(true))
        .await?
        .unwrap();
    assert!(ai_settings::approve_rerank(&admin, Some(&target)).await?.is_err());
    settings_actions::update(&admin, "ai.local_only", &json!(false))
        .await?
        .unwrap();
    ai_settings::approve_rerank(&admin, Some(&target)).await?.unwrap();
    for _ in 0..15 {
        candidate(&admin, &profile, "Weather conditions", 1).await?;
    }
    let _vectors = ai::fake_embeddings()
        .reply([basis_vec(0)])
        .reply([basis_vec(0)])
        .reply([basis_vec(0)]);
    let response = (0..12)
        .map(|index| json!({"index":index,"relevance_score":0.1}))
        .collect::<Vec<_>>();
    let http = client::fake().with("openrouter.ai/api/v1/rerank", json!({"results":response}));
    settings_actions::update(&admin, "ai.monthly_budget_micros", &json!(1000))
        .await?
        .unwrap();
    app.get("/search?q=governance").acting_as(&admin).await.assert_ok();
    http.assert_nothing_sent();
    settings_actions::update(&admin, "ai.monthly_budget_micros", &json!(null))
        .await?
        .unwrap();
    let body = app
        .get("/search?q=utilities")
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(body["reranked"], true);
    http.assert_sent(|r| r.data()["documents"].as_array().unwrap().len() == 12);
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({"action":"stop_rerank"}))
        .await
        .assert_redirect_to("/");
    app.get("/search?q=shipping").acting_as(&admin).await.assert_ok();
    http.assert_sent_count(1);
    Ok(())
}
