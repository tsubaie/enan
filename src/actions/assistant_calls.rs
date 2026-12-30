use std::sync::{Arc, Mutex};

use laravel::ai::{Agent, ToolDefinition};
use laravel::db::{self, Json as DbJson};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::task;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::assistant::{self, AssistantError, CallSummary, TurnView};
use crate::actions::assistant_proposals::{self, AssistantProposalView, ProposalActionError};
use crate::ai::agents::{CallSummaryAgent, ExecutiveAssistantAgent};
use crate::ai::budget::{self, ReservationRequest, Settlement};
use crate::ai::realtime::{self, DialError, Join, LONGEST_SECONDS, Session, Voice};
use crate::ai::tools::assistant::{SharedCollector, ToolRunCollector};
use crate::ai::tools::relay;
use crate::ai::{capabilities, providers};
use crate::models::{
    AiModality, AiProviderKind, AiRun, AiSettingsPolicy, AssistantCall, AssistantCitationRef, AssistantProposal,
    AssistantProposalKind, AssistantProposalStatus, AssistantThread, AssistantThreadPolicy, AssistantTurn,
    AssistantTurnRole, AssistantTurnStatus, CallLine, CallSpeaker, CallUsage, User,
};
use crate::support::locale::Locale;
use crate::support::search::normalize;
use crate::support::settings::CALL_MODELS;

const CAPABILITY: &str = "assistant_call";
/// ASST-C09: a call sets its spending aside a dollar at a time, and the next one before this one is gone.
const PART_MICROS: u64 = 1_000_000;
const NEARLY_SPENT_MICROS: u64 = 700_000;
/// The browser reports every 15 seconds.
const GONE_AFTER_SECONDS: i64 = 90;
/// A sentence of about six seconds, rounded up: nobody reports what a preview used.
const PREVIEW_MICROS: u64 = 10_000;
const APPLY_TOOL: &str = "apply_proposal";

const MAX_LINES: usize = 1_000;
const MAX_LINE_CHARS: usize = 4_000;
/// How much of the chat the voice is reminded of.
const REMINDED_TURNS: usize = 12;
const REMINDED_CHARS: usize = 6_000;
/// How much of a call its takeaways are drawn from.
const MAX_SUMMARY_CHARS: usize = 24_000;
const MAX_SUMMARY_TOKENS: u32 = 1_500;
const MAX_MENTIONED: usize = 12;

/// ASST-C01: the voice services the workspace has a key for.
pub async fn providers() -> laravel::Result<Vec<AiProviderKind>> {
    let mut found = Vec::new();
    for provider in [
        AiProviderKind::Openai,
        AiProviderKind::Elevenlabs,
        AiProviderKind::Gemini,
    ] {
        if connected(provider).await? {
            found.push(provider);
        }
    }

    Ok(found)
}

async fn connected(provider: AiProviderKind) -> laravel::Result<bool> {
    Ok(!matches!(
        realtime::service(provider).await?,
        Err(providers::PolicyRefusal::NotConfigured
            | providers::PolicyRefusal::CredentialsUnreadable
            | providers::PolicyRefusal::MissingApiKey)
    ))
}

async fn chosen_model() -> laravel::Result<String> {
    realtime::chosen("ai.assistant_call_model").await
}

/// ASST-C01: whether the service of the chosen model can be called.
pub async fn ready() -> laravel::Result<bool> {
    connected(realtime::provider_of(&chosen_model().await?)).await
}

/// ASST-C11: the voices of the chosen model. None when its service does not list them.
pub async fn voices(locale: Locale) -> laravel::Result<Vec<Voice>> {
    let Ok(service) = realtime::service(realtime::provider_of(&chosen_model().await?)).await? else {
        return Ok(Vec::new());
    };

    service.voices(locale).await.or_else(|error| {
        tracing::warn!(%error, "The voices could not be listed");
        Ok(Vec::new())
    })
}

pub async fn available_for(user: &User) -> laravel::Result<bool> {
    Ok(assistant::call_enabled_for(user).await? && ready().await?)
}

/// What the browser needs to join the call the server opened.
#[derive(Debug, Serialize)]
pub struct Connection {
    pub call_id: Uuid,
    #[serde(flatten)]
    pub join: Join,
    /// What the browser passes on as soon as it is connected.
    pub events: Vec<Value>,
}

/// Everything the browser knows of the call so far. Each report takes the place of the one before.
#[derive(Debug, Clone, Default, Deserialize, laravel::validation::Validate)]
#[serde(default)]
pub struct Report {
    pub lines: Vec<CallLine>,
    pub usage: CallUsage,
}

/// ASST-C07: start a call in `thread` for the browser's SDP `offer`.
pub async fn start(
    user: &User,
    mut thread: AssistantThread,
    offer: &str,
    locale: Locale,
) -> laravel::Result<Result<Connection, AssistantError>> {
    user.authorize(AssistantThreadPolicy::update, &thread).await?;
    if thread.deleted_at.is_some() {
        laravel::abort!(404);
    }
    if !assistant::call_enabled_for(user).await? {
        return Ok(Err(AssistantError::Disabled));
    }
    let model = chosen_model().await?;
    let service = match realtime::service(realtime::provider_of(&model)).await? {
        Ok(service) => service,
        Err(refusal) => return Ok(Err(refusal.into())),
    };

    // A page that was reloaded leaves its call behind, and a member has one at a time.
    let left_behind = AssistantCall::query()
        .filter(AssistantCall::user_id.eq(user.id) & AssistantCall::live())
        .get()
        .await?;
    for call in left_behind {
        if close(&call, None).await? {
            summarize_later(user, &call)?;
        }
    }

    let Some(ai_run_id) = set_aside(user, Some(thread.id), &model, PART_MICROS, &service).await? else {
        return Ok(Err(AssistantError::BudgetReached));
    };
    let turn = create!(AssistantTurn {
        thread_id: thread.id,
        role: AssistantTurnRole::CallSummary,
        content: String::new(),
        status: AssistantTurnStatus::Completed,
        tool_activity: DbJson(Vec::new()),
        citations: DbJson(Vec::new()),
        meta: DbJson(json!({})),
    })
    .await?;
    let call = create!(AssistantCall {
        user_id: user.id,
        thread_id: thread.id,
        turn_id: turn.id,
        ai_run_id: ai_run_id,
        provider_call_id: None,
        lines: DbJson(Vec::new()),
        usage: DbJson(CallUsage::default()),
        cost_micros: 0_i64,
        settled_micros: 0_i64,
        seen_at: laravel::now(),
        ended_at: None,
    })
    .await?;

    let connected = connect(user, call, &thread, &service, offer, locale).await?;
    if connected.is_err() {
        budget::settle(ai_run_id, Settlement::Cancelled { attempts: 1 }).await?;
        turn.delete().await?;
    } else {
        update!(thread {
            last_activity_at: laravel::now()
        })
        .await?;
    }

    Ok(connected)
}

/// ASST-C07: a browser that lost its connection joins the same call again.
pub async fn reconnect(
    user: &User,
    call: AssistantCall,
    offer: &str,
    report: Report,
    locale: Locale,
) -> laravel::Result<Result<Connection, AssistantError>> {
    if let Err(refusal) = keep_alive(user, &call, report).await? {
        return Ok(Err(refusal));
    }
    let call = AssistantCall::find_or_fail(call.id).await?;
    let service = match service_of(&call).await? {
        Ok(service) => service,
        Err(refusal) => return Ok(Err(refusal.into())),
    };
    let thread = AssistantThread::find_or_fail(call.thread_id).await?;
    if let Some(lost) = &call.provider_call_id {
        service.hang_up(lost).await;
    }

    connect(user, call, &thread, &service, offer, locale).await
}

async fn connect(
    user: &User,
    mut call: AssistantCall,
    thread: &AssistantThread,
    service: &realtime::Service,
    offer: &str,
    locale: Locale,
) -> laravel::Result<Result<Connection, AssistantError>> {
    let mut said = assistant::said_before(thread, call.turn_id).await?;
    said.extend(call.lines.0.iter().map(|line| {
        let role = match line.who {
            CallSpeaker::User => AssistantTurnRole::User,
            CallSpeaker::Assistant => AssistantTurnRole::Assistant,
        };
        (role, line.text.clone())
    }));
    let agent = voice(user, thread, locale, SharedCollector::default()).await?;
    let session = Session {
        model: &model_of(&call).await?,
        voice: &service.voice(locale).await?,
        instructions: &agent.instructions(),
        tools: tools_of(&agent),
        locale,
        said: reminders(said),
        say: None,
    };
    let dialled = match service.dial(session, offer).await {
        Ok(dialled) => dialled,
        Err(error) => return Ok(Err(error.into())),
    };

    let call_id = call.id;
    let provider_call_id = dialled.call_id.clone();
    let saved = update!(call {
        provider_call_id: provider_call_id,
    })
    .await;
    if let Err(error) = saved {
        if let Some(id) = &dialled.call_id {
            service.hang_up(id).await;
        }
        return Err(error);
    }

    Ok(Ok(Connection {
        call_id,
        join: dialled.join,
        events: dialled.events,
    }))
}

impl From<DialError> for AssistantError {
    fn from(error: DialError) -> Self {
        match error {
            DialError::KeyRefused => Self::CallKeyRefused,
            DialError::Unreachable => Self::CallUnreachable,
        }
    }
}

/// The Assistant of the chat, told that it is heard and not read.
async fn voice(
    user: &User,
    thread: &AssistantThread,
    locale: Locale,
    collector: SharedCollector,
) -> laravel::Result<ExecutiveAssistantAgent> {
    // Its provider is never asked: the voice service thinks, and `relay` runs the tools.
    let agent = assistant::agent_for(
        user,
        Some(thread),
        locale,
        collector,
        "openai".into(),
        CALL_MODELS[0].0.to_owned(),
    )
    .await?;

    Ok(ExecutiveAssistantAgent { spoken: true, ..agent })
}

fn tools_of(agent: &ExecutiveAssistantAgent) -> Vec<Value> {
    agent
        .tools()
        .definitions()
        .into_iter()
        .filter_map(|tool| match tool {
            ToolDefinition::Function {
                name,
                description,
                parameters,
                ..
            } => Some(json!({
                "name": name,
                "description": description,
                "parameters": parameters,
            })),
            ToolDefinition::Provider(_) => None,
        })
        .chain([json!({
            "name": APPLY_TOOL,
            "description": "Apply the one proposed change on the user's screen. Only right after they clearly said yes to it.",
            "parameters": { "type": "object", "properties": {}, "additionalProperties": false },
        })])
        .collect()
}

/// The newest things said in the chat, oldest first.
fn reminders(said: Vec<(AssistantTurnRole, String)>) -> Vec<(CallSpeaker, String)> {
    let mut room = REMINDED_CHARS;
    let mut kept: Vec<(CallSpeaker, String)> = said
        .into_iter()
        .rev()
        .map(|(role, text)| (role, without_markers(&text)))
        .filter(|(_, text)| !text.is_empty())
        .take(REMINDED_TURNS)
        .map_while(|(role, text)| {
            let text: String = text.chars().take(room).collect();
            room -= text.chars().count();
            if text.is_empty() {
                return None;
            }
            let who = match role {
                AssistantTurnRole::Assistant => CallSpeaker::Assistant,
                AssistantTurnRole::User | AssistantTurnRole::CallSummary => CallSpeaker::User,
            };
            Some((who, text))
        })
        .collect();
    kept.reverse();

    kept
}

/// A written answer without its `[[cite:…]]` markers, which would be read out.
fn without_markers(text: &str) -> String {
    let mut parts = text.split("[[cite:");
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        plain.push_str(part.split_once("]]").map_or("", |(_, rest)| rest));
    }

    plain.trim().to_owned()
}

/// A call goes on with the model, and the prices, it began with.
async fn model_of(call: &AssistantCall) -> laravel::Result<String> {
    Ok(AiRun::find_or_fail(call.ai_run_id).await?.model)
}

async fn service_of(call: &AssistantCall) -> laravel::Result<Result<realtime::Service, providers::PolicyRefusal>> {
    realtime::service(realtime::provider_of(&model_of(call).await?)).await
}

async fn set_aside(
    user: &User,
    thread_id: Option<Uuid>,
    model: &str,
    micros: u64,
    service: &realtime::Service,
) -> laravel::Result<Option<Uuid>> {
    let reservation = budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: CAPABILITY.to_owned(),
        source_type: Some("assistant_thread".to_owned()),
        source_id: thread_id,
        source_revision: None,
        generation: 1,
        provider: service.provider.as_str().to_owned(),
        model: model.to_owned(),
        destination_kind: service.endpoint.destination_kind().to_owned(),
        destination_label: service.endpoint.destination_label.clone(),
        max_cost_micros: Some(micros),
    })
    .await?;

    Ok(reservation.ok().map(|reservation| reservation.run_id))
}

/// ASST-C09, ASST-C10: the browser is still there. The call goes on while calls are on, the monthly limit has room and
/// it is not an hour old; otherwise it is ended here, whatever the browser does.
pub async fn keep_alive(
    user: &User,
    call: &AssistantCall,
    report: Report,
) -> laravel::Result<Result<(), AssistantError>> {
    let held = db::transaction(async |_| match hold(call.id).await? {
        Some(call) => take_in(call, report).await.map(Some),
        None => Ok(None),
    })
    .await?;
    // Ended elsewhere: the browser asks for the summary next.
    let mut call = held.or_abort(410)?;

    let end = async |call: &AssistantCall| {
        if close(call, None).await? {
            summarize_later(user, call)?;
        }
        Ok::<_, laravel::Error>(())
    };
    if !assistant::call_enabled_for(user).await? || service_of(&call).await?.is_err() {
        end(&call).await?;
        return Ok(Err(AssistantError::Disabled));
    }
    if age_seconds(&call) > LONGEST_SECONDS {
        end(&call).await?;
        laravel::abort!(410);
    }

    let unsettled = micros(call.cost_micros - call.settled_micros);
    if unsettled >= NEARLY_SPENT_MICROS && settle_part(&call).await? {
        let service = match service_of(&call).await? {
            Ok(service) => service,
            Err(refusal) => return Ok(Err(refusal.into())),
        };
        let next = set_aside(
            user,
            Some(call.thread_id),
            &model_of(&call).await?,
            PART_MICROS,
            &service,
        )
        .await?;
        let settled = call.cost_micros;
        update!(call {
            settled_micros: settled,
            ai_run_id: next.unwrap_or(call.ai_run_id),
        })
        .await?;
        if next.is_none() {
            end(&call).await?;
            return Ok(Err(AssistantError::BudgetReached));
        }
    }

    Ok(Ok(()))
}

/// The call as it stands, held until the transaction ends, or nothing once it is over.
async fn hold(id: Uuid) -> laravel::Result<Option<AssistantCall>> {
    AssistantCall::query()
        .filter(AssistantCall::id.eq(id) & AssistantCall::live())
        .lock_for_update()
        .first()
        .await
}

async fn take_in(mut call: AssistantCall, report: Report) -> laravel::Result<AssistantCall> {
    let mut lines: Vec<CallLine> = report
        .lines
        .into_iter()
        .take(MAX_LINES)
        .map(|line| CallLine {
            who: line.who,
            text: line.text.trim().chars().take(MAX_LINE_CHARS).collect(),
        })
        .filter(|line| !line.text.is_empty())
        .collect();
    // Reports may arrive out of turn. What was said and spent only grows.
    if lines.len() < call.lines.0.len() {
        lines.clone_from(&call.lines.0);
    }
    let mut usage = report.usage;
    let mut cost = i64::try_from(realtime::cost_micros(
        &model_of(&call).await?,
        usage,
        age_seconds(&call),
    ))
    .unwrap_or(i64::MAX);
    if cost < call.cost_micros {
        (usage, cost) = (call.usage.0, call.cost_micros);
    }
    update!(call {
        lines: DbJson(lines),
        usage: DbJson(usage),
        cost_micros: cost,
        seen_at: laravel::now(),
    })
    .await?;

    Ok(call)
}

fn age_seconds(call: &AssistantCall) -> u64 {
    let age = laravel::now().timestamp().as_second() - call.created_at.as_second();

    u64::try_from(age).unwrap_or(0)
}

fn micros(amount: i64) -> u64 {
    u64::try_from(amount).unwrap_or(0)
}

/// Charges what was spent since the last part. `false` when that was done already.
async fn settle_part(call: &AssistantCall) -> laravel::Result<bool> {
    let usage = call.usage.0;

    budget::settle(
        call.ai_run_id,
        Settlement::Completed {
            actual_micros: micros(call.cost_micros - call.settled_micros),
            input_tokens: usage.text_in.saturating_add(usage.audio_in),
            output_tokens: usage.text_out.saturating_add(usage.audio_out),
            audio_seconds: u32::try_from(age_seconds(call)).unwrap_or(u32::MAX),
            attempts: 1,
        },
    )
    .await
}

/// What a call left in its chat: a card, or nothing when there was nothing to keep.
#[derive(Debug, Serialize)]
pub struct Ended {
    pub turn: Option<TurnView>,
    /// The chat's name, which it may have from the call.
    pub thread_title: String,
}

/// ASST-C06, ASST-C10: end a call and save it.
pub async fn finish(user: &User, call: &AssistantCall, report: Option<Report>) -> laravel::Result<Ended> {
    if close(call, report).await? {
        summarize(user, call).await?;
    }

    let turn = match AssistantTurn::find(call.turn_id).await? {
        Some(turn) => Some(assistant::view_turn(user, turn).await?),
        None => None,
    };
    let thread = AssistantThread::find_or_fail(call.thread_id).await?;

    Ok(Ended {
        turn,
        thread_title: thread.title,
    })
}

/// Ends the call, saves what was said, charges for it and hangs up. `false` when it was over already.
async fn close(call: &AssistantCall, report: Option<Report>) -> laravel::Result<bool> {
    let ended = db::transaction(async |_| {
        let Some(mut call) = hold(call.id).await? else {
            return Ok(None);
        };
        // A browser that went away was last on the call when it was last heard from.
        let end = match report {
            Some(report) => {
                call = take_in(call, report).await?;
                laravel::now().timestamp()
            }
            None => call.seen_at,
        };
        let seconds = u64::try_from(end.as_second() - call.created_at.as_second()).unwrap_or(0);
        update!(call { ended_at: Some(end) }).await?;
        save_summary(&call, seconds).await?;

        Ok::<_, laravel::Error>(Some(call))
    })
    .await?;
    let Some(call) = ended else {
        return Ok(false);
    };

    settle_part(&call).await?;
    if let Some(id) = &call.provider_call_id
        && let Ok(service) = service_of(&call).await?
    {
        service.hang_up(id).await;
    }

    Ok(true)
}

/// ASST-C06: turn the call's place in the chat into its card, without takeaways as yet. A call in which nothing was
/// said or proposed leaves nothing.
async fn save_summary(call: &AssistantCall, seconds: u64) -> laravel::Result<()> {
    let mut turn = AssistantTurn::find_or_fail(call.turn_id).await?;
    let lines = &call.lines.0;
    let proposed = AssistantProposal::query()
        .filter(AssistantProposal::turn_id.eq(turn.id))
        .exists()
        .await?;
    if lines.is_empty() && !proposed {
        turn.delete().await?;
        return Ok(());
    }

    let user = User::find_or_fail(call.user_id).await?;
    let citations = mentioned(&user, &turn, lines).await?;
    let summary = CallSummary {
        seconds,
        takeaways: Vec::new(),
        transcript: lines.clone(),
    };
    update!(turn {
        content: as_text(&summary),
        citations: DbJson(citations),
        meta: DbJson(json!({ "call": summary })),
    })
    .await?;

    let mut thread = AssistantThread::find_or_fail(call.thread_id).await?;
    let title = match lines.iter().find(|line| line.who == CallSpeaker::User) {
        Some(first) if thread.title.trim().is_empty() => assistant::derive_title(&first.text),
        _ => thread.title.clone(),
    };
    update!(thread {
        title: title,
        last_activity_at: laravel::now(),
    })
    .await?;

    Ok(())
}

/// The call in words, for the chat's search and for the AI in later answers.
fn as_text(summary: &CallSummary) -> String {
    let takeaways = summary.takeaways.iter().map(|takeaway| format!("- {takeaway}"));
    let said = summary.transcript.iter().map(spoken);

    takeaways.chain(said).collect::<Vec<_>>().join("\n")
}

fn spoken(line: &CallLine) -> String {
    match line.who {
        CallSpeaker::User => format!("User: {}", line.text),
        CallSpeaker::Assistant => format!("Assistant: {}", line.text),
    }
}

/// The records the call was about: those looked up by themselves, and of a longer list those said by name.
async fn mentioned(
    user: &User,
    turn: &AssistantTurn,
    lines: &[CallLine],
) -> laravel::Result<Vec<AssistantCitationRef>> {
    let read: Vec<AssistantCitationRef> = turn
        .tool_activity
        .0
        .iter()
        .flat_map(|step| step.records.clone())
        .collect();
    let titles = assistant::resolve_live_titles(user.viewer_scope().await?, &read).await?;
    let said = normalize(
        &lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    );

    let mut kept: Vec<AssistantCitationRef> = Vec::new();
    for step in &turn.tool_activity.0 {
        for record in &step.records {
            let Some((title, _)) = titles.get(&(record.entity_type.clone(), record.id)) else {
                continue;
            };
            let known = kept
                .iter()
                .any(|other| other.id == record.id && other.entity_type == record.entity_type);
            if !known && (step.records.len() == 1 || said.contains(&normalize(title))) {
                kept.push(record.clone());
            }
        }
    }
    kept.truncate(MAX_MENTIONED);

    Ok(kept)
}

fn summarize_later(user: &User, call: &AssistantCall) -> laravel::Result<()> {
    let (user, call) = (user.clone(), call.clone());

    task::background(async move { summarize(&user, &call).await })
}

/// ASST-C06: add the takeaways to a call's card. The card stands without them when no model could write them.
async fn summarize(user: &User, call: &AssistantCall) -> laravel::Result<()> {
    let Some(mut turn) = AssistantTurn::find(call.turn_id).await? else {
        return Ok(());
    };
    let Some(mut summary) = turn
        .meta
        .0
        .get("call")
        .and_then(|call| CallSummary::deserialize(call).ok())
    else {
        return Ok(());
    };
    // A greeting and a goodbye.
    if summary.transcript.len() < 3 {
        return Ok(());
    }

    let whole: Vec<char> = summary
        .transcript
        .iter()
        .map(spoken)
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .collect();
    let text: String = whole[whole.len().saturating_sub(MAX_SUMMARY_CHARS)..].iter().collect();
    let Some(takeaways) = takeaways_of(user, call, &text).await? else {
        return Ok(());
    };
    summary.takeaways = takeaways;
    let content = as_text(&summary);
    update!(turn {
        content: content,
        meta: DbJson(json!({ "call": summary })),
    })
    .await?;

    Ok(())
}

async fn takeaways_of(user: &User, call: &AssistantCall, transcript: &str) -> laravel::Result<Option<Vec<String>>> {
    let Ok(attempts) = providers::plan_attempts(AiModality::Text, Some(user), None).await? else {
        return Ok(None);
    };
    let attempt = &attempts[0];
    // A character is never more than a token, and the instructions are short.
    let most_read = transcript.chars().count() as u64 + 1_000;
    let reservation = budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: CAPABILITY.to_owned(),
        source_type: Some("assistant_thread".to_owned()),
        source_id: Some(call.thread_id),
        source_revision: None,
        generation: 1,
        provider: attempt.provider.as_str().to_owned(),
        model: attempt.model.clone(),
        destination_kind: attempt.endpoint.destination_kind().to_owned(),
        destination_label: attempt.endpoint.destination_label.clone(),
        max_cost_micros: capabilities::text_cost_micros(attempt.pricing, most_read, u64::from(MAX_SUMMARY_TOKENS)),
    })
    .await?;
    let Ok(reservation) = reservation else {
        return Ok(None);
    };

    let answered = CallSummaryAgent
        .prompt(transcript)
        .provider(attempt.target.clone())
        .model(attempt.model.as_str())
        .max_tokens(MAX_SUMMARY_TOKENS)
        .await;
    match answered {
        Ok(response) => {
            let usage = &response.usage;
            budget::settle(
                reservation.run_id,
                Settlement::Completed {
                    actual_micros: capabilities::reply_cost_micros(attempt.pricing, usage).unwrap_or(0),
                    input_tokens: usage.input_tokens,
                    output_tokens: usage.output_tokens,
                    audio_seconds: 0,
                    attempts: 1,
                },
            )
            .await?;
            let takeaways = response
                .output
                .takeaways
                .into_iter()
                .filter(|line| !line.trim().is_empty());

            Ok(Some(takeaways.take(5).collect()))
        }
        Err(error) => {
            let reason = providers::classify_provider_error(&error);
            tracing::warn!(reason, "A call was saved without its takeaways");
            let settlement = match reason {
                "timeout" => Settlement::Uncertain {
                    held_micros: reservation.reserved_micros,
                    attempts: 1,
                    error_code: reason,
                },
                _ => Settlement::Failed {
                    actual_micros: 0,
                    input_tokens: 0,
                    output_tokens: 0,
                    audio_seconds: 0,
                    attempts: 1,
                    error_code: reason,
                },
            };
            budget::settle(reservation.run_id, settlement).await?;

            Ok(None)
        }
    }
}

/// What the browser needs to hear a voice.
#[derive(Debug, Serialize)]
pub struct VoicePreview {
    #[serde(flatten)]
    pub join: Join,
    pub events: Vec<Value>,
}

/// ASST-C11: let an administrator hear a voice say one sentence, as it would in a call with the chosen model.
pub async fn preview(
    user: &User,
    voice: &str,
    offer: &str,
    locale: Locale,
) -> laravel::Result<Result<VoicePreview, AssistantError>> {
    user.authorize(AiSettingsPolicy::update, ()).await?;
    let model = chosen_model().await?;
    let service = match realtime::service(realtime::provider_of(&model)).await? {
        Ok(service) => service,
        Err(refusal) => return Ok(Err(refusal.into())),
    };
    let Some(run_id) = set_aside(user, None, &model, PREVIEW_MICROS, &service).await? else {
        return Ok(Err(AssistantError::BudgetReached));
    };

    let sentence = match locale {
        Locale::Ar => "مرحبًا، أنا مساعدك. كيف أقدر أساعدك اليوم؟",
        Locale::En => "Hello, I'm your assistant. How can I help you today?",
    };
    let session = Session {
        model: &model,
        voice,
        instructions: "You read one sentence aloud, warmly and at a natural pace.",
        tools: Vec::new(),
        locale,
        said: Vec::new(),
        say: Some(sentence),
    };
    let dialled = match service.dial(session, offer).await {
        Ok(dialled) => dialled,
        Err(error) => {
            budget::settle(run_id, Settlement::Cancelled { attempts: 1 }).await?;
            return Ok(Err(error.into()));
        }
    };
    budget::settle(
        run_id,
        Settlement::Completed {
            actual_micros: PREVIEW_MICROS,
            input_tokens: 0,
            output_tokens: 0,
            audio_seconds: 0,
            attempts: 1,
        },
    )
    .await?;

    Ok(Ok(VoicePreview {
        join: dialled.join,
        events: dialled.events,
    }))
}

/// ASST-C10: end the calls whose browser has not been heard from.
pub async fn end_abandoned() -> laravel::Result<()> {
    let before = (laravel::now() - GONE_AFTER_SECONDS.seconds()).timestamp();
    let calls = AssistantCall::query()
        .filter(AssistantCall::live() & AssistantCall::seen_at.lt(before))
        .get()
        .await?;

    for call in calls {
        let user = User::find_or_fail(call.user_id).await?;
        // One that cannot be ended must not keep the others going.
        if let Err(error) = finish(&user, &call, None).await {
            laravel::report(error);
        }
    }

    Ok(())
}

/// A tool the voice asked for, as the browser passed it on.
#[derive(Debug, Clone, Deserialize)]
pub struct ToolRequest {
    pub id: String,
    pub name: String,
    /// JSON, as the voice service wrote it.
    #[serde(default)]
    pub arguments: String,
    /// What the member said since the change on screen appeared.
    #[serde(default)]
    pub said: String,
    /// The changes on screen, without those left for after the call.
    #[serde(default)]
    pub shown: Vec<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct ToolAnswer {
    /// What the voice is told.
    pub output: String,
    /// The call's place in the chat, with the records read and the changes proposed so far.
    pub turn: TurnView,
    /// The change just applied by voice.
    pub applied: Option<AssistantProposalView>,
}

/// ASST-C05, ASST-C08: run a tool for the voice. It reads and proposes as the signed-in member, checked anew each time.
pub async fn run_tool(
    user: &User,
    call: &AssistantCall,
    request: ToolRequest,
    locale: Locale,
) -> laravel::Result<Result<ToolAnswer, AssistantError>> {
    if call.ended_at.is_some() {
        laravel::abort!(410);
    }
    if !assistant::call_enabled_for(user).await? {
        return Ok(Err(AssistantError::Disabled));
    }

    let (output, applied) = if request.name == APPLY_TOOL {
        let (outcome, applied) = apply_spoken(user, call, &request).await?;
        (json!({ "result": outcome }).to_string(), applied)
    } else {
        let thread = AssistantThread::find_or_fail(call.thread_id).await?;
        let collector: SharedCollector = Arc::new(Mutex::new(ToolRunCollector::default()));
        let agent = voice(user, &thread, locale, Arc::clone(&collector)).await?;
        let arguments = serde_json::from_str(&request.arguments).unwrap_or(Value::Null);
        let output = relay::run(agent, &request.id, &request.name, arguments).await?;
        keep_found(user, call, &collector).await?;
        (output, None)
    };

    let turn = AssistantTurn::find(call.turn_id).await?.or_abort(410)?;

    Ok(Ok(ToolAnswer {
        output,
        turn: assistant::view_turn(user, turn).await?,
        applied,
    }))
}

/// Saves the records a tool read and the changes it proposed with the call.
async fn keep_found(user: &User, call: &AssistantCall, collector: &SharedCollector) -> laravel::Result<()> {
    let (steps, _) = assistant::snapshot_collector(collector);
    let drafts = collector
        .lock()
        .map(|found| found.snapshot_proposals())
        .unwrap_or_default();

    db::transaction(async |_| {
        let Some(mut turn) = AssistantTurn::query()
            .filter(AssistantTurn::id.eq(call.turn_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(());
        };
        let mut activity = turn.tool_activity.0.clone();
        activity.extend(assistant::strip_step_titles(&steps));
        update!(turn {
            tool_activity: DbJson(activity)
        })
        .await?;
        assistant_proposals::persist_draft_proposals(user, call.thread_id, call.turn_id, drafts).await?;

        Ok(())
    })
    .await
}

/// ASST-C05: apply the change on screen because the member said so. The voice only asks: whether it may is decided here,
/// from the member's own words and from what the change is.
async fn apply_spoken(
    user: &User,
    call: &AssistantCall,
    request: &ToolRequest,
) -> laravel::Result<(&'static str, Option<AssistantProposalView>)> {
    let waiting = AssistantProposal::query()
        .filter(AssistantProposal::turn_id.eq(call.turn_id) & AssistantProposal::id.is_in(request.shown.clone()))
        .filter(AssistantProposal::status.eq(AssistantProposalStatus::Pending))
        .get()
        .await?;
    let Ok([proposal]) = <[AssistantProposal; 1]>::try_from(waiting) else {
        return Ok((
            if request.shown.is_empty() {
                "Nothing is waiting to be applied."
            } else {
                "Not applied. Several changes at once need a tap on the screen."
            },
            None,
        ));
    };
    if needs_tap(proposal.kind) {
        return Ok(("Not applied. This change needs a tap on the screen.", None));
    }
    if !clearly_yes(&request.said) {
        return Ok((
            "Not applied. They did not clearly say yes. Ask them to say \"Yes, apply it\", or to tap Apply.",
            None,
        ));
    }

    Ok(match assistant_proposals::apply(user, proposal, None).await? {
        Ok(applied) => ("applied", Some(applied)),
        Err(ProposalActionError::ValidationFailed { .. }) => (
            "Not applied. Something on the card must be settled on the screen first.",
            None,
        ),
        Err(ProposalActionError::Stale(_)) => (
            "Not applied. The record changed meanwhile. Propose the change again.",
            None,
        ),
        Err(ProposalActionError::PermissionDenied(_)) => ("Not applied. They may not change this record.", None),
        Err(
            ProposalActionError::NotFound(_)
            | ProposalActionError::AlreadySettled
            | ProposalActionError::UndoConflict { .. },
        ) => (
            "Not applied. The record is gone, or the card was settled already.",
            None,
        ),
    })
}

/// Figures that people are judged on are never changed by voice alone.
fn needs_tap(kind: AssistantProposalKind) -> bool {
    match kind {
        AssistantProposalKind::AddKpiReading
        | AssistantProposalKind::UpdateKpiOwner
        | AssistantProposalKind::SetKpiTargets => true,
        AssistantProposalKind::CreateTask
        | AssistantProposalKind::UpdateTask
        | AssistantProposalKind::CompleteTask
        | AssistantProposalKind::ReopenTask
        | AssistantProposalKind::DraftNote
        | AssistantProposalKind::UpdateNote
        | AssistantProposalKind::AddComment
        | AssistantProposalKind::CreateSubtask => false,
    }
}

/// Words that say yes, written as `normalize` leaves them.
const YES: &[&str] = &[
    "yes",
    "yeah",
    "yep",
    "apply",
    "confirm",
    "confirmed",
    "approve",
    "approved",
    "نعم",
    "ايوه",
    "طبق",
    "طبقها",
    "طبقه",
    "طبقيها",
    "اعتمد",
    "اعتمدها",
    "اعتمده",
    "موافق",
    "موافقة",
    "اكد",
    "اكدها",
    "نفذ",
    "نفذها",
];
/// Words that may stand beside them without changing what is meant.
const BESIDE: &[&str] = &[
    "it",
    "that",
    "this",
    "the",
    "change",
    "task",
    "note",
    "comment",
    "please",
    "now",
    "go",
    "ahead",
    "and",
    "do",
    "من",
    "فضلك",
    "لو",
    "سمحت",
    "التغيير",
    "المهمة",
    "الملاحظة",
    "التعليق",
    "الان",
    "هذا",
    "هذه",
];

/// Whether the member said yes and nothing else. Any other word ("yes, but on Thursday") asks for something else, so the
/// voice has to ask again.
fn clearly_yes(said: &str) -> bool {
    let said = normalize(said);
    let words: Vec<&str> = said
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();

    words.iter().any(|word| YES.contains(word)) && words.iter().all(|word| YES.contains(word) || BESIDE.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asst_c05_only_a_clear_yes_is_a_yes() {
        for yes in [
            "Yes, apply it.",
            "yes",
            "Yes please, go ahead",
            "نعم، طبّقها",
            "نَعَم",
            "موافق، اعتمدها من فضلك",
            "موافقة",
            "Apply the task now",
        ] {
            assert!(clearly_yes(yes), "{yes}");
        }
        for other in [
            "",
            "no",
            "don't apply it",
            "yes but make it Thursday",
            "apply it to the other task",
            "yes yes what about the budget",
            "لا، لا تطبقها",
            "نعم لكن غيّر الموعد",
            "it",
            "طبقها بعدين",
        ] {
            assert!(!clearly_yes(other), "{other}");
        }
    }

    #[test]
    fn asst_c08_the_voice_is_not_given_markers_to_read_out() {
        let id = Uuid::new_v4();
        assert_eq!(
            without_markers(&format!("Late: [[cite:task:{id}]] today.")),
            "Late:  today."
        );
        assert_eq!(without_markers("[[cite:task:cut off"), "");

        let said = vec![
            (AssistantTurnRole::User, "ا".repeat(REMINDED_CHARS)),
            (AssistantTurnRole::Assistant, String::new()),
            (AssistantTurnRole::User, "older".to_owned()),
            (AssistantTurnRole::Assistant, "newest".to_owned()),
        ];
        let events = reminders(said);
        assert_eq!(events.len(), 3);
        assert_eq!(events[2], (CallSpeaker::Assistant, "newest".to_owned()));
        assert_eq!(events[1].0, CallSpeaker::User);
    }
}
