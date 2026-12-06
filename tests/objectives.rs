use app::http::handlers::{kpis, objective_orders, objectives, sessions};
use app::models::{AuditEntry, Kpi, Objective, User};
use laravel::testing::prelude::*;

fn with_admin() -> Application {
    app::testing::configure()
        .with_env("ADMIN_EMAIL", "Owner@Example.com")
        .create()
}

async fn admin() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.email("owner@example.com"))
        .create()
        .await
}

async fn reloaded(objective: &Objective) -> laravel::Result<Objective> {
    Objective::query()
        .filter(Objective::id.eq(objective.id))
        .first_or_fail()
        .await
}

#[laravel::test(app = with_admin)]
async fn a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    let objective = Objective::factory().create().await?;

    app.get(route!(objectives::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(objectives::store)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.patch(route!(objectives::update, &objective)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(route!(objectives::destroy, &objective)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.put(route!(objective_orders::update)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(Objective::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = with_admin)]
async fn kpis_b06_a_member_who_is_not_an_administrator_cannot_manage_objectives(
    app: Application,
) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let objective = Objective::factory().named("Growth").create().await?;

    app.get(route!(objectives::index)?)
        .acting_as(&member)
        .await
        .assert_forbidden();
    app.post(route!(objectives::store)?)
        .acting_as(&member)
        .json(json!({"name": "Quality"}))
        .await
        .assert_forbidden();
    app.patch(route!(objectives::update, &objective)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "name": "Changed"}))
        .await
        .assert_forbidden();
    app.delete(route!(objectives::destroy, &objective)?)
        .acting_as(&member)
        .json(json!({"revision": 1}))
        .await
        .assert_forbidden();
    app.put(route!(objective_orders::update)?)
        .acting_as(&member)
        .json(json!({"ids": [objective.id]}))
        .await
        .assert_forbidden();

    let kept = reloaded(&objective).await?;
    assert_eq!(kept.name, "Growth");
    assert!(kept.deleted_at.is_none());
    assert_eq!(Objective::query().count().await?, 1);

    // The scorecard still offers the objectives to every member, without the way in to manage them.
    app.get(route!(kpis::index)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("objectives", 1)
        .equals("manages_objectives", false);

    Ok(())
}

#[laravel::test(app = with_admin)]
async fn kpis_b06_an_administrator_lists_adds_and_renames_objectives(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let growth = Objective::factory().named("Growth").placed(0).create().await?;
    Objective::factory().named("Old").placed(1).trashed().create().await?;
    Kpi::factory().serving(&growth).create().await?;
    Kpi::factory().serving(&growth).trashed().create().await?;

    app.post(route!(objectives::store)?)
        .acting_as(&admin)
        .json(json!({"name": ""}))
        .await
        .assert_invalid(&["name"]);
    app.post(route!(objectives::store)?)
        .acting_as(&admin)
        .json(json!({"name": "Quality"}))
        .await
        .assert_redirect();

    app.get(route!(objectives::index)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Objectives")
        .has_count("objectives", 2)
        .equals("objectives.0.name", "Growth")
        .equals("objectives.0.kpi_count", 1)
        .equals("objectives.1.name", "Quality")
        .equals("objectives.1.kpi_count", 0);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("objective.created"))
            .count()
            .await?,
        1
    );

    app.patch(route!(objectives::update, &growth)?)
        .acting_as(&admin)
        .json(json!({"revision": 1, "name": ""}))
        .await
        .assert_invalid(&["name"]);
    app.patch(route!(objectives::update, &growth)?)
        .acting_as(&admin)
        .json(json!({"revision": 1, "name": "Sustainable growth"}))
        .await
        .assert_redirect();
    app.patch(route!(objectives::update, &growth)?)
        .acting_as(&admin)
        .json(json!({"revision": 1, "name": "Late"}))
        .await
        .assert_invalid(&["revision"]);

    let saved = reloaded(&growth).await?;
    assert_eq!(saved.name, "Sustainable growth");
    assert_eq!(saved.revision, 2);

    app.get(route!(kpis::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("manages_objectives", true);

    Ok(())
}

#[laravel::test(app = with_admin)]
async fn kpis_b06_a_deleted_objective_keeps_its_kpis(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let objective = Objective::factory().create().await?;
    let kpi = Kpi::factory().serving(&objective).create().await?;

    app.delete(route!(objectives::destroy, &objective)?)
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_invalid(&["revision"]);
    app.delete(route!(objectives::destroy, &objective)?)
        .acting_as(&admin)
        .json(json!({"revision": 1}))
        .await
        .assert_redirect();

    assert!(reloaded(&objective).await?.deleted_at.is_some());
    assert_eq!(
        Kpi::query()
            .filter(Kpi::id.eq(kpi.id))
            .first_or_fail()
            .await?
            .objective_id,
        Some(objective.id)
    );

    Ok(())
}

#[laravel::test(app = with_admin)]
async fn kpis_b06_objectives_are_put_in_order_by_hand(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let first = Objective::factory().placed(0).create().await?;
    let second = Objective::factory().placed(1).create().await?;
    let gone = Objective::factory().placed(2).trashed().create().await?;

    app.put(route!(objective_orders::update)?)
        .acting_as(&admin)
        .json(json!({"ids": []}))
        .await
        .assert_invalid(&["ids"]);
    app.put(route!(objective_orders::update)?)
        .acting_as(&admin)
        .json(json!({"ids": [second.id, gone.id]}))
        .await
        .assert_invalid(&["ids"]);
    app.put(route!(objective_orders::update)?)
        .acting_as(&admin)
        .json(json!({"ids": [second.id, first.id]}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&second).await?.sort_order, 0);
    assert_eq!(reloaded(&first).await?.sort_order, 1);

    Ok(())
}
