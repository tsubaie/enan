use app::actions::settings as settings_actions;
use app::ai::agents::NoteImproverAgent;
use app::http::handlers::{
    ai_connections, ai_settings as admin_ai_handler, note_ai_improvement_previews, note_ai_improvements, sessions,
};
use app::models::{AiRun, AuditEntry, Note, Person, User};
use laravel::ai::Agent;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

async fn configure_ai_text(app: &Application, admin: &User) -> laravel::Result<()> {
    let _lists = client::fake();
    app.put(route!(ai_connections::update, "openrouter")?)
        .from("/")
        .acting_as(admin)
        .form([("api_key", "sk-or-note-improve-test")])
        .await
        .assert_redirect_back_without_errors();
    app.put(route!(admin_ai_handler::update, "text_primary")?)
        .from("/")
        .acting_as(admin)
        .form([("provider", "openrouter"), ("model", "anthropic/claude-sonnet-4.6")])
        .await
        .assert_redirect_back_without_errors();
    assert!(
        settings_actions::update(admin, "ai.enabled", &json!(true))
            .await?
            .is_ok()
    );

    Ok(())
}

#[laravel::test]
async fn ai_b01_b05_note_improvement_routes_return_404_when_ai_off_or_excluded_and_hidden_notes_404(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let creator = User::factory().scoped().create().await?;
    let stranger = User::factory().scoped().create().await?;

    let note = create!(Note::factory().titled("Private draft").written("Bullet one") {
        created_by: creator.id,
        updated_by: creator.id,
    })
    .await?;

    // Guest JSON request gets 401; guest browser form request redirects to login.
    app.post(route!(note_ai_improvements::store, &note)?)
        .json(json!({ "revision": note.revision, "preset": "minutes" }))
        .await
        .assert_status(401);
    app.post(route!(note_ai_improvements::store, &note)?)
        .form([("revision", "1"), ("preset", "minutes")])
        .await
        .assert_redirect_to(route!(sessions::create)?);

    // AI off by default: all three endpoints return 404.
    app.post(route!(note_ai_improvements::store, &note)?)
        .acting_as(&creator)
        .json(json!({ "revision": note.revision, "preset": "minutes" }))
        .await
        .assert_not_found();
    app.post(route!(note_ai_improvement_previews::store, &note)?)
        .acting_as(&creator)
        .json(json!({ "mode": "replace", "content": "Updated" }))
        .await
        .assert_not_found();
    app.put(route!(note_ai_improvements::update, &note)?)
        .acting_as(&creator)
        .json(json!({ "revision": note.revision, "mode": "replace", "content": "Updated" }))
        .await
        .assert_not_found();

    configure_ai_text(&app, &admin).await?;

    // Excluded by `ai.access = admins`: member still receives 404.
    assert!(
        settings_actions::update(&admin, "ai.access", &json!("admins"))
            .await?
            .is_ok()
    );
    app.post(route!(note_ai_improvements::store, &note)?)
        .acting_as(&creator)
        .json(json!({ "revision": note.revision, "preset": "minutes" }))
        .await
        .assert_not_found();

    // Re-open to everyone: stranger without access to the private note still gets 404 (ACCESS-I01, AI-B06).
    assert!(
        settings_actions::update(&admin, "ai.access", &json!("everyone"))
            .await?
            .is_ok()
    );
    app.post(route!(note_ai_improvements::store, &note)?)
        .acting_as(&stranger)
        .json(json!({ "revision": note.revision, "preset": "minutes" }))
        .await
        .assert_not_found();
    app.post(route!(note_ai_improvement_previews::store, &note)?)
        .acting_as(&stranger)
        .json(json!({ "mode": "replace", "content": "Injected" }))
        .await
        .assert_not_found();
    app.put(route!(note_ai_improvements::update, &note)?)
        .acting_as(&stranger)
        .json(json!({ "revision": note.revision, "mode": "replace", "content": "Injected" }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn ai_b05_streaming_reserves_budget_applies_replace_and_append_with_ai_via_and_rejects_stale_revision(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;

    let note = create!(Note::factory().titled("Weekly sync").written("We could approve budget next week") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;

    // Stale revision on stream is rejected before contacting the model.
    let fake_stale = NoteImproverAgent::fake().prevent_stray_prompts();
    app.post(route!(note_ai_improvements::store, &note)?)
        .acting_as(&admin)
        .json(json!({ "revision": note.revision + 5, "preset": "minutes" }))
        .await
        .assert_status(422);
    fake_stale.assert_not_prompted();
    drop(fake_stale);

    // Budget cap of 0 refuses paid generation before contacting the model.
    assert!(
        settings_actions::update(&admin, "ai.monthly_budget_micros", &json!(0))
            .await?
            .is_ok()
    );
    let fake_budget = NoteImproverAgent::fake().prevent_stray_prompts();
    app.post(route!(note_ai_improvements::store, &note)?)
        .acting_as(&admin)
        .json(json!({ "revision": note.revision, "preset": "minutes" }))
        .await
        .assert_status(422);
    fake_budget.assert_not_prompted();
    drop(fake_budget);

    // Restore budget and stream a meeting-minutes refinement.
    assert!(
        settings_actions::update(&admin, "ai.monthly_budget_micros", &json!(50_000_000))
            .await?
            .is_ok()
    );
    let improved = "## Proposals\n- Consider approving the budget next week.\n\n## Open Questions\n- Confirm owner.";
    let fake = NoteImproverAgent::fake().reply(improved).prevent_stray_prompts();

    let response = app
        .post(route!(note_ai_improvements::store, &note)?)
        .acting_as(&admin)
        .json(json!({ "revision": note.revision, "preset": "minutes" }))
        .await;
    response.assert_ok();
    let body = response.text();
    assert!(body.contains("event: finished"));
    assert!(body.contains("output_html"));
    assert!(body.contains("Consider approving the budget next week."));
    fake.assert_prompted_times(1);
    drop(fake);

    // Usage row is recorded and settled cleanly under `note_improve`.
    let run = AiRun::query()
        .filter(AiRun::capability.eq("note_improve") & AiRun::source_id.eq(note.id))
        .first()
        .await?
        .expect("settled note_improve run");
    assert_eq!(run.status, AiRun::STATUS_COMPLETED);
    assert_eq!(run.source_revision, Some(note.revision));
    assert!(run.settled_at.is_some());

    // Stale revision on apply is refused without modifying the note.
    app.put(route!(note_ai_improvements::update, &note)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({
            "revision": note.revision + 1,
            "mode": "replace",
            "content": improved,
        }))
        .await
        .assert_status(422);
    assert_eq!(
        Note::find_or_fail(note.id).await?.content.as_deref(),
        Some("We could approve budget next week")
    );

    // Apply (replace) saves at the matching revision and records `audit_log.via = "AI"`.
    app.put(route!(note_ai_improvements::update, &note)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({
            "revision": note.revision,
            "mode": "replace",
            "content": improved,
        }))
        .await
        .assert_redirect_back_without_errors();

    let after_replace = Note::find_or_fail(note.id).await?;
    assert_eq!(after_replace.revision, note.revision + 1);
    assert_eq!(after_replace.content.as_deref(), Some(improved));

    let audit = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(note.id) & AuditEntry::action.eq("note.content_changed"))
        .order_by(AuditEntry::id.desc())
        .first()
        .await?
        .expect("note content audit entry");
    assert_eq!(audit.via.as_deref(), Some("AI"));

    // Apply (append) preserves existing body and appends below it.
    app.put(route!(note_ai_improvements::update, &note)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({
            "revision": after_replace.revision,
            "mode": "append",
            "content": "## Summary\nBudget decision pending.",
        }))
        .await
        .assert_redirect_back_without_errors();

    let after_append = Note::find_or_fail(note.id).await?;
    assert_eq!(after_append.revision, after_replace.revision + 1);
    assert_eq!(
        after_append.content.as_deref(),
        Some(format!("{improved}\n\n## Summary\nBudget decision pending.").as_str())
    );

    Ok(())
}

#[laravel::test]
async fn ai_b06_participant_diff_longest_name_translation_confirmation_and_content_only_protection(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;

    let creator = User::factory().scoped().create().await?;
    let participant_user = User::factory().scoped().create().await?;

    let ali = Person::factory().named("Ali").create().await?;
    let ali_hassan = create!(Person::factory().named("Ali Hassan") {
        user_id: participant_user.id,
    })
    .await?;
    let sara = Person::factory().named("Sara").create().await?;

    // Create a note mentioning `@Ali Hassan` (longest-name match must NOT also match `Ali`).
    let note = create!(Note::factory().titled("Project plan").written("Review with @Ali Hassan") {
        created_by: creator.id,
        updated_by: creator.id,
    })
    .await?;
    note.people().sync([ali_hassan.id]).await?;

    // Preview endpoint resolves longest-name matches on the server (including translated text that drops `@Ali Hassan` and adds `@Sara`).
    app.post(route!(note_ai_improvement_previews::store, &note)?)
        .acting_as(&creator)
        .json(json!({
            "mode": "replace",
            "content": "مراجعة المشروع مع @Sara"
        }))
        .await
        .assert_ok()
        .assert_json_path("can_change_participants", json!(true))
        .assert_json_path("added.0.id", json!(sara.id))
        .assert_json_path("removed.0.id", json!(ali_hassan.id));

    // Ensuring `@Ali Hassan` stays does NOT falsely report `Ali` as added or removed.
    app.post(route!(note_ai_improvement_previews::store, &note)?)
        .acting_as(&creator)
        .json(json!({
            "mode": "replace",
            "content": "مراجعة المشروع مع @Ali Hassan"
        }))
        .await
        .assert_ok()
        .assert_json_path("added", json!([]))
        .assert_json_path("removed", json!([]));

    // Authorized creator cannot apply participant changes without explicit confirmation.
    app.put(route!(note_ai_improvements::update, &note)?)
        .acting_as(&creator)
        .json(json!({
            "revision": note.revision,
            "mode": "replace",
            "content": "Review with @Ali Hassan and @Sara",
            "confirm_participant_changes": false,
        }))
        .await
        .assert_status(422);

    // Content-only participant (`can_edit: false`) sees `can_change_participants: false` in preview.
    app.post(route!(note_ai_improvement_previews::store, &note)?)
        .acting_as(&participant_user)
        .json(json!({
            "mode": "replace",
            "content": "Review with @Ali Hassan and @Sara",
        }))
        .await
        .assert_ok()
        .assert_json_path("can_change_participants", json!(false))
        .assert_json_path("added.0.id", json!(sara.id));

    // Content-only participant attempting a direct HTTP apply that adds `@Sara` or `@Ali` is refused (403).
    app.put(route!(note_ai_improvements::update, &note)?)
        .acting_as(&participant_user)
        .json(json!({
            "revision": note.revision,
            "mode": "replace",
            "content": "Review with @Ali Hassan and @Sara",
            "confirm_participant_changes": true,
        }))
        .await
        .assert_status(403);
    app.put(route!(note_ai_improvements::update, &note)?)
        .acting_as(&participant_user)
        .json(json!({
            "revision": note.revision,
            "mode": "replace",
            "content": "Review with @Ali",
            "confirm_participant_changes": true,
        }))
        .await
        .assert_status(403);
    assert_eq!(
        Note::find_or_fail(note.id).await?.content.as_deref(),
        Some("Review with @Ali Hassan")
    );

    // Content-only participant CAN apply a refinement that preserves the exact participants.
    app.put(route!(note_ai_improvements::update, &note)?)
        .from("/")
        .acting_as(&participant_user)
        .json(json!({
            "revision": note.revision,
            "mode": "replace",
            "content": "Polished review with @Ali Hassan.",
            "confirm_participant_changes": false,
        }))
        .await
        .assert_redirect_back_without_errors();

    let updated = Note::find_or_fail(note.id).await?;
    assert_eq!(updated.content.as_deref(), Some("Polished review with @Ali Hassan."));

    // Authorized creator CAN add `@Sara` once explicitly confirmed, and `Ali` stays unlinked.
    app.put(route!(note_ai_improvements::update, &note)?)
        .from("/")
        .acting_as(&creator)
        .json(json!({
            "revision": updated.revision,
            "mode": "replace",
            "content": "Polished review with @Ali Hassan and @Sara.",
            "confirm_participant_changes": true,
        }))
        .await
        .assert_redirect_back_without_errors();

    let refreshed = Note::find_or_fail(note.id).await?;
    let linked: Vec<_> = refreshed.participants().query().pluck(Person::id).await?;
    assert!(linked.contains(&ali_hassan.id));
    assert!(linked.contains(&sara.id));
    assert!(!linked.contains(&ali.id));

    // NOTES-I04 + AI-B06: a trashed mentioned person stays surfaced in preview diffs so the UI
    // confirmation banner and server guard always agree.
    let trashed = Person::factory().named("Former Member").trashed().create().await?;
    let trashed_note = create!(Note::factory().titled("Legacy").written("History with @Former Member") {
        created_by: creator.id,
        updated_by: creator.id,
    })
    .await?;
    trashed_note.people().sync([trashed.id]).await?;

    app.post(route!(note_ai_improvement_previews::store, &trashed_note)?)
        .acting_as(&creator)
        .json(json!({
            "mode": "replace",
            "content": "History without mentions"
        }))
        .await
        .assert_ok()
        .assert_json_path("removed.0.id", json!(trashed.id));

    app.put(route!(note_ai_improvements::update, &trashed_note)?)
        .acting_as(&creator)
        .json(json!({
            "revision": trashed_note.revision,
            "mode": "replace",
            "content": "History without mentions",
            "confirm_participant_changes": false,
        }))
        .await
        .assert_status(422);

    app.put(route!(note_ai_improvements::update, &trashed_note)?)
        .from("/")
        .acting_as(&creator)
        .json(json!({
            "revision": trashed_note.revision,
            "mode": "replace",
            "content": "History without mentions",
            "confirm_participant_changes": true,
        }))
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

#[laravel::test]
async fn ai_b05_stream_error_settles_budget_and_append_enforces_max_length(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;

    let long_body = "a".repeat(49_990);
    let note = create!(Note::factory().titled("Long note") {
        content: Some(long_body),
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;

    // Stream error before output emits a safe `event: error` and settles `ai_runs` as `failed`.
    let fake_err = NoteImproverAgent::fake().prevent_stray_prompts();
    let response = app
        .post(route!(note_ai_improvements::store, &note)?)
        .acting_as(&admin)
        .json(json!({ "revision": note.revision, "preset": "summarize" }))
        .await;
    response.assert_ok();
    let body = response.text();
    assert!(body.contains("event: error"));
    assert!(!body.contains("event: finished"));
    drop(fake_err);

    let failed_run = AiRun::query()
        .filter(AiRun::capability.eq("note_improve") & AiRun::source_id.eq(note.id))
        .order_by(AiRun::created_at.desc())
        .first()
        .await?
        .expect("settled failed note_improve run");
    assert_eq!(failed_run.status, AiRun::STATUS_FAILED);
    assert!(failed_run.settled_at.is_some());

    // Append that pushes the combined note over 50,000 characters is rejected cleanly.
    app.put(route!(note_ai_improvements::update, &note)?)
        .acting_as(&admin)
        .json(json!({
            "revision": note.revision,
            "mode": "append",
            "content": "b".repeat(50),
        }))
        .await
        .assert_status(422)
        .assert_json_path("errors.content.0", json!("max_length"));
    assert_eq!(Note::find_or_fail(note.id).await?.revision, note.revision);

    Ok(())
}
