use app::http::handlers::health;
use laravel::testing::prelude::*;

#[laravel::test]
async fn admin_b54_health_reports_the_database_to_anyone(app: Application) -> laravel::Result<()> {
    app.get(route!(health::show)?)
        .await
        .assert_ok()
        .assert_json_path("db", true);

    Ok(())
}
