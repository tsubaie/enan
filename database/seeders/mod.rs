mod kpis;
mod members;

pub use kpis::kpis;
pub use members::members;

use laravel::db::seeder;
use laravel::model::create;

use laravel::time::ToSpan;

use crate::config::workspace::Workspace;
use crate::models::{Role, Task, TaskPriority, User};
use crate::support::tasks::today;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    // The container seeds on every start: a database that has a member is left as it is.
    if User::query().exists().await? {
        return Ok(());
    }

    let config = laravel::config();
    let workspace = config.section::<Workspace>();

    let given = |value: &Option<String>| value.clone().filter(|value| !value.is_empty());

    let (email, password) = match (given(&workspace.admin_email), given(&workspace.admin_password)) {
        (Some(email), Some(password)) => (email.to_lowercase(), password),
        _ if config.app.env.is_local() => ("admin@example.local".to_owned(), "ChangeMe123!".to_owned()),
        _ => {
            return Err(laravel::Error::msg(
                "set ADMIN_EMAIL and ADMIN_PASSWORD to seed the first member",
            ));
        }
    };

    create!(User::factory() {
        name: "Admin",
        email: email,
        password: password,
        role: Role::Admin,
    })
    .await?;

    if !config.app.env.is_local() {
        return Ok(());
    }

    sample_tasks().await
}

pub async fn sample_tasks() -> laravel::Result<()> {
    let today = today()?;

    Task::factory()
        .titled("Review the quarterly budget")
        .due(today)
        .priority(TaskPriority::High)
        .create()
        .await?;
    Task::factory()
        .titled("Send the board pack")
        .due(today.saturating_sub(2.days()))
        .priority(TaskPriority::Urgent)
        .create()
        .await?;
    Task::factory()
        .titled("مراجعة محضر الاجتماع")
        .due(today.saturating_add(3.days()))
        .create()
        .await?;
    let title = "Plan the team offsite";
    let description = "Dates, venue and a first agenda.";
    create!(Task {
        title: title,
        description: description,
        search_text: crate::support::tasks::search_text(title, Some(description)),
    })
    .await?;

    Ok(())
}
