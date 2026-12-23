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

impl ParticipantDiff {
    pub fn has_changes(&self) -> bool {
        !self.added.is_empty() || !self.removed.is_empty()
    }
}

struct RawParticipantDiff {
    added_ids: Vec<Uuid>,
    removed_ids: Vec<Uuid>,
    diff: ParticipantDiff,
}

impl RawParticipantDiff {
    fn has_any_change(&self) -> bool {
        !self.added_ids.is_empty() || !self.removed_ids.is_empty()
    }
}

/// Combined Markdown body for Replace or Append, settled with Enan's Markdown rules.
pub fn combine_content(existing: Option<&str>, mode: ApplyMode, proposed: &str) -> Option<String> {
    let settled_proposed = markdown::settle(proposed)?;

    match mode {
        ApplyMode::Replace => Some(settled_proposed),
        ApplyMode::Append => match existing.and_then(markdown::settle) {
            Some(base) => markdown::settle(&format!("{}\n\n{}", base.trim_end(), settled_proposed)),
            None => Some(settled_proposed),
        },
    }
}

/// Server-resolved `NOTES-B08` participant access changes plus safe HTML preview (AI-B05, AI-B06).
#[derive(Debug, Serialize)]
pub struct ImprovementPreview {
    #[serde(flatten)]
    pub participants: ParticipantDiff,
    /// Server-rendered, sanitized HTML (`support::markdown::render`) for reading-mode preview.
    pub content_html: String,
}

/// AI-B06: resolve participant changes on the server using the exact `NOTES-B08` mention parser
/// and render sanitized reading-mode HTML for the proposed text.
pub async fn participant_diff(
    user: &User,
    note: &Note,
    mode: ApplyMode,
    proposed: &str,
) -> laravel::Result<ImprovementPreview> {
    user.authorize(NotePolicy::update_content, note).await?;

    let final_content = combine_content(note.content.as_deref(), mode, proposed);
    let raw = compute_participant_diff(user, note, final_content.as_deref()).await?;
    let content_html = render_preview_html(proposed).await?;

    Ok(ImprovementPreview {
        participants: raw.diff,
        content_html,
    })
}

async fn render_preview_html(text: &str) -> laravel::Result<String> {
    if !text.contains('@') {
        return Ok(markdown::render(text, &[]));
    }

    let targets = db::query!("SELECT id, full_name FROM people WHERE deleted_at IS NULL")
        .select_as::<MentionTarget>()
        .await?;
    let ids = mentioned(text, &targets);
    let names: Vec<&str> = targets
        .iter()
        .filter(|person| ids.contains(&person.id))
        .map(|person| person.full_name.as_str())
        .collect();

    Ok(markdown::render(text, &names))
}

async fn compute_participant_diff(
    user: &User,
    note: &Note,
    final_content: Option<&str>,
) -> laravel::Result<RawParticipantDiff> {
    let before_text = note.content.as_deref().unwrap_or_default();
    let after_text = final_content.unwrap_or_default();
    let can_change_participants = user.can(NotePolicy::update, note).await?;

    if !before_text.contains('@') && !after_text.contains('@') {
        return Ok(RawParticipantDiff {
            added_ids: Vec::new(),
            removed_ids: Vec::new(),
            diff: ParticipantDiff {
                added: Vec::new(),
                removed: Vec::new(),
                can_change_participants,
            },
        });
    }

    let targets = db::query!("SELECT id, full_name FROM people")
        .select_as::<MentionTarget>()
        .await?;

    let before: BTreeSet<Uuid> = mentioned(before_text, &targets).into_iter().collect();
    let after: BTreeSet<Uuid> = mentioned(after_text, &targets).into_iter().collect();

    let added_ids: Vec<Uuid> = after.difference(&before).copied().collect();
    let removed_ids: Vec<Uuid> = before.difference(&after).copied().collect();

    if added_ids.is_empty() && removed_ids.is_empty() {
        return Ok(RawParticipantDiff {
            added_ids,
            removed_ids,
            diff: ParticipantDiff {
                added: Vec::new(),
                removed: Vec::new(),
                can_change_participants,
            },
        });
    }

    let changed_ids: Vec<Uuid> = added_ids.iter().chain(&removed_ids).copied().collect();
    let people = Person::query()
        .filter(Person::id.is_in(&changed_ids) & Person::deleted_at.is_null())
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

    Ok(RawParticipantDiff {
        added_ids,
        removed_ids,
        diff: ParticipantDiff {
            added,
            removed,
            can_change_participants,
        },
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

/// AI-B05, AI-B06: stream an editable note improvement bound to the note's current saved revision.
pub async fn stream_improvement(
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

    // Bounded worst-case cost across all planned attempts (primary + optional fallback).
    // Arabic characters can average ~2 chars per token, so `chars / 2 + overhead` stays conservative.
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

            let mut announced_start = false;
            let mut failed_reason: Option<&'static str> = None;

            while let Some(item) = stream.next().await {
                match item {
                    Ok(Event::StreamStart { .. }) => {
                        if !announced_start {
                            announced_start = true;
                            let payload = json!({
                                "revision": revision,
                                "provider": attempt.provider.as_str(),
                                "model": attempt.model,
                                "destination_kind": attempt.endpoint.destination_kind(),
                                "destination_label": attempt.endpoint.destination_label,
                            });
                            sse.send(SseEvent::new("stream_start", payload.to_string())).await?;
                        }
                    }
                    Ok(Event::TextDelta { delta, .. }) => {
                        if !announced_start {
                            announced_start = true;
                            let payload = json!({
                                "revision": revision,
                                "provider": attempt.provider.as_str(),
                                "model": attempt.model,
                                "destination_kind": attempt.endpoint.destination_kind(),
                                "destination_label": attempt.endpoint.destination_label,
                            });
                            sse.send(SseEvent::new("stream_start", payload.to_string())).await?;
                        }
                        if !delta.is_empty() {
                            guard.saw_delta = true;
                            let payload = json!({ "delta": delta });
                            sse.send(SseEvent::new("text_delta", payload.to_string())).await?;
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

                        let replace_diff = compute_participant_diff(
                            &user_owned,
                            &note_owned,
                            combine_content(note_owned.content.as_deref(), ApplyMode::Replace, &response.output)
                                .as_deref(),
                        )
                        .await?
                        .diff;
                        let append_diff = compute_participant_diff(
                            &user_owned,
                            &note_owned,
                            combine_content(note_owned.content.as_deref(), ApplyMode::Append, &response.output)
                                .as_deref(),
                        )
                        .await?
                        .diff;

                        let output_html = render_preview_html(&response.output).await?;
                        let payload = json!({
                            "output": response.output,
                            "output_html": output_html,
                            "revision": revision,
                            "provider": attempt.provider.as_str(),
                            "model": attempt.model,
                            "destination_kind": attempt.endpoint.destination_kind(),
                            "destination_label": attempt.endpoint.destination_label,
                            "participants": {
                                "replace": replace_diff,
                                "append": append_diff,
                            },
                        });
                        sse.send(SseEvent::new("finished", payload.to_string())).await?;
                        return Ok(());
                    }
                    Ok(_) => {}
                    Err(error) => {
                        failed_reason = Some(providers::classify_provider_error(&error));
                        break;
                    }
                }
            }

            // AI-B03: failover is allowed only before any token has reached the browser.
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

            // AI-B10: log only opaque metadata and safe error code, never note content or upstream bodies.
            tracing::warn!(
                preset = preset.as_str(),
                provider = attempt.provider.as_str(),
                reason,
                "AI note improvement failed"
            );

            let payload = json!({ "code": reason });
            sse.send(SseEvent::new("error", payload.to_string())).await?;
            return Ok(());
        }

        Ok(())
    })
    .without_end_event())
}

pub struct ApplyImprovement {
    pub revision: i64,
    pub mode: ApplyMode,
    pub content: String,
    pub confirm_participant_changes: bool,
}

/// AI-B05, AI-B06: apply an approved AI refinement against an unchanged note revision, enforcing
/// `NOTES-B08` participant confirmation and content-only participant protection, and recording
/// `audit_log.via = "AI"`.
pub async fn apply_improvement(user: &User, note: &Note, input: ApplyImprovement) -> laravel::Result<i64> {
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

    let raw = compute_participant_diff(user, note, Some(&final_content)).await?;
    if raw.has_any_change() {
        // AI-B06: content-only participants (`can_edit: false`) cannot change note participants through AI.
        if !raw.diff.can_change_participants {
            return Err(laravel::abort(403));
        }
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
