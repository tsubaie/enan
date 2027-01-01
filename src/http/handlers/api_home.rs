use laravel::prelude::*;
use laravel::task;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions;
use crate::actions::home::Home;
use crate::actions::tasks::TaskRow;
use crate::models::User;
use crate::support::json_schema::Day;
use crate::support::tasks::today;

#[derive(Serialize, JsonSchema)]
pub struct HomeAnswer {
    /// Not `today`, which is Home's own list of what is due.
    #[schemars(with = "Day")]
    date: Date,
    #[serde(flatten)]
    home: Home,
    week_tasks: Vec<TaskRow>,
}

/// MOBILE-B16: the web's Home, with the tasks behind each day of the week.
pub async fn show(user: Authenticated<User>) -> laravel::Result<Json<HomeAnswer>> {
    let viewer = user.viewer_scope().await?;
    let today = today()?;
    let (home, week_tasks) = task::try_join!(
        actions::home::summary(viewer),
        actions::tasks::week_tasks(today, viewer),
    )?;

    Ok(Json(HomeAnswer {
        date: today,
        home,
        week_tasks,
    }))
}
