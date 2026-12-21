use app::actions::users;
use app::config::mcp::{
    ALL_RESOURCE_SCOPES, McpDomain, SCOPE_ACCOUNT, SCOPE_ADMIN_READ, SCOPE_ADMIN_WRITE, SCOPE_DELETE, SCOPE_READ,
    SCOPE_WRITE,
};
use app::models::{AccessScope, Committee, CommitteeStatus, Note, Person, Task, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::mcp::{
    decide_approval_in_browser, fresh_req_id, mcp_app_full, mcp_call_err, mcp_call_ok, mcp_post_raw, mint_bearer_grant,
};

// ---------------------------------------------------------------------------
// MCP-B01: Search Arabic & English, scoped home, steering committee note ->
//          task -> subtasks -> reorder -> block complete -> approved force ->
//          undo -> reopen -> snooze -> close -> group -> delete -> restore
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_b01_search_home_and_full_task_subtask_lifecycle(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "B01 Admin" }).await?;
    let assignee = Person::factory()
        .named("Tariq Al-Mansoor")
        .assignable()
        .create()
        .await?;

    let grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ, SCOPE_WRITE, SCOPE_DELETE], McpDomain::ALL).await?;

    let steering_note = mcp_call_ok(
        &app,
        &grant.access_token,
        "notes_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "Steering Committee — خطة المشروع",
            "content": format!("Action for @[Tariq Al-Mansoor]({})", assignee.id)
        }),
    )
    .await;
    let steering_note_id = steering_note["id"].as_str().unwrap().to_owned();

    // Search English & Arabic.
    let en_search = mcp_call_ok(&app, &grant.access_token, "search", json!({"q": "Steering"})).await;
    assert!(
        en_search["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["id"] == steering_note_id && h["module"] == "notes")
    );
    let ar_search = mcp_call_ok(&app, &grant.access_token, "search", json!({"q": "المشروع"})).await;
    assert!(
        ar_search["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["id"] == steering_note_id)
    );
    // Single-char query returns empty hits.
    let short_search = mcp_call_ok(&app, &grant.access_token, "search", json!({"q": "a"})).await;
    assert_eq!(short_search["hits"].as_array().unwrap().len(), 0);

    // Home projection succeeds.
    let home = mcp_call_ok(&app, &grant.access_token, "home_get", json!({})).await;
    assert!(!home["tasks"]["week"].as_array().unwrap().is_empty());

    // Create parent task linked to steering note and assigned to Tariq.
    let parent = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "Review JV contract",
            "status": "next_action",
            "priority": "medium",
            "due_date": "2026-12-24",
            "owner_id": assignee.id,
            "source_note_id": steering_note_id
        }),
    )
    .await;
    let parent_id = parent["id"].as_str().unwrap();

    // Update priority and clear only due_date (preserving owner).
    let upd = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_update",
        json!({
            "request_id": fresh_req_id(),
            "id": parent_id,
            "revision": 1,
            "changes": {"priority": "high", "due_date": null}
        }),
    )
    .await;
    assert_eq!(upd["revision"], 2);
    let detail = mcp_call_ok(&app, &grant.access_token, "tasks_get", json!({"id": parent_id})).await;
    assert_eq!(detail["priority"], "high");
    assert!(detail["due_date"].is_null());
    assert_eq!(detail["owner"]["id"], assignee.id.to_string());
    assert_eq!(detail["source_note"]["id"], steering_note_id);

    // Add 2 subtasks and reorder them (approval required).
    let sub1 = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "Subtask One",
            "parent_id": parent_id
        }),
    )
    .await;
    let sub2 = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "Subtask Two",
            "parent_id": parent_id
        }),
    )
    .await;

    let reorder_args = json!({
        "request_id": fresh_req_id(),
        "parent_id": parent_id,
        "ids": [sub2["id"], sub1["id"]]
    });
    let reorder_pending = mcp_call_err(
        &app,
        &grant.access_token,
        "tasks_reorder_subtasks",
        reorder_args.clone(),
    )
    .await;
    assert_eq!(reorder_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, reorder_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let reorder_ok = mcp_call_ok(&app, &grant.access_token, "tasks_reorder_subtasks", reorder_args).await;
    assert_eq!(reorder_ok["ok"], true);

    // Parent completion with open subtasks is blocked (`open_subtasks`) when force=false.
    let blocked = mcp_call_err(
        &app,
        &grant.access_token,
        "tasks_complete",
        json!({
            "request_id": fresh_req_id(),
            "id": parent_id,
            "revision": 2
        }),
    )
    .await;
    assert_eq!(blocked["code"], "open_subtasks");

    // Force complete requires browser approval, then succeeds and returns server-generated `op`.
    let force_args = json!({
        "request_id": fresh_req_id(),
        "id": parent_id,
        "revision": 2,
        "force": true
    });
    let force_pending = mcp_call_err(&app, &grant.access_token, "tasks_complete", force_args.clone()).await;
    assert_eq!(force_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, force_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let completed = mcp_call_ok(&app, &grant.access_token, "tasks_complete", force_args).await;
    let completion_op = completed["op"].as_str().expect("completion op").to_owned();
    let rev = completed["revision"].as_i64().unwrap();

    // Undo completion with the server-generated op.
    let undone = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_undo_completion",
        json!({
            "request_id": fresh_req_id(),
            "id": parent_id,
            "op": completion_op
        }),
    )
    .await;
    assert!(undone["revision"].as_i64().unwrap() > rev);
    let rev = undone["revision"].as_i64().unwrap();

    // Snooze & unsnooze.
    let snoozed = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_snooze",
        json!({
            "request_id": fresh_req_id(),
            "id": parent_id,
            "revision": rev,
            "until": "2027-01-15"
        }),
    )
    .await;
    let rev = snoozed["revision"].as_i64().unwrap();
    let replay = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_undo_completion",
        json!({
            "request_id": fresh_req_id(), "id": parent_id, "op": completion_op
        }),
    )
    .await;
    assert_eq!(replay["revision"], undone["revision"]);
    let unsnoozed = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_unsnooze",
        json!({
            "request_id": fresh_req_id(),
            "id": parent_id,
            "revision": rev
        }),
    )
    .await;
    let rev = unsnoozed["revision"].as_i64().unwrap();

    // Close & reopen closed.
    let closed = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_close",
        json!({
            "request_id": fresh_req_id(),
            "id": parent_id,
            "revision": rev
        }),
    )
    .await;
    let rev = closed["revision"].as_i64().unwrap();
    let reopened = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_reopen_closed",
        json!({
            "request_id": fresh_req_id(),
            "id": parent_id,
            "revision": rev
        }),
    )
    .await;
    let rev = reopened["revision"].as_i64().unwrap();

    // Group two standalone tasks (requires approval).
    let g1 = create!(Task::factory() { title: "Group A", created_by: admin.id }).await?;
    let g2 = create!(Task::factory() { title: "Group B", created_by: admin.id }).await?;
    let group_args = json!({
        "request_id": fresh_req_id(),
        "ids": [g1.id, g2.id],
        "title": "Grouped Parent"
    });
    let group_pending = mcp_call_err(&app, &grant.access_token, "tasks_group", group_args.clone()).await;
    assert_eq!(group_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, group_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let grouped = mcp_call_ok(&app, &grant.access_token, "tasks_group", group_args).await;
    assert!(grouped["id"].as_str().is_some());

    // Delete & restore by op.
    let del_args = json!({
        "request_id": fresh_req_id(),
        "id": parent_id,
        "revision": rev,
        "reason": "Completed review"
    });
    let del_pending = mcp_call_err(&app, &grant.access_token, "tasks_delete", del_args.clone()).await;
    assert_eq!(del_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, del_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let deleted = mcp_call_ok(&app, &grant.access_token, "tasks_delete", del_args).await;
    let del_op = deleted["op"].as_str().unwrap();
    let del_rev = deleted["revision"].as_i64().unwrap();

    let restored = mcp_call_ok(
        &app,
        &grant.access_token,
        "tasks_restore",
        json!({
            "request_id": fresh_req_id(),
            "id": parent_id,
            "revision": del_rev,
            "op": del_op
        }),
    )
    .await;
    assert!(restored["revision"].as_i64().unwrap() > del_rev);

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-B02: Notes checklists, mentions, participant content-only edit, tags,
//          attach/detach, archive, trash, people duplicate & non-assignable
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_b02_notes_checklists_mentions_tags_links_and_people_duplicates(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "B02 Admin" }).await?;
    let participant_user = create!(User::factory().scoped() { name: "Participant" }).await?;
    let participant_person = Person::factory().named("Layla Participant").create().await?;
    let _ = users::link_person(&admin, &participant_user, Some(participant_person.id)).await?;

    let admin_grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ, SCOPE_WRITE, SCOPE_DELETE], McpDomain::ALL).await?;
    let part_grant = mint_bearer_grant(&app, &participant_user, &[SCOPE_READ, SCOPE_WRITE], McpDomain::ALL).await?;

    // Create note with checklist and mention of participant_person.
    let content = format!(
        "Notes with @[Layla Participant]({})\n- [ ] Item zero\n- [ ] Item one ",
        participant_person.id
    );
    let created = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "Board Prep",
            "content": content,
            "note_type": "board_meeting"
        }),
    )
    .await;
    let note_id = created["id"].as_str().unwrap();

    // Participant can toggle checklist item (uses update_content) and edit content only,
    // but CANNOT edit title/tags (metadata requires NotePolicy::update).
    let toggled = mcp_call_ok(
        &app,
        &part_grant.access_token,
        "notes_toggle_checklist_item",
        json!({
            "request_id": fresh_req_id(),
            "id": note_id,
            "revision": 1,
            "index": 0
        }),
    )
    .await;
    let rev = toggled["revision"].as_i64().unwrap();

    let forbidden_meta = mcp_call_err(
        &app,
        &part_grant.access_token,
        "notes_update",
        json!({
            "request_id": fresh_req_id(),
            "id": note_id,
            "revision": rev,
            "changes": {"title": "Hijacked Title"}
        }),
    )
    .await;
    assert_eq!(forbidden_meta["code"], "forbidden");

    // Admin updates tags, creates task from note, attaches & detaches another task, archives & unarchives.
    let tagged = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_update",
        json!({
            "request_id": fresh_req_id(),
            "id": note_id,
            "revision": rev,
            "changes": {"tags": ["board", "q4"]}
        }),
    )
    .await;
    let rev = tagged["revision"].as_i64().unwrap();

    let note_task = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_create_task",
        json!({
            "request_id": fresh_req_id(),
            "note_id": note_id,
            "title": "Follow-up from Board Prep"
        }),
    )
    .await;
    assert!(note_task["id"].as_str().is_some());

    let extra_task = create!(Task::factory() { title: "Attachable Task", created_by: admin.id }).await?;
    mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_attach_task",
        json!({
            "request_id": fresh_req_id(),
            "note_id": note_id,
            "task_id": extra_task.id
        }),
    )
    .await;
    mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_detach_task",
        json!({
            "request_id": fresh_req_id(),
            "note_id": note_id,
            "task_id": extra_task.id
        }),
    )
    .await;

    let archived = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_archive",
        json!({"request_id": fresh_req_id(), "id": note_id, "revision": rev}),
    )
    .await;
    let rev = archived["revision"].as_i64().unwrap();
    mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_unarchive",
        json!({"request_id": fresh_req_id(), "id": note_id, "revision": rev}),
    )
    .await;

    // People: create external non-assignable mention person, duplicate refusal & approved confirm_duplicate.
    let ext = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "notes_create_mention_person",
        json!({
            "request_id": fresh_req_id(),
            "note_id": note_id,
            "full_name": "External Advisor"
        }),
    )
    .await;
    let ext_detail = mcp_call_ok(&app, &admin_grant.access_token, "people_get", json!({"id": ext["id"]})).await;
    assert_eq!(ext_detail["is_assignable"], false);

    // Non-assignable person cannot be assigned as a task owner.
    let bad_owner = mcp_call_err(
        &app,
        &admin_grant.access_token,
        "tasks_create",
        json!({
            "request_id": fresh_req_id(),
            "title": "Bad Owner Task",
            "owner_id": ext["id"]
        }),
    )
    .await;
    assert_eq!(bad_owner["code"], "validation");

    // Duplicate person creation returns `duplicate` when confirm_duplicate=false; requires approval when true.
    let dup_err = mcp_call_err(
        &app,
        &admin_grant.access_token,
        "people_create",
        json!({
            "request_id": fresh_req_id(),
            "full_name": "External Advisor"
        }),
    )
    .await;
    assert_eq!(dup_err["code"], "duplicate");

    let confirm_args = json!({
        "request_id": fresh_req_id(),
        "full_name": "External Advisor",
        "confirm_duplicate": true
    });
    let confirm_pending = mcp_call_err(&app, &admin_grant.access_token, "people_create", confirm_args.clone()).await;
    assert_eq!(confirm_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, confirm_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let confirmed = mcp_call_ok(&app, &admin_grant.access_token, "people_create", confirm_args).await;
    assert!(confirmed["id"].as_str().is_some());

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-B03: Committees, members, decisions, archived refusal, comments, notices
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_b03_committees_decisions_comments_and_notifications(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "B03 Admin" }).await?;
    let grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ, SCOPE_WRITE, SCOPE_DELETE], McpDomain::ALL).await?;

    let committee = mcp_call_ok(
        &app,
        &grant.access_token,
        "committees_create",
        json!({
            "request_id": fresh_req_id(),
            "name": "Audit Committee",
            "scope": "internal"
        }),
    )
    .await;
    let cid = committee["id"].as_str().unwrap();

    // Add & update member.
    let member = mcp_call_ok(
        &app,
        &grant.access_token,
        "committee_members_add",
        json!({
            "request_id": fresh_req_id(),
            "committee_id": cid,
            "name": "Dr. Khalid",
            "role": "chair"
        }),
    )
    .await;
    let m_upd = mcp_call_ok(
        &app,
        &grant.access_token,
        "committee_members_update",
        json!({
            "request_id": fresh_req_id(),
            "committee_id": cid,
            "id": member["id"],
            "revision": member["revision"],
            "changes": {"role": "vice_chair"}
        }),
    )
    .await;
    assert!(m_upd["revision"].as_i64().unwrap() > member["revision"].as_i64().unwrap());

    // Add decision linked to a note belonging to this committee, then create a decision task.
    let committee_uuid: laravel::str::Uuid = cid.parse().unwrap();
    let note = create!(Note::factory() {
        title: "Audit Minutes",
        committee_id: Some(committee_uuid),
        created_by: admin.id,
    })
    .await?;
    let decision = mcp_call_ok(
        &app,
        &grant.access_token,
        "committee_decisions_add",
        json!({
            "request_id": fresh_req_id(),
            "committee_id": cid,
            "title": "Approve Q4 Controls",
            "source_note_id": note.id
        }),
    )
    .await;
    let d_task = mcp_call_ok(
        &app,
        &grant.access_token,
        "committee_decisions_create_task",
        json!({
            "request_id": fresh_req_id(),
            "committee_id": cid,
            "decision_id": decision["id"],
            "title": "Implement Q4 Controls"
        }),
    )
    .await;
    let task_id = d_task["id"].as_str().unwrap();

    // Archived committee refuses new task creation.
    let archived_committee = create!(Committee::factory() {
        name: "Archived Committee",
        status: CommitteeStatus::Archived,
        created_by: admin.id,
    })
    .await?;
    let arch_err = mcp_call_err(
        &app,
        &grant.access_token,
        "committees_create_task",
        json!({
            "request_id": fresh_req_id(),
            "committee_id": archived_committee.id,
            "title": "Should Fail"
        }),
    )
    .await;
    assert_eq!(arch_err["code"], "validation");

    // Comments: add, like, unlike, pin, unpin, list, delete (requires approval).
    let comment = mcp_call_ok(
        &app,
        &grant.access_token,
        "comments_add",
        json!({
            "request_id": fresh_req_id(),
            "entity_type": "task",
            "entity_id": task_id,
            "body": "Looks good to proceed."
        }),
    )
    .await;
    let comment_id = comment["id"].as_str().unwrap();

    mcp_call_ok(
        &app,
        &grant.access_token,
        "comments_set_like",
        json!({"request_id": fresh_req_id(), "id": comment_id, "liked": true}),
    )
    .await;
    mcp_call_ok(
        &app,
        &grant.access_token,
        "comments_set_pin",
        json!({"request_id": fresh_req_id(), "id": comment_id, "pinned": true}),
    )
    .await;

    let clist = mcp_call_ok(
        &app,
        &grant.access_token,
        "comments_list",
        json!({"entity_type": "task", "entity_id": task_id}),
    )
    .await;
    assert_eq!(clist["items"].as_array().unwrap().len(), 1);
    assert_eq!(clist["items"][0]["liked"], true);
    assert_eq!(clist["items"][0]["pinned"], true);

    for (tool, args) in [
        ("comments_delete", json!({"id": comment_id})),
        (
            "committee_members_remove",
            json!({"committee_id":cid, "id":member["id"]}),
        ),
        (
            "committee_decisions_remove",
            json!({"committee_id":cid, "id":decision["id"]}),
        ),
    ] {
        assert_removal_replays(&app, &admin, &grant.access_token, tool, args).await;
    }

    // Notifications: unread_count and feed succeed.
    let unread = mcp_call_ok(&app, &grant.access_token, "notifications_unread_count", json!({})).await;
    assert!(unread["unread"].as_i64().is_some());
    let feed = mcp_call_ok(&app, &grant.access_token, "notifications_list", json!({})).await;
    assert!(feed["items"].is_array());

    Ok(())
}

async fn assert_removal_replays(app: &Application, user: &User, token: &str, tool: &str, mut args: Value) {
    args["request_id"] = json!(fresh_req_id());
    let pending = mcp_call_err(app, token, tool, args.clone()).await;
    assert_eq!(pending["code"], "approval_required", "{tool}");
    decide_approval_in_browser(app, user, pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let receipt = mcp_call_ok(app, token, tool, args.clone()).await;
    assert_eq!(mcp_call_ok(app, token, tool, args.clone()).await, receipt, "{tool}");
    args["request_id"] = json!(fresh_req_id());
    assert_eq!(
        mcp_call_err(app, token, tool, args).await["code"],
        "not_found",
        "{tool}"
    );
}

// ---------------------------------------------------------------------------
// MCP-B04: Objectives, KPIs, assigned owner reading 92.75, note edit,
//          duplicate refusal, targets permission, approved overwrite, rounding,
//          period validation, null clearing, trash/restore, objective delete
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_b04_objectives_kpis_readings_rounding_targets_and_trash(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "B04 Admin" }).await?;
    let creator = create!(User::factory().scoped() { name: "KPI Creator" }).await?;
    let owner_user = create!(User::factory().scoped() { name: "KPI Owner" }).await?;
    let owner_person = Person::factory()
        .named("KPI Owner Person")
        .assignable()
        .create()
        .await?;
    let _ = users::link_person(&admin, &owner_user, Some(owner_person.id)).await?;

    let admin_grant = mint_bearer_grant(&app, &admin, ALL_RESOURCE_SCOPES, McpDomain::ALL).await?;
    let creator_grant =
        mint_bearer_grant(&app, &creator, &[SCOPE_READ, SCOPE_WRITE, SCOPE_DELETE], McpDomain::ALL).await?;
    let owner_grant = mint_bearer_grant(&app, &owner_user, &[SCOPE_READ, SCOPE_WRITE], McpDomain::ALL).await?;

    // Admin creates an objective (requires approval because M scope).
    let obj_args = json!({
        "request_id": fresh_req_id(),
        "name": "Operational Excellence"
    });
    let obj_pending = mcp_call_err(&app, &admin_grant.access_token, "objectives_create", obj_args.clone()).await;
    assert_eq!(obj_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, obj_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let objective = mcp_call_ok(&app, &admin_grant.access_token, "objectives_create", obj_args).await;
    let obj_id = objective["id"].as_str().unwrap();

    // Creator creates a quarterly KPI assigned to `owner_person`.
    let kpi = mcp_call_ok(
        &app,
        &creator_grant.access_token,
        "kpis_create",
        json!({
            "request_id": fresh_req_id(),
            "name": "On-time Delivery",
            "unit": "percent",
            "direction": "higher",
            "frequency": "quarterly",
            "objective_id": obj_id,
            "owner_id": owner_person.id
        }),
    )
    .await;
    let kpi_id = kpi["id"].as_str().unwrap();

    // Assigned owner logs 92.75126 (rounds to 4 decimal places -> 92.7513).
    let r1 = mcp_call_ok(
        &app,
        &owner_grant.access_token,
        "kpi_readings_add",
        json!({
            "request_id": fresh_req_id(),
            "kpi_id": kpi_id,
            "reading_date": "2026-12-20",
            "value": "92.75126",
            "note": "December operating review"
        }),
    )
    .await;
    let r1_list = mcp_call_ok(
        &app,
        &owner_grant.access_token,
        "kpi_readings_list",
        json!({"kpi_id": kpi_id}),
    )
    .await;
    assert_eq!(r1_list["items"][0]["value"], 92.7513);

    // Owner edits reading note (including null to clear).
    mcp_call_ok(
        &app,
        &owner_grant.access_token,
        "kpi_readings_update",
        json!({
            "request_id": fresh_req_id(),
            "kpi_id": kpi_id,
            "id": r1["id"],
            "revision": r1["revision"],
            "note": null
        }),
    )
    .await;

    // Same date with overwrite=false returns `duplicate`.
    let dup = mcp_call_err(
        &app,
        &owner_grant.access_token,
        "kpi_readings_add",
        json!({
            "request_id": fresh_req_id(),
            "kpi_id": kpi_id,
            "reading_date": "2026-12-20",
            "value": "93.0"
        }),
    )
    .await;
    assert_eq!(dup["code"], "duplicate");

    // Assigned owner (not creator/admin) CANNOT set targets (`forbidden`).
    let owner_target = mcp_call_err(
        &app,
        &owner_grant.access_token,
        "kpi_targets_set",
        json!({
            "request_id": fresh_req_id(),
            "kpi_id": kpi_id,
            "items": [{"year": 2026, "period": 4, "target_value": "95"}]
        }),
    )
    .await;
    assert_eq!(owner_target["code"], "forbidden");

    // Creator invalid quarterly period 5 -> validation error.
    let bad_period = mcp_call_err(
        &app,
        &creator_grant.access_token,
        "kpi_targets_set",
        json!({
            "request_id": fresh_req_id(),
            "kpi_id": kpi_id,
            "items": [{"year": 2026, "period": 5, "target_value": "95"}]
        }),
    )
    .await;
    assert_eq!(bad_period["code"], "validation");

    // Creator repeated period -> validation error.
    let dup_period = mcp_call_err(
        &app,
        &creator_grant.access_token,
        "kpi_targets_set",
        json!({
            "request_id": fresh_req_id(),
            "kpi_id": kpi_id,
            "items": [
                {"year": 2026, "period": 4, "target_value": "95"},
                {"year": 2026, "period": 4, "target_value": "96"}
            ]
        }),
    )
    .await;
    assert_eq!(dup_period["code"], "validation");

    // Creator sets target Q4 2026 (approval required), then clears it with null.
    let set_args = json!({
        "request_id": fresh_req_id(),
        "kpi_id": kpi_id,
        "items": [{"year": 2026, "period": 4, "target_value": "95"}]
    });
    let set_pending = mcp_call_err(&app, &creator_grant.access_token, "kpi_targets_set", set_args.clone()).await;
    assert_eq!(set_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &creator, set_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    mcp_call_ok(&app, &creator_grant.access_token, "kpi_targets_set", set_args).await;

    let targets = mcp_call_ok(
        &app,
        &creator_grant.access_token,
        "kpi_targets_list",
        json!({"kpi_id": kpi_id}),
    )
    .await;
    assert_eq!(targets["items"].as_array().unwrap().len(), 1);
    assert_eq!(targets["items"][0]["target_value"], 95.0);

    let clear_args = json!({
        "request_id": fresh_req_id(),
        "kpi_id": kpi_id,
        "items": [{"year": 2026, "period": 4, "target_value": null}]
    });
    let clear_pending = mcp_call_err(&app, &creator_grant.access_token, "kpi_targets_set", clear_args.clone()).await;
    decide_approval_in_browser(&app, &creator, clear_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    mcp_call_ok(&app, &creator_grant.access_token, "kpi_targets_set", clear_args).await;
    let targets_after = mcp_call_ok(
        &app,
        &creator_grant.access_token,
        "kpi_targets_list",
        json!({"kpi_id": kpi_id}),
    )
    .await;
    assert_eq!(targets_after["items"].as_array().unwrap().len(), 0);

    assert_removal_replays(
        &app,
        &admin,
        &admin_grant.access_token,
        "kpi_readings_remove",
        json!({"kpi_id":kpi_id, "id":r1["id"]}),
    )
    .await;

    // Trash & restore KPI.
    let del_kpi_args = json!({"request_id": fresh_req_id(), "id": kpi_id, "revision": 1});
    let del_kpi_pending = mcp_call_err(&app, &creator_grant.access_token, "kpis_delete", del_kpi_args.clone()).await;
    decide_approval_in_browser(
        &app,
        &creator,
        del_kpi_pending["review_url"].as_str().unwrap(),
        "approve",
    )
    .await
    .assert_redirect();
    let del_kpi = mcp_call_ok(&app, &creator_grant.access_token, "kpis_delete", del_kpi_args).await;
    mcp_call_ok(
        &app,
        &creator_grant.access_token,
        "kpis_restore",
        json!({
            "request_id": fresh_req_id(),
            "id": kpi_id,
            "revision": del_kpi["revision"],
            "op": del_kpi["op"]
        }),
    )
    .await;

    // Admin deletes objective (requires approval, M+D).
    let del_obj_args = json!({"request_id": fresh_req_id(), "id": obj_id, "revision": 1});
    let del_obj_pending = mcp_call_err(
        &app,
        &admin_grant.access_token,
        "objectives_delete",
        del_obj_args.clone(),
    )
    .await;
    assert_eq!(del_obj_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, del_obj_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    mcp_call_ok(&app, &admin_grant.access_token, "objectives_delete", del_obj_args).await;

    Ok(())
}

#[laravel::test(app = mcp_app_full)]
async fn mcp_b05_busy_backup_can_retry_the_same_approval(app: Application) -> laravel::Result<()> {
    use app::actions::backups;
    use app::jobs::CreateBackup;
    let queue = laravel::queue::fake();
    let admin = User::factory().admin().create().await?;
    let grant = mint_bearer_grant(&app, &admin, ALL_RESOURCE_SCOPES, McpDomain::ALL).await?;
    let args = json!({"request_id": fresh_req_id()});
    let pending = mcp_call_err(&app, &grant.access_token, "backups_create", args.clone()).await;
    decide_approval_in_browser(&app, &admin, pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    assert!(backups::claim().await?);
    let busy = mcp_call_err(&app, &grant.access_token, "backups_create", args.clone()).await;
    assert_eq!(busy["code"], "in_progress");
    queue.assert_nothing_pushed();
    backups::finished().await?;
    let accepted = mcp_call_ok(&app, &grant.access_token, "backups_create", args.clone()).await;
    assert_eq!(accepted["accepted"], true);
    assert_eq!(
        accepted,
        mcp_call_ok(&app, &grant.access_token, "backups_create", args).await
    );
    queue.assert_pushed_times::<CreateBackup>(1);
    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-B05: Personal account prefs & redacted sessions, admin tools, last_admin,
//          own_account, allowlisted settings, no secret-bearing/unsupported tools
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_b05_account_preferences_sessions_admin_invariants_and_boundaries(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "Sole Admin" }).await?;
    let member = create!(User::factory() {
        name: "Regular Member",
        access_scope: AccessScope::All,
    })
    .await?;

    let admin_grant = mint_bearer_grant(&app, &admin, ALL_RESOURCE_SCOPES, McpDomain::ALL).await?;
    let member_grant = mint_bearer_grant(&app, &member, &[SCOPE_READ, SCOPE_ACCOUNT], McpDomain::ALL).await?;

    // 1. Account preferences & redacted sessions (no Set-Cookie, no session IDs/IPs/UA).
    mcp_call_ok(
        &app,
        &member_grant.access_token,
        "account_set_preference",
        json!({"request_id": fresh_req_id(), "key": "user.theme", "value": "dark"}),
    )
    .await;
    let acct = mcp_call_ok(&app, &member_grant.access_token, "account_get", json!({})).await;
    assert!(
        acct["preferences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["key"] == "user.theme" && p["value"] == "dark")
    );

    let sessions = mcp_call_ok(&app, &member_grant.access_token, "account_sessions_list", json!({})).await;
    for row in sessions["items"].as_array().unwrap() {
        let obj = row.as_object().unwrap();
        assert_eq!(obj.len(), 1);
        assert!(obj.contains_key("last_activity"));
    }

    // 2. Admin overview, users_list, audit_list (no raw details/reasons), mail_status & sign_in_status (no secrets).
    let overview = mcp_call_ok(&app, &admin_grant.access_token, "admin_overview", json!({})).await;
    assert_eq!(overview["admins"], 1);
    assert!(overview["active"].as_i64().unwrap() >= 2);

    let users_res = mcp_call_ok(&app, &admin_grant.access_token, "users_list", json!({})).await;
    assert_eq!(users_res["items"].as_array().unwrap().len(), 2);

    let mail = mcp_call_ok(&app, &admin_grant.access_token, "mail_status", json!({})).await;
    let mail_obj = mail.as_object().unwrap();
    assert!(mail_obj.contains_key("source"));
    assert!(mail_obj.contains_key("has_password"));
    assert!(mail_obj.contains_key("can_send"));
    assert!(!mail_obj.contains_key("password"));
    assert!(!mail_obj.contains_key("host"));

    let sign_in = mcp_call_ok(&app, &admin_grant.access_token, "sign_in_status", json!({})).await;
    assert!(sign_in["google"].as_object().unwrap().contains_key("has_secret"));
    assert!(!sign_in["google"].as_object().unwrap().contains_key("client_secret"));

    // 3. `own_account` / `last_admin` invariants preserved on `users_update`.
    let self_demote_args = json!({
        "request_id": fresh_req_id(),
        "id": admin.id,
        "revision": admin.revision,
        "name": "Sole Admin",
        "role": "member",
        "access_scope": "all",
        "is_active": true
    });
    let demote_pending = mcp_call_err(
        &app,
        &admin_grant.access_token,
        "users_update",
        self_demote_args.clone(),
    )
    .await;
    assert_eq!(demote_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, demote_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    let demote_err = mcp_call_err(&app, &admin_grant.access_token, "users_update", self_demote_args).await;
    assert_eq!(demote_err["code"], "validation");

    // 4. Settings allowlist: safe key succeeds with approval, unknown/secret key rejected.
    let bad_key = mcp_call_err(
        &app,
        &admin_grant.access_token,
        "settings_get",
        json!({"key": "mail.password"}),
    )
    .await;
    assert_eq!(bad_key["code"], "validation");

    let set_ws_args = json!({
        "request_id": fresh_req_id(),
        "key": "workspace.name",
        "value": "Executive Office"
    });
    let set_ws_pending = mcp_call_err(&app, &admin_grant.access_token, "settings_update", set_ws_args.clone()).await;
    assert_eq!(set_ws_pending["code"], "approval_required");
    decide_approval_in_browser(&app, &admin, set_ws_pending["review_url"].as_str().unwrap(), "approve")
        .await
        .assert_redirect();
    mcp_call_ok(&app, &admin_grant.access_token, "settings_update", set_ws_args).await;

    let got_ws = mcp_call_ok(
        &app,
        &admin_grant.access_token,
        "settings_get",
        json!({"key": "workspace.name"}),
    )
    .await;
    assert_eq!(got_ws["value"], "Executive Office");

    // 5. Audit list omits raw details and reasons.
    let audit = mcp_call_ok(&app, &admin_grant.access_token, "audit_list", json!({})).await;
    for row in audit["items"].as_array().unwrap() {
        let obj = row.as_object().unwrap();
        assert!(!obj.contains_key("details"));
        assert!(!obj.contains_key("reason"));
    }

    // 6. Jobs & updates read-only inspection works; unsupported/secret-bearing tools are not callable.
    let jobs = mcp_call_ok(&app, &admin_grant.access_token, "jobs_list", json!({})).await;
    assert!(jobs["items"].is_array());
    let upd_status = mcp_call_ok(&app, &admin_grant.access_token, "updates_status", json!({})).await;
    assert!(upd_status.is_object());

    for forbidden_tool in ["users_delete", "mail_update", "sql_query", "execute", "backups_restore"] {
        let resp = mcp_post_raw(
            &app,
            &admin_grant.access_token,
            json!({
                "jsonrpc": "2.0",
                "id": 99,
                "method": "tools/call",
                "params": {"name": forbidden_tool, "arguments": {}}
            })
            .to_string(),
        )
        .await;
        resp.assert_ok();
        let body: Value = serde_json::from_str(&resp.text())?;
        assert!(
            body.get("error").is_some(),
            "unsupported tool {forbidden_tool} must return JSON-RPC error"
        );
    }

    let _ = (SCOPE_ADMIN_READ, SCOPE_ADMIN_WRITE);
    Ok(())
}
