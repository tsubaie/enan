use laravel::testing::prelude::*;

#[laravel::test]
async fn the_home_page_renders_in_english_by_default(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see(r#"<html lang="en" dir="ltr" class="dark">"#)
        .assert_inertia()
        .component("Home")
        .has("today")
        .equals("locale", "en")
        .equals("dir", "ltr")
        .equals("messages.home.title", "Your office, at a glance");
}

#[laravel::test]
async fn the_home_page_follows_an_arabic_browser(app: Application) {
    app.get("/")
        .header("accept-language", "ar-SA,ar;q=0.9,en;q=0.8")
        .await
        .assert_see(r#"<html lang="ar" dir="rtl" class="dark">"#)
        .assert_inertia()
        .equals("locale", "ar")
        .equals("dir", "rtl")
        .equals("messages.home.title", "مكتبك، في لمحة")
        .equals("messages.common.brand", "عِنان");
}

#[laravel::test]
async fn the_chosen_language_wins_over_the_browser(app: Application) {
    app.get("/")
        .header("accept-language", "ar")
        .cookie("locale", "en")
        .await
        .assert_inertia()
        .equals("locale", "en");
}

#[laravel::test]
async fn an_unsupported_browser_language_falls_back_to_english(app: Application) {
    app.get("/")
        .header("accept-language", "fr-FR,fr;q=0.9")
        .await
        .assert_inertia()
        .equals("locale", "en");
}

#[laravel::test]
async fn pages_receive_only_the_catalog_sections_they_use(app: Application) {
    app.get("/")
        .await
        .assert_inertia()
        .has("messages.common")
        .has("messages.home")
        .missing("messages.tasks");
}
