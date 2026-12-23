use std::collections::BTreeSet;

use laravel::ai::{Agent, Event};
use laravel::auth::Authorizable;
use laravel::context;
use laravel::db;
use laravel::http::sse::{Event as SseEvent, EventStream};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use laravel::task;
use laravel::validation::{Sometimes, invalid};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::actions::audit;
use crate::actions::notes::{self, EditNote};
use crate::actions::people::Assignee;
use crate::ai::agents::{NoteImprovePreset, NoteImproverAgent};
use crate::ai::budget::{self, ReservationRequest, Settlement};
use crate::ai::capabilities;
use crate::ai::providers;
use crate::models::{AiModality, Note, NotePolicy, Person, User};
use crate::support::markdown;
use crate::support::notes::{MentionTarget, mentioned};

const MAX_OUTPUT_TOKENS: u32 = 4096;
const MAX_NOTE_CHARS: usize = 50_000;
const PROMPT_OVERHEAD_TOKENS: u64 = 800;

/// How an approved AI refinement is applied to a note (AI-B05).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ApplyMode {
    Replace,
    Append,
}

/// Server-resolved `NOTES-B08` participant access changes for a proposed note body (AI-B06).
#[derive(Debug, Serialize)]
pub struct ParticipantDiff {
    pub added: Vec<Assignee>,
    pub removed: Vec<Assignee>,
    pub can_change_participants: bool,
}

/// Server-resolved `NOTES-B08` participant access changes plus safe HTML preview (AI-B05, AI-B06).
#[derive(Debug, Serialize)]
pub struct ImprovementPreview {
    #[serde(flatten)]
    pub participants: ParticipantDiff,
    /// Server-rendered, sanitized HTML (`support::markdown::render`) for reading-mode preview.
    pub content_html: String,
}

pub struct ApplyImprovement {
    pub revision: i64,
    pub mode: ApplyMode,
    pub content: String,
    pub confirm_participant_changes: bool,
}

/// AI-B05, AI-B06: stream an editable note improvement bound to the note's current saved revision.
pub async fn stream(
    user: &User,
    note: &Note,
    revision: i64,
    preset: NoteImprovePreset,
    target_locale: Option<String>,
) -> laravel::Result<EventStream> {
    user.authorize(NotePolicy::update_content, note).await?;

    if note.deleted_at.is_some() {
        invalid!(note => "trashed");
    }
    if note.revision != revision {
        invalid!(revision => "conflict");
    }

    let content = note
        .content
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let Some(content) = content else {
        invalid!(content => "empty");
    };

    let attempts = match providers::plan_attempts(AiModality::Text, Some(user), None).await? {
        Ok(attempts) => attempts,
        Err(refusal) => invalid!(ai => refusal.code()),
    };

    // Bounded worst-case cost across all planned attempts (Arabic averages ~2 chars per token)...
    let estimated_input_tokens = (content.chars().count() as u64).div_ceil(2) + PROMPT_OVERHEAD_TOKENS;
    let max_cost_micros = attempts.iter().try_fold(0_u64, |sum, attempt| {
        capabilities::text_cost_micros(attempt.pricing, estimated_input_tokens, u64::from(MAX_OUTPUT_TOKENS))
            .map(|cost| sum.saturating_add(cost))
    });

    let primary = &attempts[0];
    let reservation = match budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: "note_improve".to_owned(),
        source_type: Some("note".to_owned()),
        source_id: Some(note.id),
        source_revision: Some(note.revision),
        generation: 1,
        provider: primary.provider.as_str().to_owned(),
        model: primary.model.clone(),
        destination_kind: primary.endpoint.destination_kind().to_owned(),
        destination_label: primary.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?
    {
        Ok(reservation) => reservation,
        Err(refusal) => invalid!(ai => refusal.code()),
    };

    let existing_mentions: Vec<String> = note
        .participants()
        .query()
        .order_by(db::raw!("lower(full_name)"))
        .order_by(Person::id)
        .pluck(Person::full_name)
        .await?;

    let user_owned = user.clone();
    let note_owned = note.clone();
    let note_title = note.title.clone();
    let note_date = note.note_date.to_string();

    Ok(EventStream::channel(async move |sse| {
        let mut guard = StreamSettlementGuard {
            run_id: reservation.run_id,
            reserved_micros: reservation.reserved_micros,
            settled: false,
            saw_delta: false,
            attempts: 0,
        };

        let total_attempts = attempts.len();
        for (index, attempt) in attempts.into_iter().enumerate() {
            guard.attempts = i32::try_from(index + 1).unwrap_or(i32::MAX);
            let is_last = index + 1 == total_attempts;

            let agent = NoteImproverAgent {
                preset,
                target_locale: target_locale.clone(),
                note_title: note_title.clone(),
                note_date: note_date.clone(),
                existing_mentions: existing_mentions.clone(),
            };

            let mut stream = agent
                .prompt(&content)
                .provider(attempt.target.clone())
                .model(attempt.model.as_str())
                .max_tokens(MAX_OUTPUT_TOKENS)
                .timeout(60.seconds())
                .stream();

            let mut failed_reason: Option<&'static str> = None;

            while let Some(item) = stream.next().await {
                match item {
                    Ok(Event::TextDelta { delta, .. }) => {
                        if !delta.is_empty() {
                            guard.saw_delta = true;
                            sse.send(SseEvent::new("text_delta", Json(json!({ "delta": delta }))))
                                .await?;
                        }
                    }
                    Ok(Event::Finished(response)) => {
                        let actual_micros = capabilities::text_cost_micros(
                            attempt.pricing,
                            response.usage.input_tokens,
                            response.usage.output_tokens,
                        )
                        .unwrap_or(0);

                        budget::settle(
                            guard.run_id,
                            Settlement::Completed {
                                actual_micros,
                                input_tokens: response.usage.input_tokens,
                                output_tokens: response.usage.output_tokens,
                                audio_seconds: 0,
                                attempts: guard.attempts,
                            },
                        )
                        .await?;
                        guard.settled = true;

                        let before_text = note_owned.content.as_deref().unwrap_or_default();
                        let replace_content =
                            combine_content(note_owned.content.as_deref(), ApplyMode::Replace, &response.output);
                        let append_content =
                            combine_content(note_owned.content.as_deref(), ApplyMode::Append, &response.output);
                        let catalog = load_mention_catalog(&[before_text, &response.output]).await?;
                        let can_change_participants = user_owned.can(NotePolicy::update, &note_owned).await?;

                        let replace_diff = compute_participant_diff(
                            can_change_participants,
                            before_text,
                            replace_content.as_deref().unwrap_or_default(),
                            &catalog.all,
                        )
                        .await?;
                        let append_diff = compute_participant_diff(
                            can_change_participants,
                            before_text,
                            append_content.as_deref().unwrap_or_default(),
                            &catalog.all,
                        )
                        .await?;

                        let output_html = render_preview_html(&response.output, &catalog.live);
                        sse.send(SseEvent::new(
                            "finished",
                            Json(json!({
                                "output": response.output,
                                "output_html": output_html,
                                "revision": revision,
                                "participants": {
                                    "replace": replace_diff,
                                    "append": append_diff,
                                },
                            })),
                        ))
                        .await?;
                        return Ok(());
                    }
                    Ok(_) => {}
                    Err(error) => {
                        failed_reason = Some(providers::classify_provider_error(&error));
                        break;
                    }
                }
            }

            // AI-B03: failover is allowed only before any token has reached the browser...
            let reason = failed_reason.unwrap_or("provider_error");
            if !guard.saw_delta && !is_last {
                tracing::warn!(
                    preset = preset.as_str(),
                    provider = attempt.provider.as_str(),
                    reason,
                    "Primary AI note improvement failed before output; trying fallback"
                );
                continue;
            }

            let settlement = if reason == "timeout" || guard.saw_delta {
                Settlement::Uncertain {
                    held_micros: guard.reserved_micros,
                    attempts: guard.attempts,
                    error_code: reason,
                }
            } else {
                Settlement::Failed {
                    actual_micros: 0,
                    input_tokens: 0,
                    output_tokens: 0,
                    audio_seconds: 0,
                    attempts: guard.attempts,
                    error_code: reason,
                }
            };
            budget::settle(guard.run_id, settlement).await?;
            guard.settled = true;

            // AI-B10: log only opaque metadata and safe error code, never note content...
            tracing::warn!(
                preset = preset.as_str(),
                provider = attempt.provider.as_str(),
                reason,
                "AI note improvement failed"
            );

            sse.send(SseEvent::new("error", Json(json!({ "code": reason }))))
                .await?;
            return Ok(());
        }

        Ok(())
    })
    .without_end_event())
}

/// AI-B06: resolve participant changes on the server using the exact `NOTES-B08` mention parser
/// and render sanitized reading-mode HTML for the proposed text.
pub async fn preview(user: &User, note: &Note, mode: ApplyMode, proposed: &str) -> laravel::Result<ImprovementPreview> {
    user.authorize(NotePolicy::update_content, note).await?;

    let before_text = note.content.as_deref().unwrap_or_default();
    let final_content = combine_content(note.content.as_deref(), mode, proposed);
    let after_text = final_content.as_deref().unwrap_or_default();
    let catalog = load_mention_catalog(&[before_text, after_text, proposed]).await?;
    let can_change_participants = user.can(NotePolicy::update, note).await?;
    let participants = compute_participant_diff(can_change_participants, before_text, after_text, &catalog.all).await?;
    let content_html = render_preview_html(proposed, &catalog.live);

    Ok(ImprovementPreview {
        participants,
        content_html,
    })
}

/// AI-B05, AI-B06: apply an approved AI refinement against an unchanged note revision, enforcing
/// `NOTES-B08` participant confirmation and content-only participant protection, and recording
/// `audit_log.via = "AI"`.
pub async fn apply(user: &User, note: &Note, input: ApplyImprovement) -> laravel::Result<i64> {
    user.authorize(NotePolicy::update_content, note).await?;

    if note.deleted_at.is_some() {
        invalid!(note => "trashed");
    }
    if note.revision != input.revision {
        invalid!(revision => "conflict");
    }

    let Some(final_content) = combine_content(note.content.as_deref(), input.mode, &input.content) else {
        invalid!(content => "required");
    };
    if final_content.chars().count() > MAX_NOTE_CHARS {
        invalid!(content => "max_length");
    }

    let before_text = note.content.as_deref().unwrap_or_default();
    let catalog = load_mention_catalog(&[before_text, &final_content]).await?;
    let (added_ids, removed_ids) = diff_mention_ids(before_text, &final_content, &catalog.all);
    if !added_ids.is_empty() || !removed_ids.is_empty() {
        // AI-B06: content-only participants cannot change note participants through AI...
        user.authorize(NotePolicy::update, note).await?;
        if !input.confirm_participant_changes {
            invalid!(participants => "confirmation_required");
        }
    }

    context::add_hidden(audit::VIA, "AI".to_owned());

    notes::change(
        user,
        note,
        EditNote {
            revision: input.revision,
            title: Sometimes::Missing,
            content: Sometimes::Present(Some(final_content)),
            note_type: Sometimes::Missing,
            note_date: Sometimes::Missing,
            committee_id: Sometimes::Missing,
            tags: Sometimes::Missing,
        },
    )
    .await
}

#[derive(db::FromRow)]
struct MentionRow {
    id: Uuid,
    full_name: String,
    is_live: bool,
}

struct MentionCatalog {
    all: Vec<MentionTarget>,
    live: Vec<MentionTarget>,
}

fn combine_content(existing: Option<&str>, mode: ApplyMode, proposed: &str) -> Option<String> {
    let settled_proposed = markdown::settle(proposed)?;

    match mode {
        ApplyMode::Replace => Some(settled_proposed),
        ApplyMode::Append => match existing.and_then(markdown::settle) {
            Some(base) => markdown::settle(&format!("{}\n\n{}", base.trim_end(), settled_proposed)),
            None => Some(settled_proposed),
        },
    }
}

async fn load_mention_catalog(texts: &[&str]) -> laravel::Result<MentionCatalog> {
    if !texts.iter().any(|text| text.contains('@')) {
        return Ok(MentionCatalog {
            all: Vec::new(),
            live: Vec::new(),
        });
    }

    let rows = db::query!("SELECT id, full_name, deleted_at IS NULL AS is_live FROM people")
        .select_as::<MentionRow>()
        .await?;

    let mut all = Vec::with_capacity(rows.len());
    let mut live = Vec::with_capacity(rows.len());
    for row in rows {
        if row.is_live {
            live.push(MentionTarget {
                id: row.id,
                full_name: row.full_name.clone(),
            });
        }
        all.push(MentionTarget {
            id: row.id,
            full_name: row.full_name,
        });
    }

    Ok(MentionCatalog { all, live })
}

fn render_preview_html(text: &str, live: &[MentionTarget]) -> String {
    if live.is_empty() || !text.contains('@') {
        return markdown::render(text, &[]);
    }

    let ids = mentioned(text, live);
    let names: Vec<&str> = live
        .iter()
        .filter(|person| ids.contains(&person.id))
        .map(|person| person.full_name.as_str())
        .collect();

    markdown::render(text, &names)
}

fn diff_mention_ids(before_text: &str, after_text: &str, targets: &[MentionTarget]) -> (Vec<Uuid>, Vec<Uuid>) {
    if targets.is_empty() || (!before_text.contains('@') && !after_text.contains('@')) {
        return (Vec::new(), Vec::new());
    }

    let before: BTreeSet<Uuid> = mentioned(before_text, targets).into_iter().collect();
    let after: BTreeSet<Uuid> = mentioned(after_text, targets).into_iter().collect();

    (
        after.difference(&before).copied().collect(),
        before.difference(&after).copied().collect(),
    )
}

async fn compute_participant_diff(
    can_change_participants: bool,
    before_text: &str,
    after_text: &str,
    targets: &[MentionTarget],
) -> laravel::Result<ParticipantDiff> {
    let (added_ids, removed_ids) = diff_mention_ids(before_text, after_text, targets);

    if added_ids.is_empty() && removed_ids.is_empty() {
        return Ok(ParticipantDiff {
            added: Vec::new(),
            removed: Vec::new(),
            can_change_participants,
        });
    }

    // Include trashed people matched under NOTES-I04 so the UI banner and server guard agree...
    let changed_ids: Vec<Uuid> = added_ids.iter().chain(&removed_ids).copied().collect();
    let people = Person::query()
        .filter(Person::id.is_in(&changed_ids))
        .order_by(db::raw!("lower(full_name)"))
        .order_by(Person::id)
        .get()
        .await?;

    let added = people
        .iter()
        .filter(|person| added_ids.contains(&person.id))
        .cloned()
        .map(Assignee::from)
        .collect();
    let removed = people
        .iter()
        .filter(|person| removed_ids.contains(&person.id))
        .cloned()
        .map(Assignee::from)
        .collect();

    Ok(ParticipantDiff {
        added,
        removed,
        can_change_participants,
    })
}

/// Ensures an aborted SSE stream (client disconnect or dropped future) always settles its budget hold.
struct StreamSettlementGuard {
    run_id: Uuid,
    reserved_micros: u64,
    settled: bool,
    saw_delta: bool,
    attempts: i32,
}

impl Drop for StreamSettlementGuard {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        let run_id = self.run_id;
        let held_micros = self.reserved_micros;
        let saw_delta = self.saw_delta;
        let attempts = self.attempts.max(1);

        let _ = task::background(async move {
            let settlement = if saw_delta {
                Settlement::Uncertain {
                    held_micros,
                    attempts,
                    error_code: "aborted",
                }
            } else {
                Settlement::Cancelled { attempts }
            };
            let _ = budget::settle(run_id, settlement).await;
            Ok(())
        });
    }
}
