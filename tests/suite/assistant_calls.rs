use app::actions::assistant_calls;
use app::ai::agents::{CallSummaryAgent, CallTakeaways};
use app::ai::{budget, realtime};
use app::jobs::EndAbandonedCalls;
use app::models::{AiRun, AssistantCall, AssistantTurn, AuditEntry, Kpi, Task, TaskStatus, User};
use app::support::locale::Locale;
use laravel::ai::Agent;
use laravel::http::client::{self, HttpFake, Request};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::assistant::{enable_assistant_chat_with_provider, set_setting};

const OFFER: &str = "v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\n";

/// The voice service as it answers a call and a hang-up.
fn voice_service() -> HttpFake {
    client::fake().with("api.openai.com/v1/realtime/calls/*", 200).with(
        "api.openai.com/v1/realtime/calls",
        client::response()
            .status(201)
            .header("location", "/v1/realtime/calls/rtc_1")
            .body("v=0 answer"),
    )
}

async fn enable_calls(app: &Application, admin: &User) -> laravel::Result<()> {
    enable_assistant_chat_with_provider(app, admin).await?;
    set_setting(app, admin, "ai.assistant_call_enabled", json!(true)).await
}

async fn new_chat(app: &Application, user: &User) -> String {
    let created = app
        .post("/api/v1/assistant/threads")
        .acting_as(user)
        .json(json!({}))
        .await;

    created.assert_created().json()["thread"]["id"]
        .as_str()
        .expect("an id")
        .to_owned()
}

async fn dial(app: &Application, user: &User, chat: &str) -> TestResponse {
    app.post(format!("/api/v1/assistant/threads/{chat}/calls"))
        .acting_as(user)
        .json(json!({ "offer": OFFER }))
        .await
}

async fn start(app: &Application, user: &User) -> (String, String) {
    let chat = new_chat(app, user).await;
    let started = dial(app, user, &chat).await;

    (
        chat,
        started.assert_created().json()["call_id"]
            .as_str()
            .expect("an id")
            .to_owned(),
    )
}

async fn tool(app: &Application, user: &User, call: &str, name: &str, arguments: Value, more: Value) -> Value {
    let mut body = json!({ "id": "call_1", "name": name, "arguments": arguments.to_string() });
    for (key, value) in more.as_object().into_iter().flatten() {
        body[key] = value.clone();
    }

    app.post(format!("/api/v1/assistant/calls/{call}/tools"))
        .acting_as(user)
        .json(body)
        .await
        .assert_ok()
        .json()
}

async fn hang_up(app: &Application, user: &User, call: &str, report: Value) -> TestResponse {
    app.delete(format!("/api/v1/assistant/calls/{call}"))
        .acting_as(user)
        .json(json!({ "report": report }))
        .await
}

fn line(who: &str, text: &str) -> Value {
    json!({ "who": who, "text": text })
}

fn is_hang_up(request: &Request) -> bool {
    request.url().ends_with("/realtime/calls/rtc_1/hangup")
}

#[laravel::test]
async fn asst_c07_the_server_opens_the_call_in_the_chat(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    enable_calls(&app, &admin).await?;
    let voice = voice_service();

    let chat = new_chat(&app, &member).await;
    dial(&app, &admin, &chat).await.assert_not_found();
    let started = dial(&app, &member, &chat).await.assert_created().json();
    assert_eq!(
        (&started["provider"], &started["answer"]),
        (&json!("openai"), &json!("v=0 answer"))
    );
    assert!(!started.to_string().contains("sk-test"));

    voice.assert_sent(|request| {
        let sent = String::from_utf8_lossy(request.body());
        request.url().ends_with("/v1/realtime/calls")
            && request.has_header("authorization", "Bearer sk-test-assistant-key")
            && sent.contains(&format!("Content-Type: application/sdp\r\n\r\n{OFFER}\r\n--"))
            && sent.contains(r#""type":"realtime""#)
            && sent.contains(r#""name":"tasks_list""#)
            && sent.contains(r#""name":"apply_proposal""#)
            // It is heard, so it is not told to write tables and citation markers.
            && sent.contains("live voice call")
            && !sent.contains("insert its inline citation marker")
    });

    // Its call is nobody else's.
    let call = started["call_id"].as_str().expect("an id").to_owned();
    for path in ["", "/tools", "/connection"] {
        let request = match path {
            "" => app.patch(format!("/api/v1/assistant/calls/{call}")),
            _ => app.post(format!("/api/v1/assistant/calls/{call}{path}")),
        };
        request
            .acting_as(&admin)
            .json(json!({ "offer": OFFER, "id": "x", "name": "tasks_list" }))
            .await
            .assert_not_found();
    }

    // A page that was reloaded calls again, and the call it left is ended.
    dial(&app, &member, &chat).await.assert_created();
    voice.assert_sent(is_hang_up);
    assert_eq!(AssistantCall::query().filter(AssistantCall::live()).count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn asst_c04_a_call_that_cannot_start_leaves_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let chat = new_chat(&app, &admin).await;

    let refused = async |status: u16, code: &str| {
        let answer = dial(&app, &admin, &chat).await;
        assert_eq!(answer.assert_status(status).json()["code"], code);
    };
    let voice = client::fake().with("api.openai.com/*", 500);
    refused(403, "assistant_disabled").await;
    voice.assert_nothing_sent();

    set_setting(&app, &admin, "ai.assistant_call_enabled", json!(true)).await?;
    refused(502, "call_unreachable").await;

    set_setting(&app, &admin, "ai.assistant_call_monthly_budget_micros", json!(900_000)).await?;
    refused(429, "assistant_budget_reached").await;

    assert_eq!(AssistantCall::query().count().await?, 0);
    assert_eq!(AssistantTurn::query().count().await?, 0);
    assert_eq!(budget::monthly_summary().await?.assistant_call.reserved_micros, 0);

    Ok(())
}

#[laravel::test]
async fn asst_c08_the_voice_reads_only_what_its_caller_may_see(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    enable_calls(&app, &admin).await?;
    let _voice = voice_service();
    let own = create!(Task::factory() { title: "Book the hall", created_by: member.id }).await?;
    let hidden = create!(Task::factory() { title: "Secret merger", created_by: admin.id }).await?;
    let (_, call) = start(&app, &member).await;

    let found = tool(&app, &member, &call, "tasks_list", json!({}), json!({})).await;
    assert!(found["output"].as_str().expect("text").contains("Book the hall"));
    assert!(!found.to_string().contains("Secret merger"));
    assert_eq!(found["turn"]["tool_activity"][0]["records"][0]["id"], json!(own.id));

    let denied = tool(&app, &member, &call, "tasks_get", json!({ "id": hidden.id }), json!({})).await;
    assert!(!denied.to_string().contains("Secret merger"));

    // The browser may ask for anything, so what is not a tool, or not its input, is only answered.
    for (name, arguments) in [("tasks_delete", json!({})), ("tasks_get", json!({ "id": 5 }))] {
        let odd = tool(&app, &member, &call, name, arguments, json!({})).await;
        assert!(!odd["output"].as_str().expect("text").is_empty(), "{name}");
    }

    Ok(())
}

#[laravel::test]
async fn asst_c05_a_clear_yes_applies_one_change_and_never_a_figure(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    let _voice = voice_service();
    let task = create!(Task::factory() { title: "Send the report", created_by: admin.id }).await?;
    let kpi = create!(Kpi::factory() { created_by: admin.id }).await?;
    let (_, call) = start(&app, &admin).await;

    let propose = async |name: &str, arguments: Value| {
        let staged = tool(&app, &admin, &call, name, arguments, json!({})).await;
        let proposals = staged["turn"]["proposals"].as_array().expect("cards").clone();
        proposals.last().expect("a card")["id"].clone()
    };
    let apply = async |said: &str, shown: Value| {
        let more = json!({ "said": said, "shown": shown });
        tool(&app, &admin, &call, "apply_proposal", json!({}), more).await
    };

    let done = propose("propose_complete_task", json!({ "task_id": task.id })).await;
    for (said, shown) in [
        ("", json!([done])),
        ("yes, but next week", json!([done])),
        ("yes, apply it", json!([])),
    ] {
        assert!(apply(said, shown).await["applied"].is_null(), "{said}");
    }
    assert_eq!(Task::find_or_fail(task.id).await?.status, TaskStatus::Inbox);

    let reading = propose("propose_add_kpi_reading", json!({ "kpi_id": kpi.id, "value": "12" })).await;
    assert!(apply("yes, apply it", json!([reading])).await["applied"].is_null());
    assert!(apply("yes, apply it", json!([done, reading])).await["applied"].is_null());

    let applied = apply("نعم، طبّقها", json!([done])).await;
    assert_eq!(applied["applied"]["status"], "applied");
    assert!(applied["output"].as_str().expect("text").contains("applied"));
    assert!(Task::find_or_fail(task.id).await?.status.is_finished());
    let logged = AuditEntry::query()
        .filter(AuditEntry::action.eq("assistant_proposal.applied"))
        .count()
        .await?;
    assert_eq!(logged, 1);

    // The same card is not applied again.
    assert!(apply("yes", json!([done])).await["applied"].is_null());

    Ok(())
}

#[laravel::test]
async fn asst_c05_applying_several_leaves_those_kept_for_later(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    let _voice = voice_service();
    let (_, call) = start(&app, &admin).await;
    let mut turn = Value::Null;
    for title in ["First", "Second", "Third"] {
        let task = create!(Task::factory() { title: title, created_by: admin.id }).await?;
        let arguments = json!({ "task_id": task.id });
        turn = tool(&app, &admin, &call, "propose_complete_task", arguments, json!({})).await["turn"].clone();
    }
    let id = |index: usize| turn["proposals"][index]["id"].clone();

    let answer = app
        .post(format!(
            "/api/v1/assistant/turns/{}/proposals/apply-all",
            turn["id"].as_str().expect("an id")
        ))
        .acting_as(&admin)
        .json(json!({ "only": [id(1), id(2)] }))
        .await
        .assert_ok()
        .json();
    let status = |index: usize| {
        let cards = answer["proposals"].as_array().expect("cards");
        cards.iter().find(|card| card["id"] == id(index)).expect("a card")["status"].clone()
    };
    assert_eq!([status(0), status(1), status(2)], ["pending", "applied", "applied"]);

    Ok(())
}

#[laravel::test]
async fn asst_c06_a_call_leaves_its_summary_in_the_chat(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    let voice = voice_service();
    let summaries = CallSummaryAgent::fake().reply(CallTakeaways {
        takeaways: vec!["The hall is still to be booked.".to_owned(), " ".to_owned()],
    });
    let task = create!(Task::factory() { title: "Book the hall", created_by: admin.id }).await?;
    let other = create!(Task::factory() { title: "Order lunch", created_by: admin.id }).await?;
    let (chat, call) = start(&app, &admin).await;
    tool(&app, &admin, &call, "tasks_list", json!({}), json!({})).await;
    tool(
        &app,
        &admin,
        &call,
        "propose_complete_task",
        json!({ "task_id": other.id }),
        json!({}),
    )
    .await;

    app.travel(134.seconds());
    let report = json!({
        "lines": [
            line("user", "What is left for the event?"),
            line("assistant", "You still have to book the hall."),
            line("user", "Thanks"),
        ],
        "usage": { "audio_in": 1_000, "audio_out": 500 },
    });
    let card = hang_up(&app, &admin, &call, report).await.assert_ok().json()["turn"].clone();
    assert_eq!(card["role"], "call_summary");
    assert_eq!(card["call"]["takeaways"], json!(["The hall is still to be booked."]));
    assert_eq!(card["call"]["transcript"][1]["who"], "assistant");
    let seconds = card["call"]["seconds"].as_u64().expect("seconds");
    assert!((134..140).contains(&seconds), "{seconds}");
    assert_eq!(card["proposals"][0]["status"], "pending");
    let cited: Vec<_> = card["citations"]
        .as_array()
        .expect("records")
        .iter()
        .map(|record| &record["id"])
        .collect();
    assert!(cited.contains(&&json!(task.id)), "{card}");
    voice.assert_sent(is_hang_up);
    drop(summaries);

    // It is in the chat for good, named after what was asked, and a second goodbye changes nothing.
    assert_eq!(
        hang_up(&app, &admin, &call, Value::Null).await.assert_ok().json()["turn"]["call"],
        card["call"]
    );
    let saved = app
        .get(format!("/api/v1/assistant/threads/{chat}"))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(saved["thread"]["title"], "What is left for the event?");
    assert_eq!(saved["thread"]["turns"][0]["call"], card["call"]);
    assert_eq!(saved["thread"]["turns"][0]["proposals"][0]["status"], "pending");

    // ASST-C09: charged by what was used, with nothing left on hold.
    let run = AiRun::query()
        .filter(AiRun::capability.eq("assistant_call") & AiRun::provider.eq("openai"))
        .filter(AiRun::model.eq("gpt-realtime-2.1"))
        .first()
        .await?
        .expect("a run");
    assert_eq!(run.status, AiRun::STATUS_COMPLETED);
    assert!((74_000..76_000).contains(&run.actual_micros), "{}", run.actual_micros);
    assert_eq!(budget::monthly_summary().await?.assistant_call.reserved_micros, 0);

    // The next call is told of this one.
    dial(&app, &admin, &chat)
        .await
        .assert_created()
        .assert_see("What is left for the event?");

    Ok(())
}

#[laravel::test]
async fn asst_c06_a_call_in_which_nothing_was_said_leaves_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    let _voice = voice_service();
    let (_, call) = start(&app, &admin).await;

    let ended = hang_up(&app, &admin, &call, json!({ "lines": [], "usage": { "text_in": 40 } })).await;
    assert!(ended.assert_ok().json()["turn"].is_null());
    assert_eq!(AssistantTurn::query().count().await?, 0);
    assert_eq!(budget::monthly_summary().await?.assistant_call.reserved_micros, 0);

    Ok(())
}

#[laravel::test]
async fn asst_c09_a_long_call_stops_at_the_monthly_limit(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    set_setting(
        &app,
        &admin,
        "ai.assistant_call_monthly_budget_micros",
        json!(2_000_000),
    )
    .await?;
    let voice = voice_service();
    let (_, call) = start(&app, &admin).await;
    let report = async |audio_out: u64| {
        let lines = [line("user", "Hello"), line("assistant", "Hello to you")];
        app.patch(format!("/api/v1/assistant/calls/{call}"))
            .acting_as(&admin)
            .json(json!({ "report": { "lines": lines, "usage": { "audio_out": audio_out } } }))
            .await
    };

    report(1_000).await.assert_status(204);
    // 0.77 dollars: this part is charged and the next set aside. An older report arriving late takes nothing back.
    report(12_000).await.assert_status(204);
    report(11_000).await.assert_status(204);
    let usage = budget::monthly_summary().await?.assistant_call;
    assert!(
        (768_000..770_000).contains(&usage.spent_micros),
        "{}",
        usage.spent_micros
    );
    assert_eq!(usage.reserved_micros, 1_000_000);

    let stopped = report(24_000).await;
    stopped.assert_status(429);
    assert_eq!(stopped.json()["code"], "assistant_budget_reached");
    voice.assert_sent(is_hang_up);
    let usage = budget::monthly_summary().await?.assistant_call;
    assert!(
        (1_536_000..1_540_000).contains(&usage.spent_micros),
        "{}",
        usage.spent_micros
    );
    assert_eq!(usage.reserved_micros, 0);

    report(24_000).await.assert_status(410);
    let card = hang_up(&app, &admin, &call, Value::Null).await.assert_ok().json();
    assert_eq!(card["turn"]["call"]["transcript"][0]["text"], "Hello");

    Ok(())
}

#[laravel::test]
async fn asst_c10_a_call_ends_with_its_browser_and_with_its_switch(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    let voice = voice_service();
    let (_, call) = start(&app, &admin).await;
    let said = json!({ "report": { "lines": [line("user", "Hello")], "usage": {} } });
    let report = async || {
        app.patch(format!("/api/v1/assistant/calls/{call}"))
            .acting_as(&admin)
            .json(said.clone())
            .await
    };

    app.travel(60.seconds());
    report().await.assert_status(204);
    app.travel(60.seconds());
    EndAbandonedCalls.handle().await?;
    assert_eq!(AssistantCall::query().filter(AssistantCall::live()).count().await?, 1);

    app.travel(60.seconds());
    EndAbandonedCalls.handle().await?;
    assert_eq!(AssistantCall::query().filter(AssistantCall::live()).count().await?, 0);
    voice.assert_sent(is_hang_up);
    let turn = AssistantTurn::query().first().await?.expect("a card");
    // It lasted until its browser was last heard from.
    let seconds = turn.meta.0["call"]["seconds"].as_u64().expect("seconds");
    assert!((60..65).contains(&seconds), "{seconds}");

    let (_, call) = start(&app, &admin).await;
    set_setting(&app, &admin, "ai.assistant_call_enabled", json!(false)).await?;
    let stopped = app
        .patch(format!("/api/v1/assistant/calls/{call}"))
        .acting_as(&admin)
        .json(said.clone())
        .await;
    assert_eq!(stopped.assert_status(403).json()["code"], "assistant_disabled");
    assert_eq!(AssistantCall::query().filter(AssistantCall::live()).count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn asst_c07_a_lost_connection_joins_the_same_call(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    let voice = voice_service();
    let (_, call) = start(&app, &admin).await;

    let again = app
        .post(format!("/api/v1/assistant/calls/{call}/connection"))
        .acting_as(&admin)
        .json(json!({ "offer": OFFER, "report": { "lines": [line("user", "Where were we?")] } }))
        .await
        .assert_ok()
        .json();
    assert_eq!(again["call_id"], json!(call));
    assert_eq!(again["events"][0]["item"]["content"][0]["text"], "Where were we?");
    voice.assert_sent(is_hang_up);
    assert_eq!(AssistantCall::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn asst_c01_the_call_button_and_its_settings_need_a_voice_service(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let settings = async |ready: bool| {
        app.get("/admin/assistant")
            .acting_as(&admin)
            .await
            .assert_inertia()
            .equals("calls_ready", ready);
    };
    settings(false).await;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    settings(true).await;

    for on in [false, true] {
        set_setting(&app, &admin, "ai.assistant_call_enabled", json!(on)).await?;
        app.get("/assistant")
            .acting_as(&admin)
            .await
            .assert_inertia()
            .equals("calls", on);
        let panel = app.get("/api/v1/assistant/panel").acting_as(&admin).await;
        assert_eq!(panel.assert_ok().json()["calls"], on);
    }
    assert!(assistant_calls::available_for(&admin).await?);

    Ok(())
}

#[laravel::test]
async fn asst_c03_captions_stay_as_the_member_left_them(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let shown = async |expected: bool| {
        app.get("/")
            .acting_as(&member)
            .await
            .assert_inertia()
            .equals("assistant_captions", expected);
    };

    shown(true).await;
    app.put("/account/preferences")
        .from("/")
        .acting_as(&member)
        .json(json!({ "key": "user.assistant_captions", "value": "hidden" }))
        .await
        .assert_redirect_back_without_errors();
    shown(false).await;

    Ok(())
}

#[laravel::test]
async fn asst_c01_a_call_keeps_the_model_it_began_with(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    set_setting(&app, &admin, "ai.assistant_call_model", json!("gpt-realtime-2.1-mini")).await?;
    set_setting(&app, &admin, "ai.assistant_call_voice", json!("cedar")).await?;
    let voice = voice_service();
    let (_, call) = start(&app, &admin).await;
    voice.assert_sent(|request| {
        let sent = String::from_utf8_lossy(request.body());
        sent.contains(r#""model":"gpt-realtime-2.1-mini""#) && sent.contains(r#""voice":"cedar""#)
    });

    set_setting(&app, &admin, "ai.assistant_call_model", json!("gpt-realtime-2.1")).await?;
    let report = json!({ "lines": [line("user", "Hello")], "usage": { "audio_out": 10_000 } });
    hang_up(&app, &admin, &call, report).await.assert_ok();
    // At 20 dollars a million, not 64.
    let spent = budget::monthly_summary().await?.assistant_call.spent_micros;
    assert!((200_000..205_000).contains(&spent), "{spent}");

    for (key, value) in [("model", "gpt-4o"), ("voice", "not a voice")] {
        let refused = app
            .patch("/admin/settings")
            .acting_as(&admin)
            .json(json!({ "key": format!("ai.assistant_call_{key}"), "value": value }))
            .await;
        refused.assert_status(422);
    }

    Ok(())
}

#[laravel::test]
async fn asst_c11_an_administrator_hears_a_voice_before_choosing_it(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let voice = voice_service();
    let hear = async |user: &User, voice: &str| {
        app.post("/admin/assistant/voice-previews")
            .acting_as(user)
            .json(json!({ "voice": voice, "offer": OFFER }))
            .await
    };

    hear(&member, "coral").await.assert_forbidden();
    hear(&admin, "not a voice").await.assert_not_found();
    voice.assert_nothing_sent();

    let heard = hear(&admin, "coral").await.assert_ok().json();
    assert_eq!(heard["answer"], "v=0 answer");
    assert_eq!(heard["events"][0]["type"], "response.create");
    voice.assert_sent(|request| {
        let sent = String::from_utf8_lossy(request.body());
        sent.contains(r#""voice":"coral""#) && sent.contains(r#""tools":[]"#)
    });
    let usage = budget::monthly_summary().await?.assistant_call;
    assert_eq!((usage.spent_micros, usage.reserved_micros), (10_000, 0));
    assert_eq!(AssistantTurn::query().count().await?, 0);

    set_setting(&app, &admin, "ai.assistant_call_monthly_budget_micros", json!(10_000)).await?;
    hear(&admin, "coral").await.assert_status(429);

    Ok(())
}

/// Connects `provider` and chooses one of its models for calls.
async fn call_through(app: &Application, admin: &User, provider: &str, model: &str) -> laravel::Result<()> {
    app.put(format!("/admin/ai/providers/{provider}"))
        .from("/")
        .acting_as(admin)
        .form([("api_key", "its-own-key")])
        .await
        .assert_redirect_back_without_errors();
    set_setting(app, admin, "ai.assistant_call_model", json!(model)).await
}

fn body(request: &Request) -> Value {
    serde_json::from_slice(request.body()).unwrap_or(Value::Null)
}

#[laravel::test]
async fn asst_c07_gemini_holds_a_call(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    let voice = client::fake()
        .with(
            "generativelanguage.googleapis.com/v1beta/models*",
            json!({ "models": [] }),
        )
        .with(
            "generativelanguage.googleapis.com/v1beta/interactions",
            json!({ "id": "v1_1" }),
        )
        .with(
            "generativelanguage.googleapis.com/v1beta/interactions/v1_1:webrtc",
            json!({ "answer_sdp": "v=0 gemini" }),
        );
    call_through(&app, &admin, "gemini", "gemini-live-1").await?;

    let chat = new_chat(&app, &admin).await;
    let started = dial(&app, &admin, &chat).await.assert_created().json();
    assert_eq!(
        (&started["provider"], &started["answer"]),
        (&json!("gemini"), &json!("v=0 gemini"))
    );
    assert!(!started.to_string().contains("its-own-key"));
    voice.assert_sent(|request| {
        let sent = body(request);
        request.url().ends_with("/interactions")
            && request.has_header("x-goog-api-key", "its-own-key")
            && sent["store"] == false
            // The voice chosen for OpenAI is not one of its own.
            && sent["generation_config"]["speech_config"][0]["voice"] == "Kore"
            && sent["tools"][0]["type"] == "function"
            // Nothing was said yet, and it refuses an empty past.
            && sent.get("input").is_none()
    });
    voice.assert_sent(|request| {
        request.url().ends_with(":webrtc") && body(request)["offer_sdp"].as_str() == Some(OFFER)
    });

    // Joining again reminds it of what was said, silently.
    let call = started["call_id"].as_str().expect("an id");
    app.post(format!("/api/v1/assistant/calls/{call}/connection"))
        .acting_as(&admin)
        .json(json!({ "offer": OFFER, "report": { "lines": [line("user", "What is late?")], "usage": {} } }))
        .await
        .assert_ok();
    voice.assert_sent(|request| {
        let sent = body(request);
        sent["input_mode"] == "silent"
            && sent["input"][0]
                == json!({ "type": "user_input", "content": [{ "type": "text", "text": "What is late?" }] })
    });

    // Charged at its own prices, 12 dollars a million, whatever is chosen meanwhile.
    set_setting(&app, &admin, "ai.assistant_call_model", json!("gpt-realtime-2.1")).await?;
    let report = json!({ "lines": [line("user", "What is late?")], "usage": { "audio_out": 10_000 } });
    hang_up(&app, &admin, call, report).await.assert_ok();
    assert_eq!(budget::monthly_summary().await?.assistant_call.spent_micros, 120_000);

    Ok(())
}

#[laravel::test]
async fn asst_c07_elevenlabs_holds_a_call(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    let voice = client::fake().with("api.elevenlabs.io/v1/models", json!([])).with(
        "api.elevenlabs.io/v1/convai/realtime/client_secrets",
        json!({ "value": "a-pass", "expires_at": 1 }),
    );
    call_through(&app, &admin, "elevenlabs", "eleven_realtime_v1_max").await?;
    set_setting(&app, &admin, "ai.assistant_call_voice", json!("Fahad123")).await?;

    let chat = new_chat(&app, &admin).await;
    let started = app
        .post(format!("/api/v1/assistant/threads/{chat}/calls"))
        .acting_as(&admin)
        .cookie("locale", "ar")
        .json(json!({ "offer": OFFER }))
        .await
        .assert_created()
        .json();
    assert_eq!(started["provider"], "elevenlabs");
    assert_eq!(started["url"], "wss://api.elevenlabs.io/v1/convai/realtime");
    assert_eq!(started["pass"], "a-pass");
    assert!(!started.to_string().contains("its-own-key"));
    voice.assert_sent(|request| {
        let sent = body(request);
        let session = &sent["session"];
        request.has_header("xi-api-key", "its-own-key")
            && sent["expires_after"]["seconds"] == 60
            && session["model"] == "eleven_realtime_v1_max"
            && session["audio"]["output"]["voice"] == "Fahad123"
            // It hears one language, and takes English unless told.
            && session["audio"]["input"]["transcription"]["language"] == "ar"
            // The server cannot hang up, so the service does.
            && session["max_duration_seconds"] == 55 * 60
    });

    Ok(())
}

#[laravel::test]
async fn asst_c11_the_voices_are_those_of_the_chosen_model(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let named = |voices: Vec<realtime::Voice>| voices.into_iter().map(|voice| voice.name).collect::<Vec<_>>();
    assert_eq!(
        named(assistant_calls::voices(Locale::Ar).await?)[..2],
        ["Marin", "Cedar"]
    );

    let _service = client::fake()
        .with("api.elevenlabs.io/v1/models", json!([]))
        .with(
            "api.elevenlabs.io/v2/voices*",
            json!({ "voices": [
                { "voice_id": "b1", "name": "Bella - Bright, Warm", "labels": { "language": "en" } },
                { "voice_id": "f1", "name": "Fahad - Saudi, Warm", "labels": { "language": "ar" } },
                { "voice_id": "p1", "name": "Plain", "labels": {} },
            ] }),
        )
        .with(
            "api.elevenlabs.io/v1/convai/realtime/client_secrets",
            client::response()
                .status(401)
                .body(r#"{"detail":{"status":"missing_permissions"}}"#),
        );
    call_through(&app, &admin, "elevenlabs", "eleven_realtime_v1_mini").await?;
    let voices = assistant_calls::voices(Locale::Ar).await?;
    assert_eq!((voices[0].id.as_str(), voices[0].note.as_str()), ("f1", "Saudi, Warm"));
    assert_eq!(named(voices), ["Fahad", "Bella", "Plain"]);
    app.get("/admin/assistant")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("calls_ready", true)
        .equals("call_providers", json!(["openai", "elevenlabs"]));

    // A key made for something else is told apart, and costs nothing.
    let refused = app
        .post("/admin/assistant/voice-previews")
        .acting_as(&admin)
        .json(json!({ "voice": "f1", "offer": OFFER }))
        .await;
    assert_eq!(refused.assert_status(502).json()["code"], "call_key_refused");
    assert_eq!(budget::monthly_summary().await?.assistant_call.spent_micros, 0);

    Ok(())
}

#[laravel::test]
async fn asst_c01_calls_need_the_service_of_the_chosen_model(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_calls(&app, &admin).await?;
    set_setting(&app, &admin, "ai.assistant_call_model", json!("gemini-live-1")).await?;

    assert!(!assistant_calls::available_for(&admin).await?);
    let chat = new_chat(&app, &admin).await;
    dial(&app, &admin, &chat).await.assert_status(503);
    app.get("/admin/assistant")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("calls_ready", false)
        .equals("call_providers", json!(["openai"]));

    Ok(())
}
