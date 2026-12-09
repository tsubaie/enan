use app::http::handlers::health;
use laravel::testing::prelude::*;

#[laravel::test]
async fn admin_b54_health_reports_the_database_to_anyone(app: Application) -> laravel::Result<()> {
    app.get(route!(health::show)?)
        .await
        .assert_ok()
        .assert_json_path("db", true)
        .assert_json_missing_path("redis");

    Ok(())
}

fn app_on_a_redis_queue_that_is_down() -> Application {
    app::testing::configure()
        .with_env("QUEUE_CONNECTION", "redis")
        // Nothing listens on port 1.
        .with_env("REDIS_URL", "redis://127.0.0.1:1")
        .create()
}

#[laravel::test(app = app_on_a_redis_queue_that_is_down)]
async fn admin_b54_health_says_whether_the_queues_redis_answers(app: Application) -> laravel::Result<()> {
    app.get(route!(health::show)?)
        .await
        .assert_ok()
        .assert_json_path("db", true)
        .assert_json_path("redis", false);

    Ok(())
}
