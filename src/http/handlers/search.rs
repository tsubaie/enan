use laravel::prelude::*;

use crate::actions::search::{SearchQuery, SearchResult};
use crate::models::User;

/// SEARCH-B01..B06: workspace-wide JSON search across all five modules.
pub async fn index(user: Authenticated<User>, Query(query): Query<SearchQuery>) -> laravel::Result<Json<SearchResult>> {
    Ok(Json(query.run(&user).await?))
}
