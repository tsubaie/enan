use laravel::prelude::*;

use crate::actions;
use crate::actions::people::Assignee;

/// MOBILE-B17: the people a task can be given to.
pub async fn index() -> laravel::Result<Json<Vec<Assignee>>> {
    actions::people::assignable().await.map(Json)
}
