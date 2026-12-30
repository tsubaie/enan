use app::actions::mobile::SCOPE;
use app::actions::settings;
use app::http::handlers::{assistant_panel, assistant_threads, sessions, workspace};
use app::models::User;
use laravel::auth::PersonalAccessToken;
use laravel::testing::prelude::*;

use crate::assistant::enable_assistant_chat_with_provider;

#[laravel::test]
async fn mobile_b01_an_address_says_it_is_an_enan_and_nothing_about_its_members(
    app: Application,
) -> laravel::Result<()> {
    app.get(route!(workspace::show)?)
        .await
        .assert_ok()
        .assert_json_path("app", "enan")
        .assert_json_path("setup_complete", false);

    let admin = User::factory().admin().create().await?;
    settings::update(&admin, "workspace.name", &json!("Office of the CEO"))
        .await?
        .map_err(|_| laravel::Error::msg("the name was refused"))?;

    app.get(route!(workspace::show)?)
        .await
        .assert_ok()
        .assert_exact_json(json!({
            "app": "enan",
            "name": "Office of the CEO",
            "version": "1.2.3",
            "api_version": 2,
            "setup_complete": true,
        }));

    Ok(())
}

#[laravel::test]
async fn mobile_b03_the_api_needs_a_signed_in_member_and_the_mobile_scope(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &user).await?;
    let threads = route!(assistant_threads::index)?;

    app.get(&threads).await.assert_unauthorized();
    app.get(&threads)
        .acting_as(&user)
        .with_scopes(["reports"])
        .await
        .assert_forbidden();
    app.get(&threads)
        .acting_as(&user)
        .with_scopes([SCOPE])
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn mobile_b04_the_web_keeps_its_session_and_another_site_cannot_use_it(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &user).await?;
    let signed_in = app
        .post(route!(sessions::store)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let threads = route!(assistant_threads::index)?;

    app.get(&threads).with_cookies_from(&signed_in).await.assert_ok();
    app.post(&threads)
        .with_cookies_from(&signed_in)
        .header("sec-fetch-site", "same-site")
        .json(json!({}))
        .await
        .assert_forbidden();
    app.post(&threads)
        .with_cookies_from(&signed_in)
        .header("sec-fetch-site", "cross-site")
        .json(json!({}))
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn mobile_b05_a_deactivated_member_is_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().inactive().create().await?;

    app.get(route!(assistant_threads::index)?)
        .acting_as(&user)
        .with_scopes([SCOPE])
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn mobile_b06_today_is_the_workspaces_own_for_a_token(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    settings::update(&admin, "workspace.timezone", &json!("Asia/Riyadh"))
        .await?
        .map_err(|_| laravel::Error::msg("the time zone was refused"))?;

    // 22:30 UTC is already tomorrow in Riyadh.
    app.travel_to("2026-12-05T22:30:00Z".parse::<laravel::time::Timestamp>()?);
    let phone = PersonalAccessToken::create(&admin, "Noura's iPhone")
        .scopes([SCOPE])
        .await?;

    app.get(route!(assistant_panel::show)?)
        .token(phone.plain_text())
        .await
        .assert_ok()
        .assert_json_path("today", "2026-12-06");

    Ok(())
}
