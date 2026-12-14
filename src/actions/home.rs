pub mod achievements;

use laravel::pagination::Paginator;
use laravel::str::Uuid;
use laravel::task;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::actions::kpis::{KpiQuery, KpiRow};
use crate::actions::{kpis, tasks};
use crate::models::{Committee, CommitteeDecision, DecisionStatus, ViewerScope};
use crate::support::kpis::{KpiSort, KpiView};
use crate::support::tasks::today;

const SHOWN: usize = 5;

/// HOME-B01: every section the page draws, each with its count and its first rows.
#[derive(Debug, Serialize)]
pub struct Home {
    #[serde(flatten)]
    pub tasks: tasks::TaskHome,
    pub achievements: achievements::History,
    pub kpis: Section<KpiRow>,
    pub decisions: Section<PendingDecision>,
}

#[derive(Debug, Serialize)]
pub struct PendingDecision {
    pub id: Uuid,
    pub title: String,
    pub decision_date: Date,
    pub committee_id: Uuid,
    pub committee_name: String,
}

#[derive(Debug, Serialize)]
pub struct Section<T> {
    pub count: u64,
    pub items: Vec<T>,
}

pub async fn summary(viewer: Option<ViewerScope>, person: Option<Uuid>) -> laravel::Result<Home> {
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
    let (tasks, kpis, decisions, achievements) = task::try_join!(
        tasks::home(today, viewer),
        kpis::list(&kpi_query),
        pending_decisions(viewer),
        achievements::history(today, viewer, person),
    )?;

    Ok(Home {
        tasks,
        achievements,
        kpis: section(kpis),
        decisions,
    })
}

/// HOME-B17: scope the parent before counting and limiting decisions.
async fn pending_decisions(viewer: Option<ViewerScope>) -> laravel::Result<Section<PendingDecision>> {
    let visible = Committee::query()
        .filter(Committee::active())
        .filter(Committee::visible_to(viewer))
        .select_column(Committee::id);
    let page = CommitteeDecision::query()
        .filter(CommitteeDecision::live())
        .filter(CommitteeDecision::status.eq(DecisionStatus::PendingImplementation))
        .filter(CommitteeDecision::committee_id.is_in(visible))
        .with(CommitteeDecision::committee)
        .order_by(CommitteeDecision::decision_date)
        .order_by(CommitteeDecision::id)
        .paginate(SHOWN as u64)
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
        items: page.into_items().into_iter().take(SHOWN).collect(),
    }
}
