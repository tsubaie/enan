use app::config::filesystems::FONTS_DISK;
use app::http::handlers::fonts;
use app::support::fonts::{css, face};
use laravel::storage;
use laravel::testing::prelude::*;

#[test]
fn admin_b51_only_text_and_display_weights_are_faces() {
    assert_eq!(
        face("text-400.woff2").map(|face| (face.display, face.weight)),
        Some((false, 400))
    );
    assert_eq!(
        face("display-700.woff2").map(|face| (face.display, face.weight)),
        Some((true, 700))
    );

    for name in [
        "text-450.woff2",
        "text-1000.woff2",
        "body-400.woff2",
        "text-400.ttf",
        "../.env",
        "faces.css",
    ] {
        assert_eq!(face(name), None, "{name}");
    }
}

#[test]
fn admin_b51_the_stylesheet_puts_the_faces_in_front_of_noto() {
    assert_eq!(css(&[]), "");

    let text_only = css(&[face("text-400.woff2").unwrap()]);
    assert!(text_only.contains("font-family:'Enan Arabic';src:url('/fonts/text-400.woff2')"));
    // With no display face, titles take the text one.
    assert!(text_only.contains("--font-arabic-custom:'Enan Arabic',;--font-arabic-display-custom:'Enan Arabic',;"));

    let both = css(&[face("display-700.woff2").unwrap(), face("text-400.woff2").unwrap()]);
    assert!(both.contains("--font-arabic-display-custom:'Enan Arabic Display','Enan Arabic',;"));
}

#[laravel::test]
async fn admin_b51_fonts_are_public_and_nothing_else_is_served(app: Application) -> laravel::Result<()> {
    let disk = storage::fake(FONTS_DISK)?;
    disk.put("text-400.woff2", b"fake-woff2-bytes".as_slice()).await?;
    disk.put("secret.txt", "do not serve").await?;

    app.get(route!(fonts::show, "faces.css")?)
        .await
        .assert_ok()
        .assert_header("content-type", "text/css; charset=utf-8")
        .assert_see("/fonts/text-400.woff2");
    app.get(route!(fonts::show, "text-400.woff2")?)
        .await
        .assert_ok()
        .assert_header("content-type", "font/woff2")
        .assert_header("cache-control", "public, max-age=86400");
    app.get(route!(fonts::show, "text-700.woff2")?).await.assert_status(404);
    app.get(route!(fonts::show, "secret.txt")?).await.assert_status(404);
    app.get(route!(fonts::show, "text-150.woff2")?).await.assert_status(404);

    Ok(())
}
