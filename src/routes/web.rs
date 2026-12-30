use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequirePassword};
use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    account, account_connections, account_emails, account_other_sessions, account_passwords, account_preferences,
    account_sessions, account_two_factor, account_two_factor_confirmations, account_two_factor_recovery_code_reveals,
    account_two_factor_recovery_codes, admin_overview, ai_connections, ai_proposal_commits, ai_proposals,
    ai_run_reconciliations, ai_semantic_search, ai_settings, ai_status, ai_tests, assistant,
    assistant_call_connections, assistant_call_tools, assistant_calls, assistant_messages, assistant_panel,
    assistant_proposal_applications, assistant_proposal_discards, assistant_settings, assistant_temporary_messages,
    assistant_thread_archives, assistant_thread_trash, assistant_threads, assistant_turn_applications,
    assistant_voice_previews, audit_entries, backup_downloads, backups, connector_settings, exports, fonts,
    google_settings, google_sign_ins, health, job_retries, jobs, mail_settings, mail_tests, note_settings,
    oauth_consents, password_confirmations, recovery, settings, sign_in_methods, task_settings, two_factor_challenges,
    update_checks, update_statuses, updates, user_password_resets, user_people, users, voice_capture_audio,
    voice_capture_plans, voice_capture_retries, voice_captures, voice_inbox, voice_upload_chunks, voice_upload_commits,
    voice_upload_limits, voice_uploads, workspace_setup,
};
use crate::http::handlers::{
    code_logins, comment_likes, comment_pins, comments, committee_decision_tasks, committee_decisions,
    committee_members, committee_orders, committee_restorations, committee_tasks, committees, home, locale,
    login_codes, note_ai_improvement_previews, note_ai_improvements, note_ai_proposals, note_archives,
    note_bulk_archives, note_bulk_tags, note_checklist_items, note_deletions, note_exports, note_people,
    note_restorations, note_tasks, notes, people, person_deletions, person_restorations, person_users, recent_searches,
    search, sessions, task_closures, task_completions, task_deletions, task_groups, task_promotions, task_reopenings,
    task_restorations, task_snoozes, task_subtask_orders, tasks,
};
use crate::http::handlers::{
    kpi_orders, kpi_readings, kpi_restorations, kpi_targets, kpis, notification_read_all, notification_reads,
    notification_settings, notifications, objective_orders, objectives,
};
use crate::http::middleware::{ensure_active, ensure_ai_enabled, ensure_mcp_enabled};

pub fn routes(route: &mut Router) {
    route.put("/locale", locale::update);
    route.get("/fonts/{file}", fonts::show);
    route.get("/health", health::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route
            .post("/login", sessions::store)
            .middleware(Throttle::per_minute(10).bucket("login"));
        route.get("/login/code", login_codes::create);
        route
            .post("/login/code", login_codes::store)
            .middleware(Throttle::per_minute(10).bucket("login-code"));
        route
            .post("/login/code/sign-in", code_logins::store)
            .middleware(Throttle::per_minute(10).bucket("code-login"));

        // Setup, recovery and Google sign-in: the ways in beside the password and the code.
        route.get("/setup", workspace_setup::create);
        route
            .post("/setup", workspace_setup::store)
            .middleware(Throttle::per_minute(10).bucket("setup"));
        route.get("/recovery", recovery::create);
        route
            .post("/recovery", recovery::store)
            .middleware(Throttle::per_minute(10).bucket("recovery"));
        route.get("/auth/google/redirect", google_sign_ins::create);
        route.get("/auth/google/callback", google_sign_ins::show);
        route.get("/two-factor-challenge", two_factor_challenges::create);
        route
            .post("/two-factor-challenge", two_factor_challenges::store)
            .middleware(Throttle::per_minute(10).bucket("two-factor-challenge"));
    });

    route.middleware((Authenticate, ensure_active)).group(|route| {
        route.get("/", home::show);
        route.get("/search", search::index);
        route.get("/search/recent", recent_searches::index);
        route.get("/tasks", tasks::index);
        route.post("/tasks", tasks::store);
        route.patch("/tasks/{task}", tasks::update);
        route.delete("/tasks/{task}", tasks::destroy);
        route.post("/tasks/{task}/restoration", task_restorations::store);
        route.post("/tasks/{task}/completion", task_completions::store);
        route.delete("/tasks/{task}/completion", task_completions::destroy);
        route.post("/tasks/{task}/reopening", task_reopenings::store);
        route.post("/tasks/{task}/closure", task_closures::store);
        route.delete("/tasks/{task}/closure", task_closures::destroy);
        route.post("/tasks/{task}/snooze", task_snoozes::store);
        route.delete("/tasks/{task}/snooze", task_snoozes::destroy);
        route.post("/tasks/{task}/promotion", task_promotions::store);
        route.put("/tasks/{task}/subtask-order", task_subtask_orders::update);
        route.post("/tasks/groups", task_groups::store);
        route.post("/tasks/deletions", task_deletions::store);
        route.delete("/tasks/deletions/{op}", task_deletions::destroy);
        route.get("/people", people::index);
        route.post("/people", people::store);
        route.post("/people/deletions", person_deletions::store);
        route.delete("/people/deletions/{op}", person_deletions::destroy);
        route.patch("/people/{person}", people::update);
        route.delete("/people/{person}", people::destroy);
        route.post("/people/{person}/restoration", person_restorations::store);
        route.post("/people/{person}/user", person_users::store);
        route.get("/notes", notes::index);
        route.post("/notes", notes::store);
        route.post("/notes/deletions", note_deletions::store);
        route.delete("/notes/deletions/{op}", note_deletions::destroy);
        route.post("/notes/archives", note_bulk_archives::store);
        route.post("/notes/tags", note_bulk_tags::store);
        route.patch("/notes/{note}", notes::update);
        route.delete("/notes/{note}", notes::destroy);
        route.post("/notes/{note}/restoration", note_restorations::store);
        route.post("/notes/{note}/archive", note_archives::store);
        route.delete("/notes/{note}/archive", note_archives::destroy);
        route.patch("/notes/{note}/checklist-items/{index}", note_checklist_items::update);
        route.get("/notes/{note}/exports/{format}", note_exports::show);
        route.post("/notes/{note}/people", note_people::store);
        route.post("/notes/{note}/tasks", note_tasks::store);
        route.put("/notes/{note}/tasks/{task}", note_tasks::update);
        route.delete("/notes/{note}/tasks/{task}", note_tasks::destroy);
        route.get("/committees", committees::index);
        route.post("/committees", committees::store);
        route.put("/committees/order", committee_orders::update);
        route.patch("/committees/{committee}", committees::update);
        route.delete("/committees/{committee}", committees::destroy);
        route.post("/committees/{committee}/restoration", committee_restorations::store);
        route.post("/committees/{committee}/members", committee_members::store);
        route.patch("/committees/{committee}/members/{member}", committee_members::update);
        route.delete("/committees/{committee}/members/{member}", committee_members::destroy);
        route.post("/committees/{committee}/decisions", committee_decisions::store);
        route.patch(
            "/committees/{committee}/decisions/{decision}",
            committee_decisions::update,
        );
        route.delete(
            "/committees/{committee}/decisions/{decision}",
            committee_decisions::destroy,
        );
        route.post(
            "/committees/{committee}/decisions/{decision}/tasks",
            committee_decision_tasks::store,
        );
        route.post("/committees/{committee}/tasks", committee_tasks::store);
        route.get("/kpis", kpis::index);
        route.post("/kpis", kpis::store);
        route.put("/kpis/order", kpi_orders::update);
        route.patch("/kpis/{kpi}", kpis::update);
        route.delete("/kpis/{kpi}", kpis::destroy);
        route.post("/kpis/{kpi}/restoration", kpi_restorations::store);
        route.post("/kpis/{kpi}/readings", kpi_readings::store);
        route.patch("/kpis/{kpi}/readings/{reading}", kpi_readings::update);
        route.delete("/kpis/{kpi}/readings/{reading}", kpi_readings::destroy);
        route.put("/kpis/{kpi}/targets", kpi_targets::update);
        route.post("/comments", comments::store);
        route.delete("/comments/{comment}", comments::destroy);
        route.post("/comments/{comment}/like", comment_likes::store);
        route.delete("/comments/{comment}/like", comment_likes::destroy);
        route.post("/comments/{comment}/pin", comment_pins::store);
        route.delete("/comments/{comment}/pin", comment_pins::destroy);
        route.get("/notifications", notifications::index);
        route.post("/notifications/read-all", notification_read_all::store);
        route.post("/notifications/{notification}/read", notification_reads::store);
        route.delete("/logout", sessions::destroy);

        // The member's own account, and Administration: one area in the shell, each page its own
        // resource, each guarded by its own administrator-only policy.
        route.get("/account", account::show);
        route.patch("/account", account::update);
        route.put("/account/email", account_emails::update);
        route.put("/account/password", account_passwords::update);
        route.put("/account/preferences", account_preferences::update);
        route.delete("/account/sessions", account_other_sessions::destroy);
        route.delete("/account/sessions/{session}", account_sessions::destroy);

        // Recent password confirmation (15-minute window) sits behind active-account auth and outside
        // the `RequirePassword` group it unlocks.
        route.get("/confirm-password", password_confirmations::create);
        route
            .post("/confirm-password", password_confirmations::store)
            .middleware(Throttle::per_minute(10).bucket("confirm-password"));

        route.middleware(RequirePassword::within(15.minutes())).group(|route| {
            route.get("/account/two-factor", account_two_factor::show);
            route.post("/account/two-factor", account_two_factor::store);
            route.post("/account/two-factor/confirm", account_two_factor_confirmations::store);
            route.post(
                "/account/two-factor/recovery-codes",
                account_two_factor_recovery_codes::store,
            );
            route.post(
                "/account/two-factor/recovery-codes/reveal",
                account_two_factor_recovery_code_reveals::store,
            );
            route.delete("/account/two-factor", account_two_factor::destroy);
        });

        route.middleware(ensure_mcp_enabled).group(|route| {
            route.get("/account/connections", account_connections::index);
            route.delete("/account/connections/{o_auth_grant}", account_connections::destroy);
            route.get("/oauth/authorize", oauth_consents::show);
            route.post("/oauth/authorize", oauth_consents::store);
        });

        // ASST-B01..B07: Executive Assistant full view and JSON/SSE endpoints.
        // Kept outside `ensure_ai_enabled` so direct requests while disabled receive the localized disabled message.
        route.get("/assistant", assistant::index);
        route.get("/assistant/{assistant_thread}", assistant::show);
        route.get("/api/v1/assistant/panel", assistant_panel::show);
        route.get("/api/v1/assistant/threads", assistant_threads::index);
        route
            .post("/api/v1/assistant/threads", assistant_threads::store)
            .middleware(Throttle::per_minute(30).bucket("assistant-thread-create"));
        route.get("/api/v1/assistant/threads/{assistant_thread}", assistant_threads::show);
        route.patch(
            "/api/v1/assistant/threads/{assistant_thread}",
            assistant_threads::update,
        );
        route.delete(
            "/api/v1/assistant/threads/{assistant_thread}",
            assistant_threads::destroy,
        );
        route.post(
            "/api/v1/assistant/threads/{assistant_thread}/archive",
            assistant_thread_archives::store,
        );
        route.delete(
            "/api/v1/assistant/threads/{assistant_thread}/archive",
            assistant_thread_archives::destroy,
        );
        route.post(
            "/api/v1/assistant/threads/{assistant_thread}/restore",
            assistant_thread_trash::store,
        );
        route.delete(
            "/api/v1/assistant/threads/{assistant_thread}/trash",
            assistant_thread_trash::destroy,
        );
        route
            .post(
                "/api/v1/assistant/threads/{assistant_thread}/messages",
                assistant_messages::store,
            )
            .middleware(Throttle::per_minute(30).bucket("assistant-chat"));
        route
            .post(
                "/api/v1/assistant/temporary/messages",
                assistant_temporary_messages::store,
            )
            .middleware(Throttle::per_minute(30).bucket("assistant-chat"));
        // ASST-C07..C10: voice calls. The sound goes between the browser and the voice service; everything else comes here.
        route
            .post(
                "/api/v1/assistant/threads/{assistant_thread}/calls",
                assistant_calls::store,
            )
            .middleware(Throttle::per_minute(10).bucket("assistant-call"));
        route.patch("/api/v1/assistant/calls/{assistant_call}", assistant_calls::update);
        route.delete("/api/v1/assistant/calls/{assistant_call}", assistant_calls::destroy);
        route
            .post(
                "/api/v1/assistant/calls/{assistant_call}/connection",
                assistant_call_connections::store,
            )
            .middleware(Throttle::per_minute(10).bucket("assistant-call"));
        route
            .post(
                "/api/v1/assistant/calls/{assistant_call}/tools",
                assistant_call_tools::store,
            )
            .middleware(Throttle::per_minute(60).bucket("assistant-call-tools"));
        route.post(
            "/api/v1/assistant/proposals/{assistant_proposal}/apply",
            assistant_proposal_applications::store,
        );
        route.post(
            "/api/v1/assistant/proposals/{assistant_proposal}/discard",
            assistant_proposal_discards::store,
        );
        route.post(
            "/api/v1/assistant/proposals/{assistant_proposal}/undo",
            assistant_proposal_applications::destroy,
        );
        route.post(
            "/api/v1/assistant/turns/{assistant_turn}/proposals/apply-all",
            assistant_turn_applications::store,
        );

        route.middleware(ensure_ai_enabled).group(|route| {
            route.get("/ai/status", ai_status::show);
            route
                .post("/notes/{note}/ai/improvements", note_ai_improvements::store)
                .middleware(Throttle::per_minute(15).bucket("ai-note-improve"));
            route.put("/notes/{note}/ai/improvements", note_ai_improvements::update);
            route.post(
                "/notes/{note}/ai/improvement-previews",
                note_ai_improvement_previews::store,
            );
            route.get("/notes/{note}/ai/proposals", note_ai_proposals::index);
            route
                .post("/notes/{note}/ai/proposals", note_ai_proposals::store)
                .middleware(Throttle::per_minute(15).bucket("ai-note-plan"));
            route.post("/ai/proposals/commits", ai_proposal_commits::store);
            route.delete("/ai/proposals/{ai_proposal}", ai_proposals::destroy);

            // VOICE-B02..VOICE-B09: resumable chunked voice upload, private transcription, and personal /voice inbox.
            route.get("/voice", voice_inbox::index);
            route.get("/api/v1/voice-uploads/limits", voice_upload_limits::show);
            route
                .post("/api/v1/voice-uploads", voice_uploads::store)
                .middleware(Throttle::per_minute(20).bucket("voice-upload-open"));
            route
                .put(
                    "/api/v1/voice-uploads/{voice_upload}/chunks/{seq}",
                    voice_upload_chunks::update,
                )
                .middleware(LimitBody::megabytes(26))
                .middleware(Throttle::per_minute(240).bucket("voice-upload-chunk"));
            route.get("/api/v1/voice-uploads/{voice_upload}", voice_uploads::show);
            route
                .post(
                    "/api/v1/voice-uploads/{voice_upload}/commit",
                    voice_upload_commits::store,
                )
                .middleware(Throttle::per_minute(20).bucket("voice-upload-commit"));
            route.delete("/api/v1/voice-uploads/{voice_upload}", voice_uploads::destroy);
            route.get("/voice/captures/{voice_capture}", voice_captures::show);
            route.delete("/voice/captures/{voice_capture}", voice_captures::destroy);
            route.get("/voice/captures/{voice_capture}/audio", voice_capture_audio::show);
            route
                .post("/voice/captures/{voice_capture}/retry", voice_capture_retries::store)
                .middleware(Throttle::per_minute(10).bucket("voice-capture-retry"));
            route
                .post("/voice/captures/{voice_capture}/plans", voice_capture_plans::store)
                .middleware(Throttle::per_minute(15).bucket("voice-capture-plan"));
        });

        route.prefix("/admin").group(|route| {
            route.get("/", admin_overview::show);
            route.get("/objectives", objectives::index);
            route.post("/objectives", objectives::store);
            route.put("/objectives/order", objective_orders::update);
            route.patch("/objectives/{objective}", objectives::update);
            route.delete("/objectives/{objective}", objectives::destroy);
            route.get("/users", users::index);
            route.post("/users", users::store);
            route.patch("/users/{user}", users::update);
            route.post("/users/{user}/password-reset", user_password_resets::store);
            route.put("/users/{user}/person", user_people::update);
            route.get("/settings", settings::index);
            route.patch("/settings", settings::update);
            route.get("/tasks", task_settings::show);
            route.get("/notes", note_settings::show);
            route.get("/signin", sign_in_methods::show);
            route.put("/signin", sign_in_methods::update);
            route.put("/signin/google", google_settings::update);
            route.delete("/signin/google", google_settings::destroy);
            route.get("/notifications", notification_settings::show);
            route.get("/connector", connector_settings::show);
            route.get("/ai", ai_settings::show);
            route.get("/assistant", assistant_settings::show);
            route
                .post("/assistant/voice-previews", assistant_voice_previews::store)
                .middleware(Throttle::per_minute(20).bucket("voice-preview"));
            route
                .put("/ai/providers/{provider}", ai_connections::update)
                .middleware(Throttle::per_minute(10).bucket("ai-connect"));
            route.delete("/ai/providers/{provider}", ai_connections::destroy);
            route.put("/ai/models/{slot}", ai_settings::update);
            route.delete("/ai/models/{slot}", ai_settings::destroy);
            route
                .post("/ai/models/{slot}/test", ai_tests::store)
                .middleware(Throttle::per_minute(5).bucket("ai-test"));
            route.post("/ai/runs/{run}/reconcile", ai_run_reconciliations::store);
            route.put("/ai/semantic-search", ai_semantic_search::update);
            route.delete("/ai/semantic-search/index", ai_semantic_search::destroy);
            route.get("/mail", mail_settings::show);
            route.put("/mail", mail_settings::update);
            route.delete("/mail", mail_settings::destroy);
            route
                .post("/mail/test", mail_tests::store)
                .middleware(Throttle::per_minute(5).bucket("mail-test"));
            route.get("/backups", backups::index);
            route.post("/backups", backups::store);
            route.delete("/backups/{backup}", backups::destroy);
            route.get("/backups/{backup}/download", backup_downloads::show);
            route.get("/export", exports::show);
            route.get("/jobs", jobs::index);
            route.post("/jobs/{job}/retry", job_retries::store);
            route.get("/audit", audit_entries::index);
            route.get("/updates", updates::index);
            route.post("/updates", updates::store);
            route.get("/updates/status", update_statuses::show);
            route.post("/updates/check", update_checks::store);
        });
    });

    route.fallback(async || laravel::abort(404));
}
