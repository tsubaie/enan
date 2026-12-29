use laravel::db;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::task;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;
use serde_json::json;

use crate::actions::{audit, settings};
use crate::events::{AiBudgetNearlySpent, AiBudgetRefused};
use crate::models::{AiRun, AuditEntry, User};

/// Atomic budget reservation parameters for a planned AI run (AI-B04).
#[derive(Debug, Clone)]
pub struct ReservationRequest {
    pub actor_id: Option<Uuid>,
    pub capability: String,
    pub source_type: Option<String>,
    pub source_id: Option<Uuid>,
    pub source_revision: Option<i64>,
    pub generation: i32,
    pub provider: String,
    pub model: String,
    pub destination_kind: String,
    pub destination_label: String,
    /// Bounded worst-case cost across primary, retries, and any approved fallback, in integer micro-dollars.
    /// `None` indicates an unpriced paid model (which is refused when a monthly cap is active).
    pub max_cost_micros: Option<u64>,
}

/// Successful atomic budget reservation tied to an `ai_runs` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetReservation {
    pub run_id: Uuid,
    pub budget_month: String,
    pub reserved_micros: u64,
    pub approaching_limit: bool,
}

/// Why budget admission refused a call (AI-B04).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetRefusal {
    /// Monthly hard cap would be exceeded by this reservation.
    MonthlyLimitExceeded {
        month: String,
        limit_micros: u64,
        committed_micros: u64,
        requested_micros: u64,
    },
    /// Separate semantic-indexing backfill spending cap would be exceeded by this reservation.
    BackfillLimitExceeded {
        month: String,
        limit_micros: u64,
        committed_micros: u64,
        requested_micros: u64,
    },
    /// Separate Assistant Text Chat monthly spending cap would be exceeded by this reservation.
    AssistantChatLimitExceeded {
        month: String,
        limit_micros: u64,
        committed_micros: u64,
        requested_micros: u64,
    },
    /// ASST-C01: the separate monthly limit for calls would be exceeded by this reservation.
    AssistantCallLimitExceeded {
        month: String,
        limit_micros: u64,
        committed_micros: u64,
        requested_micros: u64,
    },
    /// Model has no known pricing while a hard monthly cap is configured.
    UnpricedUnderHardCap,
}

impl BudgetRefusal {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::MonthlyLimitExceeded { .. } => "budget_exceeded",
            Self::BackfillLimitExceeded { .. } => "backfill_budget_exceeded",
            Self::AssistantChatLimitExceeded { .. } => "assistant_chat_budget_exceeded",
            Self::AssistantCallLimitExceeded { .. } => "assistant_call_budget_exceeded",
            Self::UnpricedUnderHardCap => "unpriced_model",
        }
    }
}

/// Final outcome passed to [`settle`].
#[derive(Debug, Clone)]
pub enum Settlement {
    Completed {
        actual_micros: u64,
        input_tokens: u64,
        output_tokens: u64,
        audio_seconds: u32,
        attempts: i32,
    },
    Failed {
        actual_micros: u64,
        input_tokens: u64,
        output_tokens: u64,
        audio_seconds: u32,
        attempts: i32,
        error_code: &'static str,
    },
    Cancelled {
        attempts: i32,
    },
    /// Timeout or transport drop where the upstream provider may have billed the attempt.
    /// Holds `held_micros` in `reserved_micros` until explicitly reconciled.
    Uncertain {
        held_micros: u64,
        attempts: i32,
        error_code: &'static str,
    },
}

/// Per-feature monthly usage and cap breakdown shown on `/admin/ai` (`ASST-B03`).
#[derive(Debug, Clone, Serialize)]
pub struct FeatureBudgetUsage {
    pub limit_micros: Option<u64>,
    pub spent_micros: u64,
    pub reserved_micros: u64,
    pub remaining_micros: Option<u64>,
    pub limit_reached: bool,
    pub run_count: u64,
}

/// Workspace monthly budget & usage summary shown on `/admin/ai` (AI-B04).
#[derive(Debug, Clone, Serialize)]
pub struct MonthlyUsageSummary {
    pub month: String,
    pub limit_micros: Option<u64>,
    pub warning_percent: u64,
    pub spent_micros: u64,
    pub reserved_micros: u64,
    pub uncertain_micros: u64,
    pub remaining_micros: Option<u64>,
    pub approaching_limit: bool,
    pub limit_reached: bool,
    pub uncertain_run_count: u64,
    pub uncertain_runs: Vec<UncertainRunSummary>,
    pub by_capability: Vec<CapabilityUsageRow>,
    pub assistant_chat: FeatureBudgetUsage,
    pub assistant_call: FeatureBudgetUsage,
}

#[derive(Debug, Clone, Serialize, db::FromRow)]
pub struct UncertainRunSummary {
    pub id: Uuid,
    pub capability: String,
    pub provider: String,
    pub model: String,
    pub uncertain_micros: i64,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone, Serialize, db::FromRow)]
pub struct CapabilityUsageRow {
    pub capability: String,
    pub run_count: i64,
    pub spent_micros: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub audio_seconds: i64,
}

#[derive(Debug, Default, db::FromRow)]
struct BudgetMonthRow {
    reserved_micros: i64,
    spent_micros: i64,
}

#[derive(Debug, db::FromRow)]
struct LockedRunRow {
    id: Uuid,
    status: String,
    budget_month: String,
    reserved_micros: i64,
    uncertain_micros: i64,
    settled_at: Option<laravel::time::Timestamp>,
}

/// Current workspace budget month (`YYYY-MM`) computed in the workspace timezone using `laravel::now()`.
pub async fn current_month() -> laravel::Result<String> {
    let zone = settings::text("workspace.timezone").await?;
    let zoned = laravel::now().in_tz(&zone).or_else(|_| laravel::now().in_tz("UTC"))?;
    let date = zoned.date();

    Ok(format!("{:04}-{:02}", date.year(), date.month()))
}

async fn configured_limit_micros() -> laravel::Result<Option<u64>> {
    let value = settings::get("ai.monthly_budget_micros").await?;

    Ok(value.as_u64())
}

async fn configured_backfill_limit_micros() -> laravel::Result<Option<u64>> {
    let value = settings::get("ai.semantic_backfill_budget_micros").await?;

    Ok(value.as_u64())
}

async fn configured_assistant_chat_limit_micros() -> laravel::Result<Option<u64>> {
    let value = settings::get("ai.assistant_chat_monthly_budget_micros").await?;

    Ok(value.as_u64())
}

async fn configured_assistant_call_limit_micros() -> laravel::Result<Option<u64>> {
    let value = settings::get("ai.assistant_call_monthly_budget_micros").await?;

    Ok(value.as_u64())
}

async fn configured_warning_percent() -> laravel::Result<u64> {
    Ok(settings::whole("ai.budget_warning_percent").await?.clamp(1, 99))
}

/// AI-B04: atomically reserve worst-case cost in integer micro-dollars under a workspace-month row lock
/// before enqueuing or issuing any paid AI call.
pub async fn reserve(request: ReservationRequest) -> laravel::Result<Result<BudgetReservation, BudgetRefusal>> {
    let month = current_month().await?;
    let limit = configured_limit_micros().await?;
    let backfill_limit = if matches!(request.capability.as_str(), "embedding_backfill" | "search_alias_index") {
        configured_backfill_limit_micros().await?
    } else {
        None
    };
    let assistant_chat_limit = if request.capability == "assistant_chat" {
        configured_assistant_chat_limit_micros().await?
    } else {
        None
    };
    let assistant_call_limit = if request.capability == "assistant_call" {
        configured_assistant_call_limit_micros().await?
    } else {
        None
    };
    let warning_percent = configured_warning_percent().await?;

    let any_cap =
        limit.is_some() || backfill_limit.is_some() || assistant_chat_limit.is_some() || assistant_call_limit.is_some();

    let reserved_micros = match request.max_cost_micros {
        Some(cost) => cost,
        None if any_cap => return Ok(Err(BudgetRefusal::UnpricedUnderHardCap)),
        None => 0,
    };

    let now = laravel::now();
    let reserved_i64 = i64::try_from(reserved_micros).unwrap_or(i64::MAX);

    let outcome = db::transaction(async |tx| {
        db::query!(
            tx,
            "INSERT INTO ai_budget_months (month, reserved_micros, spent_micros, created_at, updated_at)
             VALUES ({month}, 0, 0, {now}, {now})
             ON CONFLICT (month) DO NOTHING"
        )
        .statement()
        .await?;

        let row = db::query!(
            tx,
            "SELECT reserved_micros, spent_micros FROM ai_budget_months WHERE month = {month} FOR UPDATE"
        )
        .select_one_as::<BudgetMonthRow>()
        .await?
        .unwrap_or_default();

        let spent = u64::try_from(row.spent_micros.max(0)).unwrap_or(0);
        let currently_reserved = u64::try_from(row.reserved_micros.max(0)).unwrap_or(0);
        let committed = spent.saturating_add(currently_reserved);

        if let Some(cap) = limit
            && committed.saturating_add(reserved_micros) > cap
        {
            return Ok(Err(BudgetRefusal::MonthlyLimitExceeded {
                month: month.clone(),
                limit_micros: cap,
                committed_micros: committed,
                requested_micros: reserved_micros,
            }));
        }

        if let Some(cap) = backfill_limit {
            let backfill_committed_i64: i64 = db::query!(
                tx,
                "SELECT COALESCE(SUM(
                    CASE
                        WHEN status = 'reserved' THEN reserved_micros
                        WHEN status = 'uncertain' THEN uncertain_micros
                        ELSE actual_micros
                    END
                ), 0)::BIGINT
                 FROM ai_runs
                 WHERE budget_month = {month} AND capability IN ('embedding_backfill','search_alias_index')"
            )
            .scalar()
            .await?
            .unwrap_or(0);
            let backfill_committed = u64::try_from(backfill_committed_i64.max(0)).unwrap_or(0);
            if backfill_committed.saturating_add(reserved_micros) > cap {
                return Ok(Err(BudgetRefusal::BackfillLimitExceeded {
                    month: month.clone(),
                    limit_micros: cap,
                    committed_micros: backfill_committed,
                    requested_micros: reserved_micros,
                }));
            }
        }

        if let Some(cap) = assistant_chat_limit {
            let chat_committed = capability_committed_in_tx(tx, &month, "assistant_chat").await?;
            if chat_committed.saturating_add(reserved_micros) > cap {
                return Ok(Err(BudgetRefusal::AssistantChatLimitExceeded {
                    month: month.clone(),
                    limit_micros: cap,
                    committed_micros: chat_committed,
                    requested_micros: reserved_micros,
                }));
            }
        }

        if let Some(cap) = assistant_call_limit {
            let call_committed = capability_committed_in_tx(tx, &month, "assistant_call").await?;
            if call_committed.saturating_add(reserved_micros) > cap {
                return Ok(Err(BudgetRefusal::AssistantCallLimitExceeded {
                    month: month.clone(),
                    limit_micros: cap,
                    committed_micros: call_committed,
                    requested_micros: reserved_micros,
                }));
            }
        }

        let new_reserved = currently_reserved.saturating_add(reserved_micros);
        let new_reserved_i64 = i64::try_from(new_reserved).unwrap_or(i64::MAX);

        db::query!(
            tx,
            "UPDATE ai_budget_months SET reserved_micros = {new_reserved_i64}, updated_at = {now} WHERE month = {month}"
        )
        .update()
        .await?;

        let run = create!(AiRun {
            actor_id: request.actor_id,
            capability: &request.capability,
            source_type: request.source_type,
            source_id: request.source_id,
            source_revision: request.source_revision,
            generation: request.generation,
            provider: &request.provider,
            model: &request.model,
            destination_kind: &request.destination_kind,
            destination_label: &request.destination_label,
            status: AiRun::STATUS_RESERVED,
            budget_month: &month,
            reserved_micros: reserved_i64,
            actual_micros: 0_i64,
            uncertain_micros: 0_i64,
            input_tokens: 0_i64,
            output_tokens: 0_i64,
            audio_seconds: 0_i32,
            attempts: 0_i32,
            error_code: None,
            settled_at: None,
        })
        .await?;

        let projected = spent.saturating_add(new_reserved);
        let approaching_limit = limit.is_some_and(|cap| {
            cap > 0
                && u128::from(projected).saturating_mul(100)
                    >= u128::from(cap).saturating_mul(u128::from(warning_percent))
        });

        Ok(Ok(BudgetReservation {
            run_id: run.id,
            budget_month: month.clone(),
            reserved_micros,
            approaching_limit,
        }))
    })
    .await?;

    announce(&outcome, &month).await;

    Ok(outcome)
}

/// AI-B13: the reservation is committed by now, so a notification that cannot be written is only logged.
async fn announce(outcome: &Result<BudgetReservation, BudgetRefusal>, month: &str) {
    let month = month.to_owned();
    tell(match outcome {
        Ok(reservation) if reservation.approaching_limit => AiBudgetNearlySpent { month }.dispatch().await,
        Err(BudgetRefusal::MonthlyLimitExceeded { .. }) => AiBudgetRefused { month }.dispatch().await,
        _ => Ok(()),
    });
}

fn tell(told: laravel::Result<()>) {
    if let Err(error) = told {
        tracing::warn!(%error, "A budget notification was not sent");
    }
}

/// AI-B04: settle an `ai_runs` reservation at most once, releasing unused funds or holding uncertain charges.
pub async fn settle(run_id: Uuid, settlement: Settlement) -> laravel::Result<bool> {
    let now = laravel::now();

    db::transaction(async |tx| {
        let Some(run) = db::query!(
            tx,
            "SELECT id, status, budget_month, reserved_micros, uncertain_micros, settled_at
             FROM ai_runs WHERE id = {run_id} FOR UPDATE"
        )
        .select_one_as::<LockedRunRow>()
        .await?
        else {
            return Ok(false);
        };

        // Idempotent settlement: a run already settled (or already held uncertain unless reconciling) is a no-op.
        if run.settled_at.is_some() || run.status == AiRun::STATUS_UNCERTAIN {
            return Ok(false);
        }

        let budget_month = run.budget_month;
        let run_row_id = run.id;

        let month_row = db::query!(
            tx,
            "SELECT reserved_micros, spent_micros FROM ai_budget_months WHERE month = {budget_month} FOR UPDATE"
        )
        .select_one_as::<BudgetMonthRow>()
        .await?
        .unwrap_or_default();

        let month_reserved = u64::try_from(month_row.reserved_micros.max(0)).unwrap_or(0);
        let month_spent = u64::try_from(month_row.spent_micros.max(0)).unwrap_or(0);
        let run_reserved = u64::try_from(run.reserved_micros.max(0)).unwrap_or(0);

        match settlement {
            Settlement::Completed {
                actual_micros,
                input_tokens,
                output_tokens,
                audio_seconds,
                attempts,
            } => {
                let next_reserved = i64::try_from(month_reserved.saturating_sub(run_reserved)).unwrap_or(0);
                let next_spent = i64::try_from(month_spent.saturating_add(actual_micros)).unwrap_or(i64::MAX);
                let actual_i64 = i64::try_from(actual_micros).unwrap_or(i64::MAX);
                let in_tok = i64::try_from(input_tokens).unwrap_or(i64::MAX);
                let out_tok = i64::try_from(output_tokens).unwrap_or(i64::MAX);
                let audio_sec = i32::try_from(audio_seconds).unwrap_or(i32::MAX);
                let status = AiRun::STATUS_COMPLETED;

                db::query!(
                    tx,
                    "UPDATE ai_budget_months SET reserved_micros = {next_reserved}, spent_micros = {next_spent}, updated_at = {now} WHERE month = {budget_month}"
                )
                .update()
                .await?;

                db::query!(
                    tx,
                    "UPDATE ai_runs
                     SET status = {status}, actual_micros = {actual_i64}, uncertain_micros = 0, input_tokens = {in_tok},
                         output_tokens = {out_tok}, audio_seconds = {audio_sec}, attempts = {attempts}, error_code = NULL,
                         settled_at = {now}, updated_at = {now}
                     WHERE id = {run_row_id}"
                )
                .update()
                .await?;
            }
            Settlement::Failed {
                actual_micros,
                input_tokens,
                output_tokens,
                audio_seconds,
                attempts,
                error_code,
            } => {
                let next_reserved = i64::try_from(month_reserved.saturating_sub(run_reserved)).unwrap_or(0);
                let next_spent = i64::try_from(month_spent.saturating_add(actual_micros)).unwrap_or(i64::MAX);
                let actual_i64 = i64::try_from(actual_micros).unwrap_or(i64::MAX);
                let in_tok = i64::try_from(input_tokens).unwrap_or(i64::MAX);
                let out_tok = i64::try_from(output_tokens).unwrap_or(i64::MAX);
                let audio_sec = i32::try_from(audio_seconds).unwrap_or(i32::MAX);
                let status = AiRun::STATUS_FAILED;

                db::query!(
                    tx,
                    "UPDATE ai_budget_months SET reserved_micros = {next_reserved}, spent_micros = {next_spent}, updated_at = {now} WHERE month = {budget_month}"
                )
                .update()
                .await?;

                db::query!(
                    tx,
                    "UPDATE ai_runs
                     SET status = {status}, actual_micros = {actual_i64}, uncertain_micros = 0, input_tokens = {in_tok},
                         output_tokens = {out_tok}, audio_seconds = {audio_sec}, attempts = {attempts}, error_code = {error_code},
                         settled_at = {now}, updated_at = {now}
                     WHERE id = {run_row_id}"
                )
                .update()
                .await?;
            }
            Settlement::Cancelled { attempts } => {
                let next_reserved = i64::try_from(month_reserved.saturating_sub(run_reserved)).unwrap_or(0);
                let status = AiRun::STATUS_CANCELLED;

                db::query!(
                    tx,
                    "UPDATE ai_budget_months SET reserved_micros = {next_reserved}, updated_at = {now} WHERE month = {budget_month}"
                )
                .update()
                .await?;

                db::query!(
                    tx,
                    "UPDATE ai_runs
                     SET status = {status}, actual_micros = 0, uncertain_micros = 0, attempts = {attempts},
                         error_code = 'cancelled', settled_at = {now}, updated_at = {now}
                     WHERE id = {run_row_id}"
                )
                .update()
                .await?;
            }
            Settlement::Uncertain {
                held_micros,
                attempts,
                error_code,
            } => {
                // Keep the uncertain hold inside `ai_budget_months.reserved_micros` until reconciled.
                let held = held_micros.min(run_reserved);
                let released = run_reserved.saturating_sub(held);
                let next_reserved = i64::try_from(month_reserved.saturating_sub(released)).unwrap_or(0);
                let held_i64 = i64::try_from(held).unwrap_or(i64::MAX);
                let status = AiRun::STATUS_UNCERTAIN;

                db::query!(
                    tx,
                    "UPDATE ai_budget_months SET reserved_micros = {next_reserved}, updated_at = {now} WHERE month = {budget_month}"
                )
                .update()
                .await?;

                db::query!(
                    tx,
                    "UPDATE ai_runs
                     SET status = {status}, uncertain_micros = {held_i64}, attempts = {attempts}, error_code = {error_code}, updated_at = {now}
                     WHERE id = {run_row_id}"
                )
                .update()
                .await?;
            }
        }

        Ok(true)
    })
    .await
}

/// AI-B04: the reservation of one streamed call. One that is dropped before it was settled, because the stream was cut
/// short or something failed on the way, settles itself.
pub struct StreamHold {
    run_id: Uuid,
    reserved_micros: u64,
    /// The provider has started answering, so a call that is cut short may still be charged.
    pub saw_output: bool,
    pub attempts: i32,
    /// What the call has used so far, erring high, when the caller can tell. Held instead of the whole reservation.
    pub used_micros: Option<u64>,
    settled: bool,
}

impl StreamHold {
    pub fn new(reservation: &BudgetReservation) -> Self {
        Self {
            run_id: reservation.run_id,
            reserved_micros: reservation.reserved_micros,
            saw_output: false,
            attempts: 1,
            used_micros: None,
            settled: false,
        }
    }

    pub async fn settle(&mut self, settlement: Settlement) -> laravel::Result<()> {
        settle(self.run_id, settlement).await?;
        self.settled = true;

        Ok(())
    }

    /// The provider failed. What it charges is unknown once it started answering, or when it never replied in time.
    pub async fn fail(&mut self, reason: &'static str) -> laravel::Result<()> {
        let settlement = if self.saw_output || reason == "timeout" {
            Settlement::Uncertain {
                held_micros: self.used_micros.unwrap_or(self.reserved_micros),
                attempts: self.attempts,
                error_code: reason,
            }
        } else {
            Settlement::Failed {
                actual_micros: 0,
                input_tokens: 0,
                output_tokens: 0,
                audio_seconds: 0,
                attempts: self.attempts,
                error_code: reason,
            }
        };

        self.settle(settlement).await
    }

    /// The reader stopped it. Providers report usage only at the end, so the caller's estimate is charged.
    pub async fn stop(&mut self, estimated_micros: u64, input_tokens: u64, output_tokens: u64) -> laravel::Result<()> {
        if !self.saw_output {
            return self.abandon().await;
        }

        self.settle(Settlement::Failed {
            actual_micros: estimated_micros.min(self.reserved_micros),
            input_tokens,
            output_tokens,
            audio_seconds: 0,
            attempts: self.attempts,
            error_code: "stopped",
        })
        .await
    }

    /// The call ended with no word from the provider.
    pub async fn abandon(&mut self) -> laravel::Result<()> {
        self.settle(self.cut_short()).await
    }

    fn cut_short(&self) -> Settlement {
        if self.saw_output {
            Settlement::Uncertain {
                held_micros: self.used_micros.unwrap_or(self.reserved_micros),
                attempts: self.attempts,
                error_code: "aborted",
            }
        } else {
            Settlement::Cancelled {
                attempts: self.attempts,
            }
        }
    }
}

impl Drop for StreamHold {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        let run_id = self.run_id;
        let settlement = self.cut_short();

        // Refused only while the app shuts down; `settle_abandoned` finds the reservation later.
        let _ = task::background(async move { settle(run_id, settlement).await.map(|_| ()) });
    }
}

/// AI-B04: a crash or a restart leaves a streamed call's reservation open for ever. No stream runs for an hour, so one
/// that old is held as uncertain for an administrator to reconcile. Queued work, which may wait longer, is left alone.
pub async fn settle_abandoned() -> laravel::Result<()> {
    let before = (laravel::now() - 1.hours()).timestamp();
    let runs = AiRun::query()
        .filter(AiRun::status.eq(AiRun::STATUS_RESERVED) & AiRun::created_at.lt(before))
        .filter(AiRun::capability.is_in(["assistant_chat", "note_improve"]))
        .get()
        .await?;

    for run in runs {
        settle(
            run.id,
            Settlement::Uncertain {
                held_micros: u64::try_from(run.reserved_micros).unwrap_or(0),
                attempts: 1,
                error_code: "abandoned",
            },
        )
        .await?;
    }

    Ok(())
}

/// AI-B04: reconcile an uncertain hold once the final charge (possibly `0`) is confirmed.
pub async fn reconcile_uncertain(run_id: Uuid, confirmed_micros: u64, actor: Option<&User>) -> laravel::Result<bool> {
    let now = laravel::now();

    db::transaction(async |tx| {
        let Some(run) = db::query!(
            tx,
            "SELECT id, status, budget_month, reserved_micros, uncertain_micros, settled_at
             FROM ai_runs WHERE id = {run_id} FOR UPDATE"
        )
        .select_one_as::<LockedRunRow>()
        .await?
        else {
            return Ok(false);
        };

        if run.settled_at.is_some() || run.status != AiRun::STATUS_UNCERTAIN {
            return Ok(false);
        }

        let budget_month = run.budget_month;
        let run_row_id = run.id;

        let month_row = db::query!(
            tx,
            "SELECT reserved_micros, spent_micros FROM ai_budget_months WHERE month = {budget_month} FOR UPDATE"
        )
        .select_one_as::<BudgetMonthRow>()
        .await?
        .unwrap_or_default();

        let month_reserved = u64::try_from(month_row.reserved_micros.max(0)).unwrap_or(0);
        let month_spent = u64::try_from(month_row.spent_micros.max(0)).unwrap_or(0);
        let held = u64::try_from(run.uncertain_micros.max(0)).unwrap_or(0);

        let next_reserved = i64::try_from(month_reserved.saturating_sub(held)).unwrap_or(0);
        let next_spent = i64::try_from(month_spent.saturating_add(confirmed_micros)).unwrap_or(i64::MAX);
        let confirmed_i64 = i64::try_from(confirmed_micros).unwrap_or(i64::MAX);
        let status = AiRun::STATUS_RECONCILED;

        db::query!(
            tx,
            "UPDATE ai_budget_months SET reserved_micros = {next_reserved}, spent_micros = {next_spent}, updated_at = {now} WHERE month = {budget_month}"
        )
        .update()
        .await?;

        db::query!(
            tx,
            "UPDATE ai_runs
             SET status = {status}, actual_micros = {confirmed_i64}, uncertain_micros = 0, settled_at = {now}, updated_at = {now}
             WHERE id = {run_row_id}"
        )
        .update()
        .await?;

        audit::record_change(
            actor,
            "ai_runs.reconciled",
            AuditEntry::WORKSPACE,
            json!({
                "run_id": run_row_id,
                "budget_month": budget_month,
                "released_micros": held,
                "confirmed_micros": confirmed_micros,
            }),
        )
        .await?;

        Ok(true)
    })
    .await
}

/// AI-B21: where the month stands against its limit: what is spent, with what running calls hold.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Standing {
    pub used_micros: u64,
    pub limit_micros: Option<u64>,
    pub approaching_limit: bool,
    pub limit_reached: bool,
}

impl Standing {
    fn of(used_micros: u64, limit_micros: Option<u64>, warning_percent: u64) -> Self {
        Self {
            used_micros,
            limit_micros,
            approaching_limit: limit_micros.is_some_and(|cap| {
                cap > 0
                    && u128::from(used_micros).saturating_mul(100)
                        >= u128::from(cap).saturating_mul(u128::from(warning_percent))
            }),
            limit_reached: limit_micros.is_some_and(|cap| used_micros >= cap),
        }
    }
}

/// Whether an Assistant reply of this cost would be let through now. Holds nothing: `reserve` still decides.
pub async fn has_room_for_chat(max_cost_micros: Option<u64>) -> laravel::Result<bool> {
    let limit = configured_limit_micros().await?;
    let chat_limit = configured_assistant_chat_limit_micros().await?;
    if limit.is_none() && chat_limit.is_none() {
        return Ok(true);
    }
    let Some(cost) = max_cost_micros else {
        return Ok(false);
    };

    let month = current_month().await?;
    let used = standing().await?.used_micros;
    let chat_used = db::transaction(async |tx| capability_committed_in_tx(tx, &month, "assistant_chat").await).await?;
    let fits = |used: u64, cap: Option<u64>| cap.is_none_or(|cap| used.saturating_add(cost) <= cap);

    if !fits(used, limit) {
        // AI-B13: refused here, the call never reaches `reserve`, which would have told the administrators.
        tell(AiBudgetRefused { month }.dispatch().await);
        return Ok(false);
    }

    Ok(fits(chat_used, chat_limit))
}

/// One read by primary key, light enough for every page an administrator opens.
pub async fn standing() -> laravel::Result<Standing> {
    let month = current_month().await?;
    let used = db::query!("SELECT reserved_micros, spent_micros FROM ai_budget_months WHERE month = {month}")
        .select_one_as::<BudgetMonthRow>()
        .await?
        .map_or(0, |row| {
            row.spent_micros.max(0).unsigned_abs() + row.reserved_micros.max(0).unsigned_abs()
        });

    Ok(Standing::of(
        used,
        configured_limit_micros().await?,
        configured_warning_percent().await?,
    ))
}

/// Current-month usage and budget overview for `/admin/ai`.
pub async fn monthly_summary() -> laravel::Result<MonthlyUsageSummary> {
    let month = current_month().await?;
    let limit_micros = configured_limit_micros().await?;
    let warning_percent = configured_warning_percent().await?;
    let uncertain_status = AiRun::STATUS_UNCERTAIN;

    let row = db::query!("SELECT reserved_micros, spent_micros FROM ai_budget_months WHERE month = {month}")
        .select_one_as::<BudgetMonthRow>()
        .await?;

    let spent_micros = row
        .as_ref()
        .map_or(0, |r| u64::try_from(r.spent_micros.max(0)).unwrap_or(0));
    let reserved_micros = row
        .as_ref()
        .map_or(0, |r| u64::try_from(r.reserved_micros.max(0)).unwrap_or(0));

    let uncertain_micros: i64 = db::query!(
        "SELECT COALESCE(SUM(uncertain_micros), 0)::BIGINT FROM ai_runs WHERE budget_month = {month} AND status = {uncertain_status}"
    )
    .scalar()
    .await?
    .unwrap_or(0);
    let uncertain_run_count: i64 =
        db::query!("SELECT COUNT(*)::BIGINT FROM ai_runs WHERE budget_month = {month} AND status = {uncertain_status}")
            .scalar()
            .await?
            .unwrap_or(0);

    let uncertain_runs = db::query!(
        "SELECT id, capability, provider, model, uncertain_micros, created_at
         FROM ai_runs
         WHERE budget_month = {month} AND status = {uncertain_status}
         ORDER BY created_at DESC
         LIMIT 20"
    )
    .select_as::<UncertainRunSummary>()
    .await?;

    let by_capability = db::query!(
        "SELECT capability,
                COUNT(*)::BIGINT AS run_count,
                COALESCE(SUM(actual_micros), 0)::BIGINT AS spent_micros,
                COALESCE(SUM(input_tokens), 0)::BIGINT AS input_tokens,
                COALESCE(SUM(output_tokens), 0)::BIGINT AS output_tokens,
                COALESCE(SUM(audio_seconds), 0)::BIGINT AS audio_seconds
         FROM ai_runs
         WHERE budget_month = {month}
         GROUP BY capability
         ORDER BY spent_micros DESC, capability ASC"
    )
    .select_as::<CapabilityUsageRow>()
    .await?;

    let committed = spent_micros.saturating_add(reserved_micros);
    let remaining_micros = limit_micros.map(|cap| cap.saturating_sub(committed));
    let standing = Standing::of(committed, limit_micros, warning_percent);

    let assistant_chat = feature_usage(
        &month,
        "assistant_chat",
        configured_assistant_chat_limit_micros().await?,
    )
    .await?;

    let assistant_call = feature_usage(
        &month,
        "assistant_call",
        configured_assistant_call_limit_micros().await?,
    )
    .await?;

    Ok(MonthlyUsageSummary {
        month,
        limit_micros,
        warning_percent,
        spent_micros,
        reserved_micros,
        uncertain_micros: u64::try_from(uncertain_micros.max(0)).unwrap_or(0),
        remaining_micros,
        approaching_limit: standing.approaching_limit,
        limit_reached: standing.limit_reached,
        uncertain_run_count: u64::try_from(uncertain_run_count.max(0)).unwrap_or(0),
        uncertain_runs,
        by_capability,
        assistant_chat,
        assistant_call,
    })
}

async fn capability_committed_in_tx(
    tx: &mut db::Transaction<'_>,
    month: &str,
    capability: &str,
) -> laravel::Result<u64> {
    let committed: i64 = db::query!(
        tx,
        "SELECT COALESCE(SUM(
            CASE
                WHEN status = 'reserved' THEN reserved_micros
                WHEN status = 'uncertain' THEN uncertain_micros
                ELSE actual_micros
            END
        ), 0)::BIGINT
         FROM ai_runs
         WHERE budget_month = {month} AND capability = {capability}"
    )
    .scalar()
    .await?
    .unwrap_or(0);

    Ok(u64::try_from(committed.max(0)).unwrap_or(0))
}

#[derive(Debug, Default, db::FromRow)]
struct FeatureTotalsRow {
    run_count: i64,
    spent_micros: i64,
    reserved_micros: i64,
}

async fn feature_usage(
    month: &str,
    capability: &str,
    limit_micros: Option<u64>,
) -> laravel::Result<FeatureBudgetUsage> {
    let row = db::query!(
        "SELECT COUNT(*)::BIGINT AS run_count,
                COALESCE(SUM(actual_micros), 0)::BIGINT AS spent_micros,
                COALESCE(SUM(
                    CASE
                        WHEN status = 'reserved' THEN reserved_micros
                        WHEN status = 'uncertain' THEN uncertain_micros
                        ELSE 0
                    END
                ), 0)::BIGINT AS reserved_micros
         FROM ai_runs
         WHERE budget_month = {month} AND capability = {capability}"
    )
    .select_one_as::<FeatureTotalsRow>()
    .await?
    .unwrap_or_default();

    let spent_micros = u64::try_from(row.spent_micros.max(0)).unwrap_or(0);
    let reserved_micros = u64::try_from(row.reserved_micros.max(0)).unwrap_or(0);
    let committed = spent_micros.saturating_add(reserved_micros);

    Ok(FeatureBudgetUsage {
        limit_micros,
        spent_micros,
        reserved_micros,
        remaining_micros: limit_micros.map(|cap| cap.saturating_sub(committed)),
        limit_reached: limit_micros.is_some_and(|cap| committed >= cap),
        run_count: u64::try_from(row.run_count.max(0)).unwrap_or(0),
    })
}
