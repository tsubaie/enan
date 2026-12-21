use std::collections::HashSet;

use app::config::mcp::{McpDomain, SCOPE_READ};
use app::models::{Committee, Kpi, Note, Person, Task, TaskPriority, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

use crate::mcp::{mcp_app_full, mcp_call_err, mcp_call_ok, mint_bearer_grant};

#[laravel::test(app = mcp_app_full)]
async fn mcp_i05_lists_reach_every_row_in_their_domain(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ], McpDomain::ALL).await?;
    Task::factory().count(501).create().await?;
    Note::factory().count(501).create().await?;
    Person::factory().named("Same name").count(501).create().await?;
    Kpi::factory().count(501).create().await?;
    for i in 0..501 {
        create!(Committee {
            name: format!("Committee {i:03}")
        })
        .await?;
    }

    for (tool, total) in [
        ("tasks_list", 501),
        ("notes_list", 501),
        ("committees_list", 501),
        ("people_list", 501),
        // KPIS-B26 limits the scorecard to 500 live candidates, independent of web pagination.
        ("kpis_list", 500),
    ] {
        let mut args = json!({"view":"all", "limit":50});
        let mut seen = HashSet::new();
        for start in (0..total).step_by(50) {
            let result = mcp_call_ok(&app, &grant.access_token, tool, args.clone()).await;
            assert_eq!(result["counts"]["all"], total, "{tool}");
            let items = result["items"].as_array().unwrap();
            assert_eq!(items.len(), (total - start).min(50), "{tool}");
            for item in items {
                assert!(
                    seen.insert(item["id"].as_str().unwrap().to_owned()),
                    "{tool} repeated a row"
                );
            }
            assert_eq!(result["next_cursor"].is_null(), seen.len() == total, "{tool}");
            args["cursor"] = result["next_cursor"].clone();
        }
    }
    Ok(())
}

#[laravel::test(app = mcp_app_full)]
async fn mcp_i05_tasks_continue_after_deleted_boundary_through_nullable_sort_keys(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ], McpDomain::ALL).await?;
    let today = laravel::time::today();
    let first = Task::factory()
        .due(today)
        .priority(TaskPriority::Urgent)
        .create()
        .await?;
    let low = Task::factory().due(today).priority(TaskPriority::Low).create().await?;
    let unranked = Task::factory().due(today).create().await?;
    let undated = Task::factory().create().await?;
    let mut args = json!({"view":"all", "limit":1});
    for expected in [first.id, low.id, unranked.id, undated.id] {
        let page = mcp_call_ok(&app, &grant.access_token, "tasks_list", args.clone()).await;
        assert_eq!(page["items"][0]["id"], json!(expected));
        if expected == first.id {
            Task::query().filter(Task::id.eq(first.id)).delete().await?;
        }
        args["cursor"] = page["next_cursor"].clone();
    }
    assert!(args["cursor"].is_null());
    Ok(())
}

#[laravel::test(app = mcp_app_full)]
async fn mcp_i05_notes_ignore_new_earlier_titles_and_reject_changed_filters(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ], McpDomain::ALL).await?;
    let first = Note::factory().titled("bravo").create().await?;
    let second = Note::factory().titled("Charlie").create().await?;
    let mut args = json!({"sort":"title", "limit":1});
    let page = mcp_call_ok(&app, &grant.access_token, "notes_list", args.clone()).await;
    assert_eq!(page["items"][0]["id"], json!(first.id));
    args["cursor"] = page["next_cursor"].clone();
    Note::factory().titled("Alpha").create().await?;
    let page = mcp_call_ok(&app, &grant.access_token, "notes_list", args.clone()).await;
    assert_eq!(page["items"][0]["id"], json!(second.id));
    assert!(page["next_cursor"].is_null());
    args["q"] = json!("Charlie");
    let err = mcp_call_err(&app, &grant.access_token, "notes_list", args).await;
    assert_eq!(err["code"], "validation");
    Ok(())
}

#[laravel::test(app = mcp_app_full)]
async fn mcp_i05_committees_keep_scope_and_count_order_after_insert(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ], McpDomain::ALL).await?;
    let first = Committee::factory().named("Beta").create().await?;
    Task::factory().of_committee(&first).create().await?;
    let second = Committee::factory().named("Able").create().await?;
    let third = Committee::factory().named("Another").external().create().await?;
    let mut args = json!({"sort":"open_tasks", "limit":1});
    let page = mcp_call_ok(&app, &grant.access_token, "committees_list", args.clone()).await;
    assert_eq!(page["items"][0]["id"], json!(first.id));
    args["cursor"] = page["next_cursor"].clone();
    args["limit"] = json!(2);
    let earlier = Committee::factory().named("Alpha").create().await?;
    Task::factory().of_committee(&earlier).create().await?;
    let page = mcp_call_ok(&app, &grant.access_token, "committees_list", args).await;
    assert_eq!(page["items"][0]["id"], json!(second.id));
    assert_eq!(page["items"][1]["id"], json!(third.id));
    assert!(page["next_cursor"].is_null());
    Ok(())
}
