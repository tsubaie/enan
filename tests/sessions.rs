use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_sign_in_page_renders_with_its_messages(app: Application) {
    app.get("/login")
        .header("accept-language", "ar")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/Login")
        .equals("user", serde_json::Value::Null)
        .equals("messages.auth.codeTitle", "الدخول برمز")
        .has("messages.errors.rate_limited");
}

#[laravel::test]
async fn a_signed_in_member_skips_the_sign_in_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/login").acting_as(&user).await.assert_redirect_to("/");

    Ok(())
}

#[laravel::test]
async fn pages_know_who_is_signed_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("user.email", user.email.as_str())
        .missing("user.password");

    Ok(())
}

#[laravel::test]
async fn signing_out_ends_the_session(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.delete("/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}
