use app::http::handlers::search as search_handler;
use app::models::{Task, User};
use app::support::pgvector::{self, PgVectorStatus};
use laravel::db::{self, Vector, col, values};
use laravel::testing::prelude::*;

#[test]
fn search_b13_pgvector_status_maps_all_extension_states() {
    assert_eq!(
        PgVectorStatus::from_extension_row(None),
        PgVectorStatus {
            available: false,
            enabled: false,
        }
    );

    assert_eq!(
        PgVectorStatus::from_extension_row(Some(None)),
        PgVectorStatus {
            available: true,
            enabled: false,
        }
    );

    assert_eq!(
        PgVectorStatus::from_extension_row(Some(Some("1.0.0"))),
        PgVectorStatus {
            available: true,
            enabled: true,
        }
    );
}

#[laravel::test]
async fn search_b13_pgvector_extension_is_enabled_and_supports_vector_queries(
    _app: Application,
) -> laravel::Result<()> {
    let conn = db::default_connection()?;
    let status = pgvector::status_on(&conn).await?;
    assert!(
        status.available,
        "test database does not ship pgvector; run `npm run db:up` to switch to pgvector/pgvector:pg19"
    );
    assert!(status.enabled, "migration should enable pgvector when available");

    // Calling ensure_enabled_if_available again is a clean idempotent no-op.
    let again = pgvector::ensure_enabled_if_available(&conn).await?;
    assert_eq!(again, status);

    // Prove laravel-rust 0.5's Vector type and cosine_distance work end-to-end on PostgreSQL 19.
    conn.schema()
        .create("pgvector_smoke_items", |table| {
            table.temporary();
            table.id();
            table.string("label");
            table.vector("embedding", 3);
        })
        .await?;

    db::table("pgvector_smoke_items")
        .insert(values! {
            label: "budget",
            embedding: Vector::from(vec![1.0_f32, 0.0, 0.0]),
        })
        .await?;
    db::table("pgvector_smoke_items")
        .insert(values! {
            label: "hiring",
            embedding: Vector::from(vec![0.0_f32, 1.0, 0.0]),
        })
        .await?;

    let distance = col("embedding").cosine_distance(Vector::from(vec![0.95_f32, 0.05, 0.0]));
    let labels: Vec<String> = db::table("pgvector_smoke_items")
        .filter(distance.clone().le(0.2))
        .order_by(distance)
        .pluck("label")
        .await?;

    assert_eq!(labels, vec!["budget".to_owned()]);

    Ok(())
}

#[laravel::test]
async fn search_b13_lexical_search_works_without_vector_extension_and_re_enables_cleanly(
    app: Application,
) -> laravel::Result<()> {
    let conn = db::default_connection()?;
    conn.query("DROP EXTENSION IF EXISTS vector CASCADE")
        .statement()
        .await?;

    let while_disabled = pgvector::status_on(&conn).await?;
    assert!(while_disabled.available);
    assert!(!while_disabled.enabled);

    // Lexical search continues working cleanly even without `vector` enabled.
    let admin = User::factory().admin().create().await?;
    let task = Task::factory().titled("Quarterly budget review").create().await?;

    app.get(format!("{}?q=Quarterly", route!(search_handler::index)?))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("hits.0.id", task.id.to_string())
        .assert_json_path("unavailable", json!([]));

    // Re-enabling via ensure_enabled_if_available restores `vector` cleanly.
    let restored = pgvector::ensure_enabled_if_available(&conn).await?;
    assert!(restored.enabled);

    Ok(())
}

#[laravel::test]
async fn search_b13_non_superuser_permission_denied_returns_cleanly(_app: Application) -> laravel::Result<()> {
    let conn = db::default_connection()?;
    conn.query("DROP EXTENSION IF EXISTS vector CASCADE")
        .statement()
        .await?;
    conn.query("CREATE ROLE pgvector_unprivileged_test NOSUPERUSER")
        .statement()
        .await?;
    conn.query("SET ROLE pgvector_unprivileged_test").statement().await?;

    let result = pgvector::ensure_enabled_if_available(&conn).await;
    let _ = conn.query("RESET ROLE").statement().await;

    let status = result?;
    assert!(status.available);
    assert!(!status.enabled);
    assert!(!pgvector::status_on(&conn).await?.enabled);

    Ok(())
}
