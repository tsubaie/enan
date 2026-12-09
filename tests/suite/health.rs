use app::http::handlers::health;
use std::net::TcpListener;
use std::time::{Duration, Instant};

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

fn app_on_a_redis_queue_that_never_replies() -> Application {
    // The kernel accepts connections on a bound port, but nothing ever reads them.
    let silent = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let url = format!("redis://{}", silent.local_addr().expect("its address"));
    std::mem::forget(silent);

    app::testing::configure()
        .with_env("QUEUE_CONNECTION", "redis")
        .with_env("REDIS_URL", url)
        .create()
}

#[laravel::test(app = app_on_a_redis_queue_that_never_replies)]
async fn admin_b54_a_stalled_redis_does_not_hold_up_health(app: Application) -> laravel::Result<()> {
    let started = Instant::now();

    app.get(route!(health::show)?)
        .await
        .assert_ok()
        .assert_json_path("redis", false);

    // The updater gives up after five seconds.
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "health took {:?}",
        started.elapsed()
    );

    Ok(())
}
