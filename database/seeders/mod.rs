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

    let today = today()?;

    create!(Task::factory() { title: "Review the quarterly budget", due_date: today, priority: TaskPriority::High })
        .await?;
    create!(Task::factory() { title: "Send the board pack", due_date: today.saturating_sub(2.days()), priority: TaskPriority::Urgent }).await?;
    create!(Task::factory() { title: "مراجعة محضر الاجتماع", due_date: today.saturating_add(3.days()) }).await?;
    create!(Task::factory() { title: "Plan the team offsite", description: "Dates, venue and a first agenda." })
        .await?;

    Ok(())
}
