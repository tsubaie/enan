use app::http::handlers::people;
use app::models::{Person, User};
use laravel::model::create;
use laravel::testing::prelude::*;

fn list(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?{query}", route!(people::index)?))
}

async fn directory() -> laravel::Result<()> {
    create!(Person::factory().internal().assignable().tagged(&["board", "finance"]) {
        full_name: "Amal Hassan",
        organization: "Enan",
    })
    .await?;
    create!(Person::factory().internal() { full_name: "Badr Saleh", organization: "Enan" }).await?;
    create!(Person::factory().assignable().tagged(&["board"]) { full_name: "Carla Diaz", organization: "Acme" })
        .await?;
    Person::factory().named("Dana Omar").create().await?;
    Person::factory()
        .named("Eman Trashed")
        .internal()
        .trashed()
        .create()
        .await?;

    Ok(())
}

#[laravel::test]
async fn people_b02_each_view_lists_what_its_count_says(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    directory().await?;

    for (view, count) in [
        ("all", 4),
        ("assignable", 2),
        ("internal", 2),
        ("external", 2),
        ("trash", 1),
    ] {
        app.get(list(&format!("view={view}"))?)
            .acting_as(&user)
            .await
            .assert_inertia()
            .has_count("people.data", count)
            .equals(&format!("counts.{view}"), count)
            .equals("filters.view", view);
    }

    Ok(())
}

#[laravel::test]
async fn people_b02_search_reads_name_organization_role_and_email_in_either_script(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for (name, role, email) in [
        ("أحمد العلي", "Chief Accountant", "ahmad@example.com"),
        ("Carla Diaz", "Lawyer", "carla@acme.test"),
    ] {
        let person = Person::factory().create().await?;

        app.patch(route!(people::update, &person)?)
            .acting_as(&user)
            .json(json!({"revision": 1, "full_name": name, "role_title": role, "email": email}))
            .await
            .assert_redirect();
    }

    for (phrase, found) in [
        ("احمد", "أحمد العلي"),
        ("ACCOUNTANT", "أحمد العلي"),
        ("acme.test", "Carla Diaz"),
    ] {
        app.get(list(&format!("q={phrase}"))?)
            .acting_as(&user)
            .await
            .assert_inertia()
            .has_count("people.data", 1)
            .equals("people.data.0.full_name", found)
            .equals("counts.all", 1);
    }

    Ok(())
}

#[laravel::test]
async fn people_b02_tag_and_organization_facets_narrow_the_rows_and_the_counts(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    directory().await?;

    app.get(list("tag=board")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("people.data", 2)
        .equals("counts.all", 2)
        .equals("counts.internal", 1)
        .equals("filters.tag", "board");
    app.get(list("tag=board&organization=Acme")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("people.data", 1)
        .equals("people.data.0.full_name", "Carla Diaz");
    app.get(list("organization=Nowhere&view=nonsense")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("people.data", 0)
        .equals("filters.view", "all");

    Ok(())
}

#[laravel::test]
async fn people_b10_the_page_names_the_tags_and_organizations_in_use(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    directory().await?;
    create!(Person::factory().tagged(&["legal"]).trashed() { full_name: "Fahad", organization: "Gone Co" }).await?;

    app.get(route!(people::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tags", 2)
        .equals("tags.0.tag", "board")
        .equals("tags.0.count", 2)
        .equals("tags.1.tag", "finance")
        .has_count("organizations", 2)
        .equals("organizations.0", "Acme")
        .equals("organizations.1", "Enan");

    Ok(())
}
