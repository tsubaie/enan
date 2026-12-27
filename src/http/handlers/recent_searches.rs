use laravel::prelude::*;

use crate::actions::search::{RecentQuery, SearchResult};
use crate::models::User;

pub async fn index(user: Authenticated<User>, Query(query): Query<RecentQuery>) -> laravel::Result<Json<SearchResult>> {
    Ok(Json(query.run(&user).await?))
}
