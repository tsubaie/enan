use app::http::handlers::{account, account_connections, connector_settings, oauth_metadata, settings};
use app::models::{AuditEntry, User};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::mcp_sign_in::{call, connect};

fn with_address() -> Application {
    app::testing::configure()
        .with_env("APP_URL", "https://enan.example")
        .create()
}

async fn save(app: &Application, user: &User, key: &str, value: bool) -> laravel::Result<()> {
    app.patch(route!(settings::update)?)
        .from("/")
        .acting_as(user)
        .json(json!({"key": key, "value": value}))
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

async fn account_offers_the_connector(app: &Application, user: &User, offered: bool) -> laravel::Result<()> {
    app.get(route!(account::show)?)
        .acting_as(user)
        .await
        .assert_inertia()
        .equals("connector", offered);

    Ok(())
}

async fn tool_count(app: &Application, token: &str) -> usize {
    let listed = call(app, token, json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).await;

    listed.json()["result"]["tools"].as_array().map_or(0, Vec::len)
}

#[laravel::test(app = with_address)]
async fn mcp_b22_only_an_administrator_sees_or_changes_the_connector(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    app.get(route!(connector_settings::show)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    for key in ["mcp.enabled", "mcp.read_only"] {
        app.patch(route!(settings::update)?)
            .from("/")
            .acting_as(&member)
            .json(json!({"key": key, "value": true}))
            .await
            .assert_status(403);
    }
    app.get(route!(oauth_metadata::show)?).await.assert_not_found();

    Ok(())
}

#[laravel::test(app = with_address)]
async fn mcp_b22_the_switch_opens_and_closes_every_address_at_once(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get(route!(account_connections::index)?)
        .acting_as(&admin)
        .await
        .assert_not_found();
    account_offers_the_connector(&app, &admin, false).await?;

    save(&app, &admin, "mcp.enabled", true).await?;
    account_offers_the_connector(&app, &admin, true).await?;
    let tokens = connect(&admin).await?;

    app.get(route!(oauth_metadata::show)?).await.assert_ok();
    app.get(route!(account_connections::index)?)
        .acting_as(&admin)
        .await
        .assert_ok();
    app.get(route!(connector_settings::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("admin/Connector")
        .equals("connections", 1)
        .equals("address", "https://enan.example/mcp");
    assert_eq!(tool_count(&app, &tokens.access_token).await, 20);

    save(&app, &admin, "mcp.enabled", false).await?;
    account_offers_the_connector(&app, &admin, false).await?;

    app.get(route!(oauth_metadata::show)?).await.assert_not_found();
    app.get(route!(account_connections::index)?)
        .acting_as(&admin)
        .await
        .assert_not_found();
    call(
        &app,
        &tokens.access_token,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .await
    .assert_not_found();

    // The connection was not removed.
    save(&app, &admin, "mcp.enabled", true).await?;
    assert_eq!(tool_count(&app, &tokens.access_token).await, 20);

    Ok(())
}

#[laravel::test(app = with_address)]
async fn mcp_b22_read_only_takes_and_returns_the_writing_tools_and_is_audited(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    save(&app, &admin, "mcp.enabled", true).await?;
    let tokens = connect(&admin).await?;

    save(&app, &admin, "mcp.read_only", true).await?;
    assert_eq!(tool_count(&app, &tokens.access_token).await, 12);
    app.get(route!(oauth_metadata::show)?)
        .await
        .assert_json_path("scopes_supported", json!(["enan.read", "offline_access"]));

    save(&app, &admin, "mcp.read_only", false).await?;
    assert_eq!(tool_count(&app, &tokens.access_token).await, 20);

    let saved: Vec<Value> = AuditEntry::query()
        .filter(AuditEntry::action.eq("setting.updated"))
        .get()
        .await?
        .into_iter()
        .filter_map(|entry| entry.details.map(|details| details["key"].clone()))
        .collect();
    assert_eq!(saved.iter().filter(|key| **key == "mcp.read_only").count(), 2);
    assert!(saved.contains(&json!("mcp.enabled")));

    Ok(())
}
