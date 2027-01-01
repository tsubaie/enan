use laravel::auth::{Authenticate, RequireScopes};
use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;

use crate::actions::mobile::SCOPE;
use crate::http::handlers::{
    api_committees, api_decisions, api_home, api_kpis, api_notes, api_notification_read_all, api_notification_reads,
    api_notifications, api_people, api_task_completions, api_task_promotions, api_task_reopenings,
    api_task_restorations, api_tasks, app_tokens, assignees, assistant_call_connections, assistant_call_tools,
    assistant_calls, assistant_messages, assistant_panel, assistant_proposal_applications, assistant_proposal_discards,
    assistant_temporary_messages, assistant_thread_archives, assistant_thread_trash, assistant_threads,
    assistant_turn_applications, device_browsers, device_phones, devices, me, voice_upload_chunks,
    voice_upload_commits, voice_upload_limits, voice_uploads, workspace,
};
use crate::http::middleware::{apply_workspace_settings, ensure_ai_enabled, name_mobile_app, refuse_inactive};

/// ADR 0077: what the web calls with its session and the phone with its token, under `/api/v1`.
pub fn routes(route: &mut Router) {
    route
        .get("/workspace", workspace::show)
        .middleware(Throttle::per_minute(60).bucket("api-workspace"));

    route
        .post("/tokens", app_tokens::store)
        .middleware(Throttle::per_minute(20).bucket("app-tokens"));

    let member = (
        Authenticate,
        RequireScopes::all([SCOPE]),
        refuse_inactive,
        Throttle::per_minute(600).bucket("api"),
        apply_workspace_settings,
        name_mobile_app,
    );

    route.middleware(member).group(|route| {
        route.delete("/tokens/current", app_tokens::destroy);
        route.get("/me", me::show);
        route.get("/home", api_home::show);
        route.get("/assignees", assignees::index);
        route.get("/tasks", api_tasks::index);
        route.post("/tasks", api_tasks::store);
        route.get("/tasks/{task}", api_tasks::show);
        route.patch("/tasks/{task}", api_tasks::update);
        route.delete("/tasks/{task}", api_tasks::destroy);
        route.post("/tasks/{task}/completion", api_task_completions::store);
        route.delete("/tasks/{task}/completion", api_task_completions::destroy);
        route.post("/tasks/{task}/reopening", api_task_reopenings::store);
        route.post("/tasks/{task}/restoration", api_task_restorations::store);
        route.post("/tasks/{task}/promotion", api_task_promotions::store);

        route.get("/notes", api_notes::index);
        route.get("/notes/{note}", api_notes::show);
        route.get("/kpis", api_kpis::index);
        route.get("/kpis/{kpi}", api_kpis::show);
        route.get("/committees", api_committees::index);
        route.get("/committees/{committee}", api_committees::show);
        route.get("/decisions/{committee_decision}", api_decisions::show);
        route.patch("/decisions/{committee_decision}", api_decisions::update);
        route.get("/people", api_people::index);
        route.get("/people/{person}", api_people::show);

        route.get("/notifications", api_notifications::index);
        route.post("/notifications/read-all", api_notification_read_all::store);
        route.post("/notifications/{notification}/read", api_notification_reads::store);

        route.get("/devices", devices::index);
        route.delete("/devices", devices::destroy);
        route.delete("/devices/browsers/{session}", device_browsers::destroy);
        route.delete("/devices/phones/{phone}", device_phones::destroy);

        // ASST-B01..B07: kept outside `ensure_ai_enabled` so direct requests while disabled receive the localized disabled message.
        route.get("/assistant/panel", assistant_panel::show);
        route.get("/assistant/threads", assistant_threads::index);
        route
            .post("/assistant/threads", assistant_threads::store)
            .middleware(Throttle::per_minute(30).bucket("assistant-thread-create"));
        route.get("/assistant/threads/{assistant_thread}", assistant_threads::show);
        route.patch("/assistant/threads/{assistant_thread}", assistant_threads::update);
        route.delete("/assistant/threads/{assistant_thread}", assistant_threads::destroy);
        route.post(
            "/assistant/threads/{assistant_thread}/archive",
            assistant_thread_archives::store,
        );
        route.delete(
            "/assistant/threads/{assistant_thread}/archive",
            assistant_thread_archives::destroy,
        );
        route.post(
            "/assistant/threads/{assistant_thread}/restore",
            assistant_thread_trash::store,
        );
        route.delete(
            "/assistant/threads/{assistant_thread}/trash",
            assistant_thread_trash::destroy,
        );
        route
            .post(
                "/assistant/threads/{assistant_thread}/messages",
                assistant_messages::store,
            )
            .middleware(Throttle::per_minute(30).bucket("assistant-chat"));
        route
            .post("/assistant/temporary/messages", assistant_temporary_messages::store)
            .middleware(Throttle::per_minute(30).bucket("assistant-chat"));
        // ASST-C07..C10: voice calls. The sound goes between the browser and the voice service; everything else comes here.
        route
            .post("/assistant/threads/{assistant_thread}/calls", assistant_calls::store)
            .middleware(Throttle::per_minute(10).bucket("assistant-call"));
        route.patch("/assistant/calls/{assistant_call}", assistant_calls::update);
        route.delete("/assistant/calls/{assistant_call}", assistant_calls::destroy);
        route
            .post(
                "/assistant/calls/{assistant_call}/connection",
                assistant_call_connections::store,
            )
            .middleware(Throttle::per_minute(10).bucket("assistant-call"));
        route
            .post("/assistant/calls/{assistant_call}/tools", assistant_call_tools::store)
            .middleware(Throttle::per_minute(60).bucket("assistant-call-tools"));
        route.post(
            "/assistant/proposals/{assistant_proposal}/apply",
            assistant_proposal_applications::store,
        );
        route.post(
            "/assistant/proposals/{assistant_proposal}/discard",
            assistant_proposal_discards::store,
        );
        route.post(
            "/assistant/proposals/{assistant_proposal}/undo",
            assistant_proposal_applications::destroy,
        );
        route.post(
            "/assistant/turns/{assistant_turn}/proposals/apply-all",
            assistant_turn_applications::store,
        );

        route.middleware(ensure_ai_enabled).group(|route| {
            // VOICE-B02..VOICE-B09: resumable chunked voice upload.
            route.get("/voice-uploads/limits", voice_upload_limits::show);
            route
                .post("/voice-uploads", voice_uploads::store)
                .middleware(Throttle::per_minute(20).bucket("voice-upload-open"));
            route
                .put(
                    "/voice-uploads/{voice_upload}/chunks/{seq}",
                    voice_upload_chunks::update,
                )
                .middleware(LimitBody::megabytes(26))
                .middleware(Throttle::per_minute(240).bucket("voice-upload-chunk"));
            route.get("/voice-uploads/{voice_upload}", voice_uploads::show);
            route
                .post("/voice-uploads/{voice_upload}/commit", voice_upload_commits::store)
                .middleware(Throttle::per_minute(20).bucket("voice-upload-commit"));
            route.delete("/voice-uploads/{voice_upload}", voice_uploads::destroy);
        });
    });
}
