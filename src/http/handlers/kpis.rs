use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use super::people::saved;
use crate::actions;
use crate::actions::kpis::{EditKpi, KpiDetail, KpiQuery, Named, NewKpi};
use crate::models::{Kpi, KpiPolicy, ObjectivePolicy, User};
use crate::support::kpis::{Compare, KpiSort, KpiView};
use crate::support::locale::Locale;
use crate::support::tasks::today;

#[laravel::input]
#[validate(authorize(KpiPolicy::view, route("kpi")))]
pub struct DeleteKpi {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
}

#[laravel::query]
pub struct KpiFilters {
    view: Option<KpiView>,
    #[validate(max_length(200))]
    q: Option<String>,
    sort: Option<KpiSort>,
    /// An objective's id, or `none` for the KPIs filed under no objective.
    #[validate(max_length(40))]
    objective: Option<String>,
    #[validate(max_length(100))]
    category: Option<String>,
    /// A person's id, or `none` for the KPIs nobody owns.
    #[validate(max_length(40))]
    owner: Option<String>,
    period: Option<Compare>,
    panel: Option<Uuid>,
}

#[derive(Serialize)]
struct Applied {
    view: KpiView,
    q: Option<String>,
    sort: Option<KpiSort>,
    objective: Option<String>,
    category: Option<String>,
    owner: Option<String>,
    period: Option<Compare>,
    default_view: KpiView,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<KpiFilters>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(KpiPolicy::view_any, ()).await?;

    let viewer = user.viewer_scope().await?;
    let query = KpiQuery {
        view: filters.view.unwrap_or_default(),
        search: filters.q.clone(),
        sort: filters.sort,
        objective: Named::parse(filters.objective.as_deref()),
        category: filters.category.clone(),
        owner: Named::parse(filters.owner.as_deref()),
        period: filters.period,
        viewer,
    };
    let applied = Applied {
        view: query.view,
        q: filters.q,
        sort: filters.sort,
        objective: filters.objective,
        category: filters.category,
        owner: filters.owner,
        period: filters.period,
        default_view: KpiView::default(),
    };
    let manages_objectives = user.can(ObjectivePolicy::manage, ()).await?;
    let share_measurement = needs_both_list_and_counts(&request);

    // Whenever both `kpis` and `counts` are rendered (full load or partial reload asking for both),
    // share one `measured()` pass instead of loading all KPIs, readings, and targets twice.
    let (kpis, counts) = if share_measurement {
        let (page, counts) = actions::kpis::list_and_counts(&query).await?;
        (
            inertia::scroll_with(async move || page),
            inertia::lazy(async move || counts),
        )
    } else {
        let counted = query.clone();
        (
            inertia::scroll_with(async move || actions::kpis::list(&query).await),
            inertia::lazy(async move || actions::kpis::counts(&counted).await),
        )
    };

    Ok(inertia::render(
        "kpis/Index",
        props! {
            kpis => kpis,
            counts => counts,
            filters => applied,
            detail => inertia::lazy(async move || open_record(&user, filters.panel).await),
            objectives => inertia::lazy(actions::objectives::options),
            categories => inertia::lazy(async move || actions::kpis::categories(viewer).await),
            assignees => inertia::lazy(actions::people::assignable),
            mentionable => inertia::defer(actions::people::directory),
            manages_objectives => manages_objectives,
            today => today()?,
            messages => Locale::of(&request).messages(&["common", "kpis", "tasks", "errors"]),
        },
    ))
}

fn needs_both_list_and_counts(request: &Request) -> bool {
    let header_contains = |name: &str, prop: &str| {
        request
            .header(name)
            .is_some_and(|value| value.split(',').any(|item| item.trim() == prop))
    };

    let included = request.header("x-inertia-partial-data").is_none()
        || (header_contains("x-inertia-partial-data", "kpis") && header_contains("x-inertia-partial-data", "counts"));
    let excluded =
        header_contains("x-inertia-partial-except", "kpis") || header_contains("x-inertia-partial-except", "counts");

    included && !excluded
}

async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<KpiDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(kpi) = Kpi::find(id).await? else {
        return Ok(None);
    };

    if !user.can(KpiPolicy::view, &kpi).await? {
        return Ok(None);
    }

    let can_comment = user.can(KpiPolicy::comment, &kpi).await?;

    actions::kpis::detail(kpi, user, can_comment).await.map(Some)
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewKpi>) -> laravel::Result<Redirect> {
    let kpi = actions::kpis::create(&user, input).await?;

    Ok(redirect!(index).with_query([("panel", kpi.id.to_string())]))
}

pub async fn update(user: Authenticated<User>, kpi: Kpi, Valid(input): Valid<EditKpi>) -> laravel::Result<Redirect> {
    user.authorize(KpiPolicy::update, &kpi).await?;

    saved(actions::kpis::update(&user, &kpi, input).await?)
}

pub async fn destroy(user: Authenticated<User>, kpi: Kpi, Valid(input): Valid<DeleteKpi>) -> laravel::Result<Redirect> {
    user.authorize(KpiPolicy::delete, &kpi).await?;

    saved(actions::kpis::delete(&user, &kpi, input.revision, input.op).await?)
}
