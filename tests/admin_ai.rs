use app::http::handlers::{ai_connection_tests, ai_credentials, ai_settings, sessions};
use app::models::{AiCredential, AuditEntry, User};
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

// A made-up value: no real key is ever written in the repository.
const KEY: &str = "sk-or-test-not-a-real-key";

#[laravel::test]
async fn admin_b24_the_ai_connection_is_an_administrators(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    app.get(route!(ai_settings::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.get(route!(ai_settings::show)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    app.put(route!(ai_credentials::update)?)
        .from("/")
        .acting_as(&member)
        .form([("api_key", KEY)])
        .await
        .assert_status(403);
    app.delete(route!(ai_credentials::destroy)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.post(route!(ai_connection_tests::store)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);

    assert_eq!(AiCredential::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn admin_b24_a_saved_key_is_sealed_and_never_sent_to_the_page(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(ai_credentials::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("api_key", "short")])
        .await
        .assert_redirect_back_with_errors(&["api_key"]);
    app.put(route!(ai_credentials::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("api_key", KEY)])
        .await
        .assert_redirect_back_without_errors();

    let stored: String = laravel::db::query!("SELECT api_key FROM ai_credentials")
        .scalar()
        .await?
        .expect("a stored key");
    assert!(!stored.contains(KEY));

    app.get(route!(ai_settings::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see(KEY)
        .assert_inertia()
        .component("admin/Ai")
        .equals("ai.source", "saved")
        .equals("ai.connection.state", "untested")
        .has_count("capabilities", 5);

    let entry = AuditEntry::first_where(AuditEntry::action.eq("ai_credentials.saved"))
        .await?
        .expect("the entry");
    assert_eq!(entry.details, Some(json!({})));

    // Replacing keeps one row; removing leaves none.
    app.put(route!(ai_credentials::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("api_key", "sk-or-test-another-made-up")])
        .await;
    assert_eq!(AiCredential::query().count().await?, 1);
    app.delete(route!(ai_credentials::destroy)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(AiCredential::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn admin_b23_the_connection_test_names_the_cause(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let state = async |app: &Application| -> laravel::Result<(String, Option<String>)> {
        app.post(route!(ai_connection_tests::store)?)
            .from("/")
            .acting_as(&admin)
            .await;
        let status = app::actions::ai::status().await?;

        Ok((status.connection.state, status.connection.error))
    };

    // With no key nothing is sent.
    assert_eq!(
        state(&app).await?,
        ("failed".to_owned(), Some("invalid_key".to_owned()))
    );

    app.put(route!(ai_credentials::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("api_key", KEY)])
        .await;

    {
        let _http = client::fake().with(
            "openrouter.ai/*",
            client::response().json(json!({ "data": { "label": "k" } })),
        );
        assert_eq!(state(&app).await?, ("ok".to_owned(), None));
    }
    {
        let _http = client::fake().with("openrouter.ai/*", client::response().status(401));
        assert_eq!(
            state(&app).await?,
            ("failed".to_owned(), Some("invalid_key".to_owned()))
        );
    }
    {
        let _http = client::fake().with(
            "openrouter.ai/*",
            client::response().json(json!({ "data": { "limit_remaining": 0 } })),
        );
        assert_eq!(state(&app).await?, ("failed".to_owned(), Some("billing".to_owned())));
    }
    {
        let _http = client::fake().with("openrouter.ai/*", client::failed_connection());
        assert_eq!(state(&app).await?, ("failed".to_owned(), Some("network".to_owned())));
    }

    Ok(())
}

#[laravel::test]
async fn admin_b24_a_key_that_can_no_longer_be_read_counts_as_none_and_can_be_replaced(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let save = async |app: &Application| -> laravel::Result<laravel::testing::TestResponse> {
        Ok(app
            .put(route!(ai_credentials::update)?)
            .from("/")
            .acting_as(&admin)
            .form([("api_key", KEY)])
            .await)
    };

    save(&app).await?;
    // What a key sealed with another application key looks like to this server.
    laravel::db::query!("UPDATE ai_credentials SET api_key = 'not-sealed-with-this-key'")
        .update()
        .await?;

    app.get(route!(ai_settings::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("ai.source", "none");

    save(&app).await?.assert_redirect_back_without_errors();
    assert_eq!(app::actions::ai::status().await?.source, "saved");
    assert_eq!(AiCredential::query().count().await?, 1);

    Ok(())
}
