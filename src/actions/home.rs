use laravel::pagination::Paginator;
use laravel::task;
use serde::Serialize;

use crate::actions::committees::{CommitteeQuery, CommitteeRow};
use crate::actions::kpis::{KpiQuery, KpiRow};
use crate::actions::notes::{NoteQuery, NoteRow};
use crate::actions::{committees, kpis, notes, tasks};
use crate::models::ViewerScope;
use crate::support::committees::{CommitteeSort, CommitteeView};
use crate::support::kpis::KpiView;
use crate::support::notes::NoteView;
use crate::support::tasks::today;

const SHOWN: usize = 5;

/// HOME-B01: every section the page draws, each with its count and its first rows.
#[derive(Debug, Serialize)]
pub struct Home {
    #[serde(flatten)]
    pub tasks: tasks::TaskHome,
    pub kpis: Section<KpiRow>,
    pub committees: Section<CommitteeRow>,
    pub notes: Section<NoteRow>,
}

#[derive(Debug, Serialize)]
pub struct Section<T> {
    pub count: u64,
    pub items: Vec<T>,
}

pub async fn summary(viewer: Option<ViewerScope>) -> laravel::Result<Home> {
    let kpi_query = KpiQuery {
        view: KpiView::Attention,
        search: None,
        sort: None,
        objective: None,
        category: None,
        owner: None,
        period: None,
        viewer,
    };
    let committee_query = CommitteeQuery {
        view: CommitteeView::Open,
        search: None,
        scope: None,
        sort: Some(CommitteeSort::OpenTasks),
        viewer,
    };
    let note_query = NoteQuery {
        view: NoteView::ThisWeek,
        sort: None,
        search: None,
        note_type: None,
        tag: None,
        person: None,
        committee: None,
        viewer,
    };
    let today = today()?;
    let (tasks, kpis, committees, notes) = task::try_join!(
        tasks::home(today, viewer),
        kpis::list(&kpi_query),
        committees::list_page(&committee_query, SHOWN as u64),
        notes::list_page(&note_query, SHOWN as u64),
    )?;

    Ok(Home {
        tasks,
        kpis: section(kpis),
        committees: section(committees),
        notes: section(notes),
    })
}

fn section<T>(page: Paginator<T>) -> Section<T> {
    Section {
        count: page.total(),
        items: page.into_items().into_iter().take(SHOWN).collect(),
    }
}
