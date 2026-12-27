use super::*;

#[laravel::query]
pub struct RecentQuery {
    #[validate(max_length(512))]
    pub records: Option<String>,
}

impl RecentQuery {
    pub async fn run(&self, user: &User) -> laravel::Result<SearchResult> {
        let Some(records) = self.records.as_deref() else {
            return Ok(SearchResult::default());
        };
        let Ok(keys) = serde_json::from_str::<Vec<Identity>>(records) else {
            return Ok(SearchResult::default());
        };
        if keys.len() > 5 || keys.is_empty() {
            return Ok(SearchResult::default());
        }
        let Some(user) = User::find(user.id).await?.filter(|u| u.is_active) else {
            return Ok(SearchResult::default());
        };
        let viewer = user.live_viewer_scope().await?;
        let mut visible = load(&user, viewer, &keys).await?;
        let hits = keys.into_iter().filter_map(|key| visible.remove(&key)).collect();
        Ok(SearchResult {
            hits,
            unavailable: Vec::new(),
            reranked: false,
        })
    }
}

pub(super) async fn retain_current(
    user: &User,
    viewer: Option<ViewerScope>,
    mut hits: Vec<Hit>,
) -> laravel::Result<Vec<Hit>> {
    let Some(current) = User::find(user.id).await?.filter(|u| u.is_active) else {
        return Ok(Vec::new());
    };
    if current.live_viewer_scope().await? != viewer {
        return Ok(Vec::new());
    }
    let keys: Vec<_> = hits.iter().map(Hit::identity).collect();
    let visible = load(&current, viewer, &keys).await?;
    hits.retain(|hit| {
        visible.get(&hit.identity()).is_some_and(|fresh| {
            fresh.revision == hit.revision
                && fresh.title == hit.title
                && fresh.subtitle == hit.subtitle
                && fresh.href == hit.href
        })
    });
    Ok(hits)
}

async fn load(user: &User, viewer: Option<ViewerScope>, keys: &[Identity]) -> laravel::Result<HashMap<Identity, Hit>> {
    let ids = |kind| {
        keys.iter()
            .filter(|key| key.kind == kind)
            .map(|key| key.id)
            .collect::<Vec<_>>()
    };
    let mut visible = HashMap::new();
    let mut add = |mut hit: Hit| {
        hit.excerpt = None;
        visible.insert(hit.identity(), hit);
    };
    let keys = ids(SearchKind::Tasks);
    if !keys.is_empty() && user.can(TaskPolicy::view_any, ()).await? {
        for row in Task::query()
            .filter(Task::id.is_in(&keys) & Task::live())
            .filter(tasks::live_parent())
            .filter(Task::directly_visible_to(viewer))
            .with_where(
                Task::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .get()
            .await?
        {
            add(task_to_hit(row, "", false));
        }
    }
    let keys = ids(SearchKind::Notes);
    if !keys.is_empty() && user.can(NotePolicy::view_any, ()).await? {
        for row in Note::query()
            .filter(Note::id.is_in(&keys) & Note::live())
            .filter(Note::visible_to(viewer))
            .get()
            .await?
        {
            add(note_to_hit(row, "", false));
        }
    }
    let keys = ids(SearchKind::People);
    if !keys.is_empty() && user.can(PersonPolicy::view_any, ()).await? {
        for row in Person::query()
            .filter(Person::id.is_in(&keys) & Person::live())
            .get()
            .await?
        {
            add(person_to_hit(row, ""));
        }
    }
    let keys = ids(SearchKind::Committees);
    if !keys.is_empty() && user.can(CommitteePolicy::view_any, ()).await? {
        for row in Committee::query()
            .filter(Committee::id.is_in(&keys) & Committee::live())
            .filter(Committee::visible_to(viewer))
            .get()
            .await?
        {
            add(committee_to_hit(row, "", false));
        }
    }
    let keys = ids(SearchKind::Decisions);
    if !keys.is_empty() && user.can(CommitteePolicy::view_any, ()).await? {
        for row in CommitteeDecision::query()
            .filter(CommitteeDecision::id.is_in(&keys) & CommitteeDecision::live())
            .with_required_where(
                CommitteeDecision::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .get()
            .await?
        {
            add(decision_to_hit(row, "", false));
        }
    }
    let keys = ids(SearchKind::Kpis);
    if !keys.is_empty() && user.can(KpiPolicy::view_any, ()).await? {
        for row in Kpi::query()
            .filter(Kpi::id.is_in(&keys) & Kpi::live())
            .filter(Kpi::visible_to(viewer))
            .get()
            .await?
        {
            add(kpi_to_hit(row, "", false));
        }
    }
    Ok(visible)
}
