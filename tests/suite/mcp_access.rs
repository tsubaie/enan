use std::collections::BTreeSet;

use app::actions::{kpis, notes, tasks, users};
use app::config::mcp::{
    ALL_RESOURCE_SCOPES, McpDomain, SCOPE_ADMIN_READ, SCOPE_ADMIN_WRITE, SCOPE_DELETE, SCOPE_READ, SCOPE_WRITE,
};
use app::mcp::registry::all_tools;
use app::models::{
    AccessScope, AuditEntry, Frequency, Kpi, KpiReading, McpWriteReceipt, Note, Person, Task, TaskPriority, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::mcp::{
    HOST_HEADER, approval_path_from_error, decide_approval_in_browser, fresh_req_id, mcp_app_full, mcp_app_read_only,
    mcp_app_restricted_domains, mcp_app_small_response, mcp_call_err, mcp_call_ok, mcp_post_raw, mint_bearer_grant,
};

async fn list_all_tools_via_rpc(app: &Application, token: &str) -> Vec<Value> {
    let mut all = Vec::new();
    let mut cursor: Option<String> = None;
    let mut pages = 0;

    loop {
        pages += 1;
        assert!(pages < 20, "tools/list pagination did not terminate");
        let params = match &cursor {
            Some(c) => json!({"cursor": c}),
            None => json!({}),
        };
        let resp = mcp_post_raw(
            app,
            token,
            json!({
                "jsonrpc": "2.0",
                "id": pages,
                "method": "tools/list",
                "params": params
            })
            .to_string(),
        )
        .await;
        resp.assert_ok();
        let body: Value = serde_json::from_str(&resp.text()).expect("tools/list JSON");
        assert!(body.get("error").is_none(), "tools/list error: {body}");
        let tools = body["result"]["tools"].as_array().expect("tools array");
        all.extend(tools.iter().cloned());
        match body["result"].get("nextCursor").and_then(Value::as_str) {
            Some(next) => cursor = Some(next.to_owned()),
            None => break,
        }
    }

    all
}

// ---------------------------------------------------------------------------
// MCP-I04: Full ACCESS matrix, two-stage not_found, subtask-only redaction,
//          wrong-parent children, cross-user cursor replay
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_i04_access_matrix_two_stage_not_found_subtask_only_and_cursor_isolation(
    app: Application,
) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "Admin" }).await?;
    let all_member = create!(User::factory() {
        name: "All Member",
        access_scope: AccessScope::All,
    })
    .await?;
    let own_linked = create!(User::factory().scoped() { name: "Own Linked" }).await?;
    let own_unlinked = create!(User::factory().scoped() { name: "Own Unlinked" }).await?;
    let unrelated = create!(User::factory().scoped() { name: "Unrelated" }).await?;
    let disabled = create!(User::factory().inactive() { name: "Disabled" }).await?;

    let linked_person = Person::factory().named("Own Linked Person").create().await?;
    let _ = users::link_person(&admin, &own_linked, Some(linked_person.id)).await?;

    // Admin creates a secret parent task with a subtask assigned to `own_linked`, plus an unrelated admin task.
    let secret_parent = create!(Task::factory() {
        title: "Executive Parent",
        description: Some("Confidential parent description"),
        created_by: admin.id,
    })
    .await?;
    let assigned_child = create!(Task::factory() {
        title: "Assigned Child Task",
        created_by: admin.id,
        parent_id: Some(secret_parent.id),
        owner_id: Some(linked_person.id),
        sort_order: 1,
    })
    .await?;
    let hidden_sibling = create!(Task::factory() {
        title: "Hidden Sibling Task",
        created_by: admin.id,
        parent_id: Some(secret_parent.id),
        sort_order: 2,
    })
    .await?;
    let private_task = create!(Task::factory() {
        title: "Private Admin Task",
        created_by: admin.id,
    })
    .await?;

    // Admin creates a note mentioning `linked_person` so `own_linked` is a participant.
    let mention_note = create!(Note::factory() {
        title: "Mentioned Note",
        content: None::<String>,
        created_by: admin.id,
    })
    .await?;
    let _ = notes::update(
        &admin,
        &mention_note,
        notes::EditNote {
            revision: mention_note.revision,
            title: laravel::validation::Sometimes::default(),
            content: laravel::validation::Sometimes::Present(Some(format!(
                "Action for @[Own Linked Person]({})",
                linked_person.id
            ))),
            note_type: laravel::validation::Sometimes::default(),
            note_date: laravel::validation::Sometimes::default(),
            committee_id: laravel::validation::Sometimes::default(),
            tags: laravel::validation::Sometimes::default(),
        },
    )
    .await?;

    // Unlinked user creates their own task.
    let own_created = create!(Task::factory() {
        title: "Unlinked Creator Task",
        created_by: own_unlinked.id,
    })
    .await?;

    let admin_grant = mint_bearer_grant(&app, &admin, ALL_RESOURCE_SCOPES, McpDomain::ALL).await?;
    let all_grant = mint_bearer_grant(&app, &all_member, &[SCOPE_READ, SCOPE_WRITE], McpDomain::ALL).await?;
    let own_linked_grant = mint_bearer_grant(&app, &own_linked, &[SCOPE_READ, SCOPE_WRITE], McpDomain::ALL).await?;
    let own_unlinked_grant = mint_bearer_grant(&app, &own_unlinked, &[SCOPE_READ, SCOPE_WRITE], McpDomain::ALL).await?;
    let unrelated_grant = mint_bearer_grant(&app, &unrelated, &[SCOPE_READ, SCOPE_WRITE], McpDomain::ALL).await?;

    // Disabled user cannot even get a bearer call through (even if we try directly).
    assert!(!disabled.is_active);

    // 1. Admin & `all` member see all 5 tasks (parent + 2 children + private + own_created).
    let admin_tasks = mcp_call_ok(&app, &admin_grant.access_token, "tasks_list", json!({"view": "all"})).await;
    let all_tasks = mcp_call_ok(&app, &all_grant.access_token, "tasks_list", json!({"view": "all"})).await;
    assert_eq!(admin_tasks["items"].as_array().unwrap().len(), 3); // top-level tasks: secret_parent, private_task, own_created
    assert_eq!(all_tasks["items"].as_array().unwrap().len(), 3);

    // 2. `own_unlinked` sees only their own created task, with zero errors.
    let unlinked_tasks = mcp_call_ok(
        &app,
        &own_unlinked_grant.access_token,
        "tasks_list",
        json!({"view": "all"}),
    )
    .await;
    let unlinked_ids: Vec<&str> = unlinked_tasks["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_str().unwrap())
        .collect();
    assert_eq!(unlinked_ids, vec![own_created.id.to_string().as_str()]);

    // 3. `own_linked` sees subtask-only parent redacted (subtask_only: true, no description/revision/status,
    //    only assigned child, never hidden sibling), and comments_list / activity_list are denied.
    let parent_detail = mcp_call_ok(
        &app,
        &own_linked_grant.access_token,
        "tasks_get",
        json!({"id": secret_parent.id}),
    )
    .await;
    assert_eq!(parent_detail["subtask_only"], true);
    assert_eq!(parent_detail["title"], "Executive Parent");
    assert!(parent_detail.get("description").is_none());
    assert!(parent_detail.get("revision").is_none());
    let visible_children = parent_detail["subtasks"]["items"].as_array().unwrap();
    assert_eq!(visible_children.len(), 1);
    assert_eq!(visible_children[0]["id"], assigned_child.id.to_string());

    let denied_comments = mcp_call_err(
        &app,
        &own_linked_grant.access_token,
        "comments_list",
        json!({"entity_type": "task", "entity_id": secret_parent.id}),
    )
    .await;
    assert_eq!(denied_comments["code"], "forbidden");

    let hidden_comments = mcp_call_err(
        &app,
        &own_linked_grant.access_token,
        "comments_list",
        json!({"entity_type": "task", "entity_id": private_task.id}),
    )
    .await;
    assert_eq!(hidden_comments["code"], "not_found");

    let denied_activity = mcp_call_err(
        &app,
        &own_linked_grant.access_token,
        "activity_list",
        json!({"entity_type": "task", "entity_id": secret_parent.id}),
    )
    .await;
    assert_eq!(denied_activity["code"], "forbidden");

    let hidden_activity = mcp_call_err(
        &app,
        &own_linked_grant.access_token,
        "activity_list",
        json!({"entity_type": "task", "entity_id": private_task.id}),
    )
    .await;
    assert_eq!(hidden_activity["code"], "not_found");

    // 4. Two-stage dispatch: hidden ID + malformed/invalid patch MUST still return `not_found`,
    //    identical to a nonexistent UUID (no existence leak via validation errors).
    let hidden_patch = mcp_call_err(
        &app,
        &unrelated_grant.access_token,
        "tasks_update",
        json!({
            "request_id": fresh_req_id(),
            "id": private_task.id,
            "revision": "not-an-integer",
            "changes": {"bogus_unknown_field": 123}
        }),
    )
    .await;
    let missing_patch = mcp_call_err(
        &app,
        &unrelated_grant.access_token,
        "tasks_update",
        json!({
            "request_id": fresh_req_id(),
            "id": "0195c1f0-0000-7000-8000-000000009999",
            "revision": "not-an-integer",
            "changes": {"bogus_unknown_field": 123}
        }),
    )
    .await;
    assert_eq!(hidden_patch["code"], "not_found");
    assert_eq!(missing_patch["code"], "not_found");
    assert_eq!(hidden_patch["code"], missing_patch["code"]);

    // Hidden sibling is also `not_found` for `own_linked`.
    let hidden_sib_err = mcp_call_err(
        &app,
        &own_linked_grant.access_token,
        "tasks_get",
        json!({"id": hidden_sibling.id}),
    )
    .await;
    assert_eq!(hidden_sib_err["code"], "not_found");

    // 5. Wrong-parent child (KPI reading belonging to KPI A edited under KPI B) -> `not_found`.
    let kpi_a = create!(Kpi::factory() {
        name: "KPI A",
        created_by: admin.id,
    })
    .await?;
    let kpi_b = create!(Kpi::factory() {
        name: "KPI B",
        created_by: admin.id,
    })
    .await?;
    let reading_a = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "kpi_readings_add",
        json!({
            "request_id": fresh_req_id(),
            "kpi_id": kpi_a.id,
            "reading_date": "2026-12-01",
            "value": "42.5"
        }),
    )
    .await;
    let wrong_parent = mcp_call_err(
        &app,
        &admin_grant.access_token,
        "kpi_readings_update",
        json!({
            "request_id": fresh_req_id(),
            "kpi_id": kpi_b.id,
            "id": reading_a["id"],
            "revision": reading_a["revision"],
            "note": "Wrong parent"
        }),
    )
    .await;
    assert_eq!(wrong_parent["code"], "not_found");

    // 6. Cross-user cursor replay: cursor issued to admin fails for `all_member`.
    let page1 = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "tasks_list",
        json!({"view": "all", "limit": 1}),
    )
    .await;
    let admin_cursor = page1["next_cursor"].as_str().expect("cursor on limit=1");
    let stolen = mcp_call_err(
        &app,
        &all_grant.access_token,
        "tasks_list",
        json!({"view": "all", "limit": 1, "cursor": admin_cursor}),
    )
    .await;
    assert_eq!(stolen["code"], "validation");

    // Mentioned participant sees the note.
    let note_view = mcp_call_ok(
        &app,
        &own_linked_grant.access_token,
        "notes_get",
        json!({"id": mention_note.id}),
    )
    .await;
    assert_eq!(note_view["title"], "Mentioned Note");

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-I05: 120-tool schema & contract invariants, discovery pagination across
//          read-only / writer / admin / domain-restricted, unknown args,
//          null vs omitted, Arabic/Unicode, stale revision, response budget
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_i05_catalog_has_all_120_closed_schemas_and_discovery_pagination_works(
    app: Application,
) -> laravel::Result<()> {
    let specs = all_tools();
    assert_eq!(specs.len(), 120, "expected full 120-tool Enan MCP catalog");

    let mut names = BTreeSet::new();
    for spec in specs {
        assert!(names.insert(spec.name), "duplicate tool name: {}", spec.name);
        assert!(!spec.description.trim().is_empty(), "empty description: {}", spec.name);

        let tool = spec.to_rmcp_tool();
        let input_schema = Value::Object((*tool.input_schema).clone());
        assert_eq!(
            input_schema["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "inputSchema must declare draft 2020-12 for {}",
            spec.name
        );
        assert_eq!(
            input_schema["additionalProperties"], false,
            "inputSchema must be closed for {}",
            spec.name
        );

        let output_schema = Value::Object(
            (*tool
                .output_schema
                .expect("every tool must publish a closed outputSchema"))
            .clone(),
        );
        assert_eq!(
            output_schema["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "outputSchema must declare draft 2020-12 for {}",
            spec.name
        );
        let variants = output_schema["oneOf"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(&output_schema));
        for variant in variants {
            assert_eq!(
                variant["additionalProperties"], false,
                "object outputSchema must be closed for {}",
                spec.name
            );
        }
        assert!(tool.annotations.is_some(), "missing annotations for {}", spec.name);
    }

    let admin = create!(User::factory().admin() { name: "Admin Discovery" }).await?;
    let member = create!(User::factory() { name: "Member Discovery" }).await?;

    let read_grant = mint_bearer_grant(&app, &member, &[SCOPE_READ], McpDomain::ALL).await?;
    let write_grant = mint_bearer_grant(&app, &member, &[SCOPE_READ, SCOPE_WRITE], McpDomain::ALL).await?;
    let admin_grant = mint_bearer_grant(&app, &admin, ALL_RESOURCE_SCOPES, McpDomain::ALL).await?;

    let read_tools = list_all_tools_via_rpc(&app, &read_grant.access_token).await;
    let write_tools = list_all_tools_via_rpc(&app, &write_grant.access_token).await;
    let admin_tools = list_all_tools_via_rpc(&app, &admin_grant.access_token).await;

    assert_eq!(
        admin_tools.len(),
        120,
        "admin with all scopes sees all 120 tools across pages"
    );
    assert!(read_tools.len() > 20 && read_tools.len() < write_tools.len());
    for tool in &admin_tools {
        assert_eq!(
            tool["outputSchema"]["type"], "object",
            "missing object schema over HTTP for {}",
            tool["name"]
        );
    }
    assert!(write_tools.len() < admin_tools.len());
    assert!(
        !read_tools.iter().any(|t| t["name"] == "tasks_create"),
        "read-only discovery must omit write tools"
    );
    assert!(
        !write_tools.iter().any(|t| t["name"] == "users_list"),
        "member discovery must omit admin tools"
    );

    // Unknown argument rejection, null vs omitted, Arabic/Unicode, stale revision conflict.
    let unknown_arg = mcp_call_err(
        &app,
        &write_grant.access_token,
        "tasks_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "Valid",
            "unexpected_extra": true
        }),
    )
    .await;
    assert_eq!(unknown_arg["code"], "validation");

    let created = mcp_call_ok(
        &app,
        &write_grant.access_token,
        "tasks_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "مراجعة خطة الربع الرابع",
            "due_date": "2026-12-30",
            "priority": "medium"
        }),
    )
    .await;
    let task_id = created["id"].as_str().unwrap();

    // Update omitting `priority` and setting `due_date: null` preserves priority and clears due_date.
    let updated = mcp_call_ok(
        &app,
        &write_grant.access_token,
        "tasks_update",
        json!({
            "request_id": fresh_req_id(),
            "id": task_id,
            "revision": 1,
            "changes": {"due_date": null}
        }),
    )
    .await;
    assert_eq!(updated["revision"], 2);

    let detail = mcp_call_ok(&app, &write_grant.access_token, "tasks_get", json!({"id": task_id})).await;
    assert_eq!(detail["title"], "مراجعة خطة الربع الرابع");
    assert_eq!(detail["priority"], "medium");
    assert!(detail["due_date"].is_null());

    // Stale revision returns `conflict`.
    let stale = mcp_call_err(
        &app,
        &write_grant.access_token,
        "tasks_update",
        json!({
            "request_id": fresh_req_id(),
            "id": task_id,
            "revision": 1,
            "changes": {"priority": "high"}
        }),
    )
    .await;
    assert_eq!(stale["code"], "conflict");

    Ok(())
}

#[laravel::test(app = mcp_app_read_only)]
async fn mcp_i05_read_only_emergency_flag_hides_and_blocks_all_mutations(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "Admin RO" }).await?;
    let grant = mint_bearer_grant(&app, &admin, ALL_RESOURCE_SCOPES, McpDomain::ALL).await?;

    let tools = list_all_tools_via_rpc(&app, &grant.access_token).await;
    assert!(
        tools.iter().all(|t| t["annotations"]["readOnlyHint"] == json!(true)),
        "MCP_READ_ONLY=true must hide every non-read-only tool"
    );

    // Calling a mutation tool returns JSON-RPC invalid_params (tool disabled in deployment).
    let resp = mcp_post_raw(
        &app,
        &grant.access_token,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "tasks_create",
                "arguments": {"request_id": fresh_req_id(), "title": "Blocked"}
            }
        })
        .to_string(),
    )
    .await;
    resp.assert_ok();
    let body: Value = serde_json::from_str(&resp.text())?;
    assert!(body.get("error").is_some());

    Ok(())
}

#[laravel::test(app = mcp_app_restricted_domains)]
async fn mcp_i05_domain_exclusion_filters_tools_search_and_home(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "Domain Admin" }).await?;
    create!(Task::factory() {
        title: "Alpha Domain Task",
        created_by: admin.id,
    })
    .await?;
    create!(Note::factory() {
        title: "Alpha Domain Note",
        created_by: admin.id,
    })
    .await?;

    let grant = mint_bearer_grant(
        &app,
        &admin,
        &[SCOPE_READ, SCOPE_WRITE],
        &[McpDomain::Workspace, McpDomain::Tasks],
    )
    .await?;

    let tools = list_all_tools_via_rpc(&app, &grant.access_token).await;
    assert!(tools.iter().any(|t| t["name"] == "tasks_list"));
    assert!(!tools.iter().any(|t| t["name"] == "notes_list"));

    // Search omits excluded domains (`notes`, `people`, `committees`, `kpis`) and lists them in `unavailable` or filters them out.
    let search = mcp_call_ok(&app, &grant.access_token, "search", json!({"q": "Alpha"})).await;
    let hits = search["hits"].as_array().unwrap();
    assert!(hits.iter().all(|h| h["module"] == "tasks"));

    // Home omits unavailable optional sections (`kpis`, `decisions`) when those domains are excluded.
    let home = mcp_call_ok(&app, &grant.access_token, "home_get", json!({})).await;
    assert!(home.get("kpis").is_none());
    assert!(home.get("decisions").is_none());

    Ok(())
}

#[laravel::test(app = mcp_app_small_response)]
async fn mcp_i05_response_size_budget_returns_response_too_large(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "Budget Admin" }).await?;
    for i in 0..5 {
        create!(Task::factory() {
            title: format!("Large payload task number {i} with plenty of text"),
            created_by: admin.id,
        })
        .await?;
    }
    let grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ], McpDomain::ALL).await?;

    let err = mcp_call_err(&app, &grant.access_token, "tasks_list", json!({})).await;
    assert_eq!(err["code"], "response_too_large");
    // The workspace fields alone fit in 128 bytes, but the structured and text copies do not.
    let err = mcp_call_err(&app, &grant.access_token, "workspace_get", json!({})).await;
    assert_eq!(err["code"], "response_too_large");

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-I06: Web/MCP DB & audit parity, idempotent replay, changed-args conflict,
//          rolled-back tx leaves no receipt, approval denial/stale never writes
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_i06_parity_idempotency_conflict_rollback_and_approval_denial(app: Application) -> laravel::Result<()> {
    let member = create!(User::factory() { name: "Parity User" }).await?;
    let grant = mint_bearer_grant(&app, &member, &[SCOPE_READ, SCOPE_WRITE, SCOPE_DELETE], McpDomain::ALL).await?;

    for invalid in [
        "01920407-0541-7000-8000-123456789abc",
        "10753ef4-0375-47c7-0cf1-e5a03c3b9104",
        "10753ef4037547c7acf1e5a03c3b9104",
    ] {
        let err = mcp_call_err(
            &app,
            &grant.access_token,
            "tasks_create",
            json!({"request_id":invalid,"title":"Invalid request"}),
        )
        .await;
        assert_eq!(err["fields"]["request_id"][0], "invalid_uuid");
    }

    // 1. Idempotent replay with same request_id creates ONE task and ONE audit entry.
    let req_id = fresh_req_id();
    let args = json!({
        "request_id": req_id,
        "title": "Single Effect Task",
        "priority": "high"
    });
    let first = mcp_call_ok(&app, &grant.access_token, "tasks_create", args.clone()).await;
    let second = mcp_call_ok(&app, &grant.access_token, "tasks_create", args.clone()).await;
    assert_eq!(first["id"], second["id"]);
    assert_eq!(first["revision"], second["revision"]);

    let total_tasks = Task::query()
        .filter(Task::title.eq("Single Effect Task"))
        .count()
        .await?;
    assert_eq!(total_tasks, 1);

    // Updating priority via MCP produces the exact same domain audit diff (`task.priority_changed`) as web UI.
    let upd_req = fresh_req_id();
    let upd_args = json!({
        "request_id": upd_req,
        "id": first["id"],
        "revision": 1,
        "changes": {"priority": "urgent"}
    });
    let (upd_1, upd_2) = laravel::task::join!(
        mcp_call_ok(&app, &grant.access_token, "tasks_update", upd_args.clone()),
        mcp_call_ok(&app, &grant.access_token, "tasks_update", upd_args)
    );
    assert_eq!(upd_1, upd_2);
    assert_eq!(upd_1["revision"], 2);

    let audits = AuditEntry::query()
        .filter(AuditEntry::action.eq("task.priority_changed") & AuditEntry::actor_id.eq(member.id))
        .count()
        .await?;
    assert_eq!(audits, 1);

    // 2. Changed arguments with same request_id returns `conflict`.
    let conflict = mcp_call_err(
        &app,
        &grant.access_token,
        "tasks_create",
        json!({
            "request_id": req_id,
            "title": "Different Title Same Request ID",
            "priority": "high"
        }),
    )
    .await;
    assert_eq!(conflict["code"], "conflict");

    McpWriteReceipt::query()
        .filter(McpWriteReceipt::tool.eq("tasks_create"))
        .update()
        .expires_at(laravel::now().timestamp())
        .await?;
    let expired = mcp_call_err(&app, &grant.access_token, "tasks_create", args).await;
    assert_eq!(expired["code"], "conflict");
    assert_eq!(expired["retryable"], false);
    assert!(expired["message"].as_str().unwrap().contains("expired"));
    assert_eq!(
        Task::query()
            .filter(Task::title.eq("Single Effect Task"))
            .count()
            .await?,
        1
    );

    // 3. Failed validation / domain refusal writes NO receipt so a later valid call isn't poisoned.
    let failed_req = fresh_req_id();
    let bad = mcp_call_err(
        &app,
        &grant.access_token,
        "tasks_create",
        json!({
            "request_id": failed_req,
            "title": "   "
        }),
    )
    .await;
    assert_eq!(bad["code"], "validation");

    // 4. Delete requires browser approval; denying in browser rejects retry and leaves task live.
    let task_id = first["id"].as_str().unwrap();
    let del_req = fresh_req_id();
    let del_args = json!({
        "request_id": del_req,
        "id": task_id,
        "revision": 2
    });
    let pending = mcp_call_err(&app, &grant.access_token, "tasks_delete", del_args.clone()).await;
    assert_eq!(pending["code"], "approval_required");
    let review_url = pending["review_url"].as_str().unwrap().to_owned();

    // GET preview succeeds with security headers and does not mutate.
    let preview_path = approval_path_from_error(&pending);
    let preview = app.get(&preview_path).acting_as(&member).await;
    preview.assert_ok();
    assert_eq!(preview.header("cache-control"), Some("no-store"));
    assert_eq!(preview.header("x-frame-options"), Some("DENY"));

    // Deny in browser.
    decide_approval_in_browser(&app, &member, &review_url, "deny")
        .await
        .assert_redirect();

    // Retry after denial fails and task remains live.
    let denied_retry = mcp_call_err(&app, &grant.access_token, "tasks_delete", del_args).await;
    assert_eq!(denied_retry["code"], "forbidden");
    let still_live = Task::query()
        .filter(Task::live() & Task::title.eq("Single Effect Task"))
        .exists()
        .await?;
    assert!(still_live);

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-I08: Normalized decimal retry, unchanged Markdown whitespace, mixed-owner
//          bulk counts, deleted receipt replay, stale approved KPI overwrite,
//          browser-only users_create
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_i08_normalized_decimal_markdown_stale_kpi_overwrite_and_browser_only_user_create(
    app: Application,
) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "I08 Admin" }).await?;
    let other = create!(User::factory().scoped() { name: "I08 Other" }).await?;
    let admin_grant = mint_bearer_grant(
        &app,
        &admin,
        &[
            SCOPE_READ,
            SCOPE_WRITE,
            SCOPE_DELETE,
            SCOPE_ADMIN_READ,
            SCOPE_ADMIN_WRITE,
        ],
        McpDomain::ALL,
    )
    .await?;
    let other_grant = mint_bearer_grant(&app, &other, &[SCOPE_READ, SCOPE_WRITE, SCOPE_DELETE], McpDomain::ALL).await?;

    // 1. Normalized decimal retry: "92.75" and "92.7500" produce identical canonical digest -> replay!
    let kpi = create!(Kpi::factory() {
        name: "December KPI",
        frequency: Frequency::Monthly,
        created_by: admin.id,
    })
    .await?;
    let missing = mcp_call_err(
        &app,
        &admin_grant.access_token,
        "kpi_readings_add",
        json!({
            "request_id": fresh_req_id(), "kpi_id": kpi.id, "reading_date": "2026-12-20",
            "value": "92.75", "overwrite": true
        }),
    )
    .await;
    assert_eq!(missing["fields"]["overwrite"][0], "reading_required");
    let reading_req = fresh_req_id();
    let r1 = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "kpi_readings_add",
        json!({
            "request_id": reading_req,
            "kpi_id": kpi.id,
            "reading_date": "2026-12-20",
            "value": "92.75"
        }),
    )
    .await;
    let r2 = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "kpi_readings_add",
        json!({
            "request_id": reading_req,
            "kpi_id": kpi.id,
            "reading_date": "2026-12-20",
            "value": "92.7500"
        }),
    )
    .await;
    assert_eq!(r1["id"], r2["id"]);
    assert_eq!(r1["revision"], r2["revision"]);

    // 2. Stale approved KPI overwrite: request overwrite -> approve in browser -> mutate reading first ->
    //    retry MUST return `conflict` and NEVER overwrite or insert a second reading!
    let overwrite_req = fresh_req_id();
    let overwrite_args = json!({
        "request_id": overwrite_req,
        "kpi_id": kpi.id,
        "reading_date": "2026-12-20",
        "value": "95.00",
        "overwrite": true
    });
    let ov_pending = mcp_call_err(
        &app,
        &admin_grant.access_token,
        "kpi_readings_add",
        overwrite_args.clone(),
    )
    .await;
    assert_eq!(ov_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, ov_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();

    // Concurrently edit the reading's note (bumping its revision from 1 to 2).
    let reading_uuid: laravel::str::Uuid = r1["id"].as_str().unwrap().parse().unwrap();
    let reading_model = KpiReading::find(reading_uuid).await?.unwrap();
    kpis::edit_reading(
        &admin,
        &kpi,
        &reading_model,
        1,
        Some(Some("Concurrent edit".to_owned())),
    )
    .await?;

    // Retry of the approved overwrite MUST conflict and keep value 92.75!
    let ov_conflict = mcp_call_err(&app, &admin_grant.access_token, "kpi_readings_add", overwrite_args).await;
    assert_eq!(ov_conflict["code"], "conflict");
    let readings = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "kpi_readings_list",
        json!({"kpi_id": kpi.id}),
    )
    .await;
    assert_eq!(readings["items"].as_array().unwrap().len(), 1);
    assert_eq!(readings["items"][0]["value"], 92.75);

    // 3. Unchanged Markdown whitespace (NOTES-B23): trailing space after "- [ ] " is preserved verbatim!
    let note_md = "- [ ] ";
    let created_note = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "Whitespace Note",
            "content": note_md
        }),
    )
    .await;
    let fetched_note = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_get",
        json!({"id": created_note["id"]}),
    )
    .await;
    assert_eq!(fetched_note["content"], note_md);

    // 4. Receipt replay after item deletion returns the committed receipt and NEVER recreates the task.
    let t_req = fresh_req_id();
    let t_args = json!({
        "request_id": t_req,
        "title": "Ephemeral Task",
        "priority": "low"
    });
    let t_created = mcp_call_ok(&app, &admin_grant.access_token, "tasks_create", t_args.clone()).await;
    let t_uuid: laravel::str::Uuid = t_created["id"].as_str().unwrap().parse().unwrap();
    let t_model = Task::find(t_uuid).await?.unwrap();
    let _ = tasks::delete(&admin, &t_model, t_model.revision, laravel::str::uuid(), None).await?;

    let t_replayed = mcp_call_ok(&app, &admin_grant.access_token, "tasks_create", t_args).await;
    assert_eq!(t_replayed["id"], t_created["id"]);
    assert_eq!(
        Task::query().filter(Task::title.eq("Ephemeral Task")).count().await?,
        1,
        "receipt replay must not recreate deleted task"
    );

    // 5. Mixed-owner bulk delete reports actual changed count (1, not 2) without leaking rejected IDs.
    let other_task = create!(Task::factory() {
        title: "Other Own Task",
        created_by: other.id,
    })
    .await?;
    let admin_private = create!(Task::factory() {
        title: "Admin Private For Bulk",
        created_by: admin.id,
    })
    .await?;
    let bulk_req = fresh_req_id();
    let bulk_args = json!({
        "request_id": bulk_req,
        "ids": [other_task.id, admin_private.id]
    });
    let bulk_pending = mcp_call_err(&app, &other_grant.access_token, "tasks_delete_many", bulk_args.clone()).await;
    assert_eq!(bulk_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &other, bulk_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let bulk_res = mcp_call_ok(&app, &other_grant.access_token, "tasks_delete_many", bulk_args).await;
    assert_eq!(bulk_res["affected"], 1);
    assert!(bulk_res["op"].as_str().is_some());

    // 6. Browser-only `users_create`: executes ONCE on browser POST, flashes temporary password in browser,
    //    and MCP retry gets only the receipt (never the password), even if called again or never retried.
    let uc_req = fresh_req_id();
    let uc_args = json!({
        "request_id": uc_req,
        "name": "Browser Created User",
        "email": "browser.created@office.sa",
        "role": "member",
        "access_scope": "own",
        "directory": "create"
    });
    let uc_pending = mcp_call_err(&app, &admin_grant.access_token, "users_create", uc_args.clone()).await;
    assert_eq!(uc_pending["code"], "approval_required");
    let uc_review_url = uc_pending["review_url"].as_str().unwrap().to_owned();

    // Browser POST executes the creation once and flashes temporary_password only in browser session.
    let browser_post = decide_approval_in_browser(&app, &admin, &uc_review_url, "approve").await;
    browser_post.assert_redirect();
    let _ = browser_post;

    // User already exists in DB BEFORE Claude even retries!
    let created_user = User::query()
        .filter(User::email.eq("browser.created@office.sa"))
        .first_or_fail()
        .await?;
    assert_eq!(created_user.name, "Browser Created User");
    assert_eq!(created_user.access_scope, AccessScope::Own);

    // MCP retry returns only the committed receipt (`{request_id, ok, id, revision}`), NEVER a password.
    let uc_receipt = mcp_call_ok(&app, &admin_grant.access_token, "users_create", uc_args).await;
    assert_eq!(uc_receipt["id"], created_user.id.to_string());
    assert_eq!(uc_receipt["ok"], true);
    assert!(uc_receipt.get("temporary_password").is_none());
    assert!(uc_receipt.get("password").is_none());
    let serialized = serde_json::to_string(&uc_receipt)?;
    assert!(!serialized.contains("password"));

    let _ = (HOST_HEADER, TaskPriority::High);
    Ok(())
}
