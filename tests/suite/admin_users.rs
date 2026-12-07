use app::http::handlers::{sessions, user_password_resets, user_people, users};
use app::models::{AuditEntry, LoginSession, Person, Role, User};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

/// A session of the member's kept by the database store, as another browser would have left it.
async fn session_elsewhere(owner: &User) -> laravel::Result<()> {
    LoginSession::factory().named("elsewhere").of(owner).create().await?;

    Ok(())
}

/// The temporary password the Members page was handed after a write, as the page reads it.
fn temporary_password(page: &TestResponse) -> String {
    let html = page.text();
    let (_, rest) = html.split_once(r#"type="application/json">"#).expect("an Inertia page");
    let (data, _) = rest.split_once("</script>").expect("the page's data");
    let data: serde_json::Value = serde_json::from_str(data).expect("the page's data as JSON");

    data["flash"]["temporary_password"]
        .as_str()
        .expect("the page was handed a temporary password")
        .to_owned()
}

#[laravel::test]
async fn admin_b03_a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    app.get(route!(users::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(users::store)?)
        .from("/")
        .form([("name", "Noura"), ("email", "noura@example.com")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.patch(route!(users::update, member.id)?)
        .from("/")
        .form([("name", "X")])
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(User::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn admin_b03_a_member_cannot_see_or_change_members(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let other = User::factory().create().await?;

    app.get(route!(users::index)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    app.post(route!(users::store)?)
        .from("/")
        .acting_as(&member)
        .form([("name", "Noura"), ("email", "noura@example.com"), ("role", "admin")])
        .await
        .assert_status(403);
    app.patch(route!(users::update, other.id)?)
        .from("/")
        .acting_as(&member)
        .form([
            ("revision", "1"),
            ("name", "X"),
            ("role", "admin"),
            ("is_active", "true"),
        ])
        .await
        .assert_status(403);
    app.post(route!(user_password_resets::store, other.id)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.put(route!(user_people::update, other.id)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);

    assert_eq!(User::query().count().await?, 2);
    assert_eq!(User::find_or_fail(other.id).await?.role, Role::Member);

    Ok(())
}

#[laravel::test]
async fn admin_b03_the_page_lists_members_by_name(app: Application) -> laravel::Result<()> {
    let admin = User::factory()
        .admin()
        .state(|user, _| user.name("Badr"))
        .create()
        .await?;

    User::factory()
        .inactive()
        .state(|user, _| user.name("Amal"))
        .create()
        .await?;

    app.get(route!(users::index)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Users")
        .has_count("members", 2)
        .equals("members.0.name", "Amal")
        .equals("members.0.is_active", false)
        .equals("members.1.role", "admin")
        .missing("members.0.password")
        .equals("messages.admin.users", "Members");

    Ok(())
}

#[laravel::test]
async fn admin_b03_adding_a_member_shows_a_temporary_password_once(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    // ADMIN-B06: a person in the directory with the same address is this member.
    let person = Person::factory()
        .state(|person, _| person.email("noura@example.com"))
        .create()
        .await?;

    let page = app
        .post(route!(users::store)?)
        .from(&route!(users::index)?)
        .acting_as(&admin)
        .form([("name", "Noura"), ("email", "Noura@Example.com"), ("role", "member")])
        .follow_redirects()
        .await;

    let created = User::first_where(User::email.eq("noura@example.com"))
        .await?
        .expect("the member");

    assert_eq!(created.role, Role::Member);
    assert!(created.is_active);
    // The page is handed the password the member signs in with, and only this once.
    assert!(laravel::hash::check(temporary_password(&page), &created.password).await);
    app.get(route!(users::index)?)
        .acting_as(&admin)
        .with_cookies_from(&page)
        .await
        .assert_inertia()
        .missing_flash("temporary_password");
    assert_eq!(Person::find_or_fail(person.id).await?.user_id, Some(created.id));
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("user.created") & AuditEntry::subject_id.eq(created.id))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn admin_b03_an_invalid_or_taken_email_is_refused(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.post(route!(users::store)?)
        .from("/")
        .acting_as(&admin)
        .form([("name", ""), ("email", "not-an-email")])
        .await
        .assert_redirect_back_with_errors(&["name", "email"]);
    app.post(route!(users::store)?)
        .from("/")
        .acting_as(&admin)
        .form([("name", "Twin"), ("email", admin.email.to_uppercase().as_str())])
        .await
        .assert_redirect_back_with_errors(&["email"])
        // The dialog tells a taken address from a malformed one by this word.
        .assert_invalid_messages(&[("email", "email_taken")]);

    assert_eq!(User::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn admin_b03_editing_changes_name_role_and_active(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    session_elsewhere(&member).await?;
    app.patch(route!(users::update, member.id)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("revision", "1"),
            ("name", "Renamed"),
            ("role", "admin"),
            ("is_active", "false"),
        ])
        .await
        .assert_redirect_back_without_errors();

    let saved = User::find_or_fail(member.id).await?;

    assert_eq!(
        (saved.name.as_str(), saved.role, saved.is_active, saved.revision),
        ("Renamed", Role::Admin, false, 2)
    );
    // Deactivating ends every session of that member.
    app.assert_database_missing("sessions", serde_json::json!({ "id": "elsewhere" }))
        .await;

    // A page that loaded the member before that change is told so.
    app.patch(route!(users::update, member.id)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("revision", "1"),
            ("name", "Stale"),
            ("role", "member"),
            ("is_active", "true"),
        ])
        .await
        .assert_redirect_back_with_errors(&["revision"]);

    Ok(())
}

#[laravel::test]
async fn admin_b04_the_last_active_administrator_cannot_be_demoted_or_deactivated(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    User::factory().admin().inactive().create().await?;

    for (role, active) in [("member", "true"), ("admin", "false")] {
        app.patch(route!(users::update, admin.id)?)
            .from("/")
            .acting_as(&admin)
            .form([
                ("revision", "1"),
                ("name", "Same"),
                ("role", role),
                ("is_active", active),
            ])
            .await
            .assert_redirect_back_with_errors(&["role"]);
    }

    assert!(User::find_or_fail(admin.id).await?.is_admin());

    // With a second active administrator the first may step down.
    User::factory().admin().create().await?;
    app.patch(route!(users::update, admin.id)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("revision", "1"),
            ("name", "Same"),
            ("role", "member"),
            ("is_active", "true"),
        ])
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

#[laravel::test]
async fn admin_b03_a_deactivated_member_is_signed_out_at_the_next_request(app: Application) -> laravel::Result<()> {
    let member = User::factory().inactive().create().await?;

    app.get(route!(app::http::handlers::home::show)?)
        .acting_as(&member)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(sessions::store)?)
        .from("/")
        .form([("email", member.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_back_with_errors(&["email"]);

    Ok(())
}

#[laravel::test]
async fn admin_b03_resetting_a_password_replaces_it(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    session_elsewhere(&member).await?;

    let page = app
        .post(route!(user_password_resets::store, member.id)?)
        .from(&route!(users::index)?)
        .acting_as(&admin)
        .follow_redirects()
        .await;
    let saved = User::find_or_fail(member.id).await?;

    assert!(!laravel::hash::check("password", &saved.password).await);
    // The page is handed the new password, which is the one that now signs the member in.
    assert!(laravel::hash::check(temporary_password(&page), &saved.password).await);
    // The reset ends every session of that member.
    app.assert_database_missing("sessions", serde_json::json!({ "id": "elsewhere" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn admin_b06_a_member_is_linked_to_one_person(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    let person = Person::factory().named("Amal").create().await?;

    app.put(route!(user_people::update, member.id)?)
        .from("/")
        .acting_as(&admin)
        .form([("person_id", person.id.to_string())])
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(Person::find_or_fail(person.id).await?.user_id, Some(member.id));

    // The same person cannot also be another member.
    app.put(route!(user_people::update, admin.id)?)
        .from("/")
        .acting_as(&admin)
        .form([("person_id", person.id.to_string())])
        .await
        .assert_redirect_back_with_errors(&["person_id"]);

    app.put(route!(user_people::update, member.id)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(Person::find_or_fail(person.id).await?.user_id, None);

    Ok(())
}

#[laravel::test]
async fn admin_b03_an_administrator_cannot_reset_their_own_password_here(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.post(route!(user_password_resets::store, admin.id)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_status(403);

    // The password they know still works: nothing was replaced unseen.
    assert!(laravel::hash::check("password", &User::find_or_fail(admin.id).await?.password).await);

    Ok(())
}

#[laravel::test]
async fn acct_b07_an_administrator_cannot_deactivate_themselves(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    // Another active administrator exists, so only the rule about one's own account refuses this.
    User::factory().admin().create().await?;

    app.patch(route!(users::update, admin.id)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("revision", "1"),
            ("name", "Same"),
            ("role", "admin"),
            ("is_active", "false"),
        ])
        .await
        .assert_redirect_back_with_errors(&["is_active"]);

    assert!(User::find_or_fail(admin.id).await?.is_active);

    Ok(())
}

#[laravel::test]
async fn admin_b06_creating_a_member_auto_links_a_person_with_different_email_case(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let person = create!(Person::factory() {
        full_name: "Noura",
        email: "Noura@Example.com",
    })
    .await?;

    app.post(route!(users::store)?)
        .from("/")
        .acting_as(&admin)
        .form([("name", "Noura"), ("email", "noura@example.com"), ("role", "member")])
        .await
        .assert_redirect_back_without_errors();

    let created = User::query()
        .filter(User::email.eq("noura@example.com"))
        .first_or_fail()
        .await?;
    assert_eq!(Person::find_or_fail(person.id).await?.user_id, Some(created.id));

    Ok(())
}
