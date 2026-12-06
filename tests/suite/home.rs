use app::http::handlers::{home, sessions};
use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_home_page_renders_in_english_by_default(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see(r#"<html lang="en" dir="ltr" class="dark" data-wallpaper="jade" data-wallpaper-tone="dark">"#)
        .assert_inertia()
        .component("Home")
        .has("now")
        .equals("locale", "en")
        .equals("dir", "ltr")
        .equals("messages.home.title", "Your office, at a glance");

    Ok(())
}

#[laravel::test]
async fn the_home_page_follows_an_arabic_browser(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .header("accept-language", "ar-SA,ar;q=0.9,en;q=0.8")
        .await
        .assert_see(r#"<html lang="ar" dir="rtl" class="dark" data-wallpaper="jade" data-wallpaper-tone="dark">"#)
        .assert_inertia()
        .equals("locale", "ar")
        .equals("dir", "rtl")
        .equals("messages.home.title", "مكتبك، في لمحة")
        .equals("messages.common.brand", "عِنان");

    Ok(())
}

#[laravel::test]
async fn the_chosen_language_wins_over_the_browser(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .header("accept-language", "ar")
        .cookie("locale", "en")
        .await
        .assert_inertia()
        .equals("locale", "en");

    Ok(())
}

#[laravel::test]
async fn an_unsupported_browser_language_falls_back_to_english(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .header("accept-language", "fr-FR,fr;q=0.9")
        .await
        .assert_inertia()
        .equals("locale", "en");

    Ok(())
}

#[laravel::test]
async fn pages_receive_only_the_catalog_sections_they_use(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has("messages.common")
        .has("messages.home")
        .missing("messages.tasks");

    Ok(())
}

#[laravel::test]
async fn guests_are_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    app.get(route!(home::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    Ok(())
}

#[laravel::test]
async fn a_missing_page_speaks_the_readers_language(app: Application) -> laravel::Result<()> {
    app.get("/no-such-page")
        .header("accept-language", "ar")
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("messages.errors.not_found", "لم يُعثَر على السجل المطلوب.")
        .equals("messages.errors.not_found_title", "الصفحة غير موجودة");

    Ok(())
}
