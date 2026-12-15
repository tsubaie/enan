use laravel::prelude::*;

use crate::actions::search::{self, DEFAULT_LIMIT, SearchResult};
use crate::models::User;

#[laravel::query]
pub struct SearchQuery {
    #[validate(max_length(200))]
    q: Option<String>,
    #[validate(min_value(1), max_value(20))]
    limit: Option<usize>,
}

/// SEARCH-B01..B06: workspace-wide JSON search across all five modules.
pub async fn index(user: Authenticated<User>, Query(query): Query<SearchQuery>) -> laravel::Result<Json<SearchResult>> {
    let result = search::search(
        &user,
        query.q.as_deref().unwrap_or(""),
        query.limit.unwrap_or(DEFAULT_LIMIT),
    )
    .await?;

    Ok(Json(result))
}
