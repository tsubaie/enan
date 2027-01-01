use laravel::pagination::Paginator;
use laravel::str::Uuid;
use laravel::task;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use laravel::{cache, db};
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::kpis::{KpiQuery, KpiRow};
use crate::actions::tasks::{PastDay, TaskTrends};
use crate::actions::{kpis, tasks};
use crate::models::{Committee, CommitteeDecision, DecisionStatus, Kpi, Task, ViewerScope};
use crate::support::json_schema::Day;
use crate::support::kpis::{KpiSort, KpiView};
use crate::support::tasks::today;

const KPIS_SHOWN: usize = 20;
const DECISIONS_SHOWN: usize = 5;

/// HOME-B01: every section the page draws, each with its count and its first rows.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Home {
    #[serde(flatten)]
    pub tasks: tasks::TaskHome,
    pub kpis: Section<KpiRow>,
    pub decisions: Section<PendingDecision>,
    pub trends: Trends,
}

/// HOME-B20: each counter over two weeks, oldest first, ending with where it stands now.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Trends {
    pub today: Vec<u64>,
    pub overdue: Vec<u64>,
    pub waiting: Vec<u64>,
    pub kpis: Vec<u64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PendingDecision {
    pub id: Uuid,
    pub title: String,
    #[schemars(with = "Day")]
    pub decision_date: Date,
    pub committee_id: Uuid,
    pub committee_name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "SectionOf{T}")]
pub struct Section<T> {
    pub count: u64,
    pub items: Vec<T>,
}

/// HOME-B20: finished days hardly ever change, so each reader's are worked out once an hour, not on
/// every visit. Today's counts are never cached.
async fn past(today: Date, viewer: Option<ViewerScope>) -> laravel::Result<(TaskTrends, Vec<u64>)> {
    let reader = viewer.map_or_else(
        || "all".to_owned(),
        |scope| format!("{}:{}", scope.user_id, scope.person_id.unwrap_or_default()),
    );

    cache::remember(&format!("home:trends:{today}:{reader}"), 1.hour(), async || {
        let days = tasks::past_days(today)?;
        let (first_task, first_kpi): (Option<Timestamp>, Option<Timestamp>) =
            task::try_join!(Task::query().min(Task::created_at), Kpi::query().min(Kpi::created_at),)?;
        // Days before the first record are unknown, not zero: drawn, they would give every line the same climb.
        let since = |first: Option<Timestamp>| -> Vec<PastDay> {
            days.iter()
                .copied()
                .filter(|day| first.is_some_and(|first| first < day.end))
                .collect()
        };
        let (task_days, kpi_days) = (since(first_task), since(first_kpi));

        task::try_join!(
            tasks::trends(&task_days, viewer),
            kpis::attention_trend(&kpi_days, viewer),
        )
    })
    .await
}

pub async fn summary(viewer: Option<ViewerScope>) -> laravel::Result<Home> {
    let kpi_query = KpiQuery {
        view: KpiView::Attention,
        search: None,
        sort: Some(KpiSort::Status),
        objective: None,
        category: None,
        owner: None,
        period: None,
        viewer,
    };
    let today = today()?;
    let (tasks, kpis, decisions, (past, attention)) = task::try_join!(
        tasks::home(today, viewer),
        kpis::list(&kpi_query, Some(1)),
        pending_decisions(viewer),
        past(today, viewer),
    )?;
    let kpis = section(kpis);
    let until = |mut past: Vec<u64>, now: u64| {
        past.push(now);
        past
    };

    Ok(Home {
        trends: Trends {
            today: until(past.due, tasks.today.count + tasks.done_today),
            overdue: until(past.overdue, tasks.overdue.count),
            waiting: until(past.waiting, tasks.waiting.count),
            kpis: until(attention, kpis.count),
        },
        tasks,
        kpis,
        decisions,
    })
}

/// HOME-B17: scope the parent before counting and limiting decisions.
async fn pending_decisions(viewer: Option<ViewerScope>) -> laravel::Result<Section<PendingDecision>> {
    let page = CommitteeDecision::query()
        .filter(CommitteeDecision::live())
        .filter(CommitteeDecision::status.eq(DecisionStatus::PendingImplementation))
        .with_required_where(
            CommitteeDecision::committee,
            db::all([Some(Committee::active()), Committee::visible_to(viewer)]),
        )
        .order_by(CommitteeDecision::decision_date)
        .order_by(CommitteeDecision::id)
        .paginate(DECISIONS_SHOWN as u64)
        .await?;

    Ok(Section {
        count: page.total(),
        items: page
            .into_items()
            .into_iter()
            .filter_map(|decision| {
                let committee = decision.committee.try_loaded()?;
                Some(PendingDecision {
                    id: decision.id,
                    title: decision.title,
                    decision_date: decision.decision_date,
                    committee_id: decision.committee_id,
                    committee_name: committee.name.clone(),
                })
            })
            .collect(),
    })
}

fn section<T>(page: Paginator<T>) -> Section<T> {
    Section {
        count: page.total(),
        items: page.into_items().into_iter().take(KPIS_SHOWN).collect(),
    }
}
