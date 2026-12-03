use app::http::handlers::{home, locale};
use laravel::testing::prelude::*;

#[laravel::test]
async fn choosing_a_language_remembers_it_and_goes_back(app: Application) -> laravel::Result<()> {
    app.put(route!(locale::update)?)
        .from(&route!(home::show)?)
        .form([("locale", "ar")])
        .await
        .assert_redirect_back_without_errors()
        .assert_cookie("locale", "ar");

    Ok(())
}

#[laravel::test]
async fn an_unsupported_language_is_rejected(app: Application) -> laravel::Result<()> {
    app.put(route!(locale::update)?)
        .from(&route!(home::show)?)
        .form([("locale", "fr")])
        .await
        .assert_redirect_back_with_errors(&["locale"]);

    Ok(())
}
