use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::task;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions;
use crate::actions::committees::{CommitteeCounts, CommitteeDetail, CommitteeFilters, CommitteeRow};
use crate::models::{Committee, CommitteePolicy, User};
use crate::support::committees::CommitteeView;
use crate::support::json_schema::{Day, Page};
use crate::support::tasks::today;

#[derive(Serialize, JsonSchema)]
pub struct Committees {
    #[schemars(with = "Day")]
    today: Date,
    view: CommitteeView,
    counts: CommitteeCounts,
    #[schemars(with = "Page<CommitteeRow>")]
    committees: Paginator<CommitteeRow>,
}

/// MOBILE-B25.
pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<CommitteeFilters>,
) -> laravel::Result<Json<Committees>> {
    user.authorize(CommitteePolicy::view_any, ()).await?;

    let query = filters.query(user.viewer_scope().await?);
    let (committees, counts) = task::try_join!(
        actions::committees::list(&query, None),
        actions::committees::counts(&query)
    )?;

    Ok(Json(Committees {
        today: today()?,
        view: query.view,
        counts,
        committees,
    }))
}

pub async fn show(user: Authenticated<User>, committee: Committee) -> laravel::Result<Json<CommitteeDetail>> {
    Ok(Json(
        actions::committees::open_record(&user, Some(committee.id))
            .await?
            .or_abort(404)?,
    ))
}
