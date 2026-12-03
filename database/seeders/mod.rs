use laravel::db::seeder;
use laravel::model::create;

use laravel::time::ToSpan;

use crate::models::{Task, TaskPriority, User};
use crate::support::tasks::today;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    // User::factory().count(10).create().await?;

    // The local administrator for trying the app; change the password after the first sign-in...
    create!(User::factory() {
        name: "Admin",
        email: "admin@example.local",
        password: "ChangeMe123!",
    })
    .await?;

    // A few tasks across the due-date bands, so the list has something to show locally...
    let today = today()?;

    create!(Task::factory() { title: "Review the quarterly budget", due_date: today, priority: TaskPriority::High })
        .await?;
    create!(Task::factory() { title: "Send the board pack", due_date: today.saturating_sub(2.days()), priority: TaskPriority::Urgent }).await?;
    create!(Task::factory() { title: "مراجعة محضر الاجتماع", due_date: today.saturating_add(3.days()) }).await?;
    create!(Task::factory() { title: "Plan the team offsite", description: "Dates, venue and a first agenda." })
        .await?;

    Ok(())
}
