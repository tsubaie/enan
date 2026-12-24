use app::models::User;
use app::seeders;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_seed_refuses_to_make_a_known_admin_outside_local(_app: Application) -> laravel::Result<()> {
    assert!(seeders::database().await.is_err());
    assert_eq!(User::query().count().await?, 0);

    Ok(())
}

fn with_admin() -> Application {
    app::testing::configure()
        .with_env("ADMIN_EMAIL", "Owner@Example.com")
        .with_env("ADMIN_PASSWORD", "a-long-secret")
        .create()
}

#[laravel::test(app = with_admin)]
async fn the_seed_makes_the_named_member_once(_app: Application) -> laravel::Result<()> {
    seeders::database().await?;
    seeders::database().await?;

    assert_eq!(User::query().count().await?, 1);
    assert!(User::first_where(User::email.eq("owner@example.com")).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn search_b20_sample_tasks_index_their_actual_titles_and_descriptions(_app: Application) -> laravel::Result<()> {
    seeders::sample_tasks().await?;
    let tasks = app::models::Task::query().get().await?;
    assert_eq!(tasks.len(), 4);
    for task in tasks {
        assert_eq!(
            task.search_text,
            app::support::tasks::search_text(&task.title, task.description.as_deref())
        );
    }
    Ok(())
}
