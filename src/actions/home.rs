use laravel::pagination::Paginator;
use serde::Serialize;

use crate::actions::committees::{CommitteeQuery, CommitteeRow};
use crate::actions::kpis::{KpiQuery, KpiRow};
use crate::actions::notes::{NoteQuery, NoteRow};
use crate::actions::{committees, kpis, notes, tasks};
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

pub async fn summary() -> laravel::Result<Home> {
    let kpis = kpis::list(&KpiQuery {
        view: KpiView::Attention,
        search: None,
        sort: None,
        objective: None,
        category: None,
        owner: None,
        period: None,
    });
    let committees = committees::list(&CommitteeQuery {
        view: CommitteeView::Open,
        search: None,
        scope: None,
        sort: Some(CommitteeSort::OpenTasks),
    });
    let notes = notes::list(&NoteQuery {
        view: NoteView::ThisWeek,
        sort: None,
        search: None,
        note_type: None,
        tag: None,
        person: None,
        committee: None,
    });

    Ok(Home {
        tasks: tasks::home(today()?).await?,
        kpis: section(kpis.await?),
        committees: section(committees.await?),
        notes: section(notes.await?),
    })
}

fn section<T>(page: Paginator<T>) -> Section<T> {
    Section {
        count: page.total(),
        items: page.into_items().into_iter().take(SHOWN).collect(),
    }
}
