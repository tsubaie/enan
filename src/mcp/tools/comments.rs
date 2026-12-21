use laravel::auth::Authorizable;
use laravel::str::Uuid;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::{audit, comments};
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{ApprovalReviewPayload, ApprovalSpec};
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{canonical_json_digest, run_db_write};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    ack_schema, array_s, bool_s, choice_s, enum_s, int_s, nested_object, nullable, object_schema, page_of_schema,
    page_props, str_s, time_s, uuid_s,
};
use crate::mcp::tools::common::{ack_json, decode_strict, extract_routing_uuid, parse_request_id};
use crate::models::{
    Comment, CommentPolicy, Committee, CommitteePolicy, Kpi, KpiPolicy, Note, NotePolicy, Person, PersonPolicy, Task,
    TaskPolicy,
};

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "comments_list",
            title: "List comments",
            description: "List comments on an authorized task, person, or KPI.",
            domain: McpDomain::Comments,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: comments_list_in,
            output_schema: comments_list_out,
            handler: |ctx, args| Box::pin(handle_list(ctx, args)),
        },
        ToolSpec {
            name: "comments_add",
            title: "Add comment",
            description: "Post a comment on an authorized task, person, or KPI.",
            domain: McpDomain::Comments,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: comments_add_in,
            output_schema: comments_add_out,
            handler: |ctx, args| Box::pin(handle_add(ctx, args)),
        },
        ToolSpec {
            name: "comments_delete",
            title: "Delete comment",
            description: "Permanently delete a comment (author or administrator; requires browser approval).",
            domain: McpDomain::Comments,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: comment_delete_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_delete(ctx, args)),
        },
        ToolSpec {
            name: "comments_set_like",
            title: "Like or unlike comment",
            description: "Set the signed-in user's like state on an authorized comment.",
            domain: McpDomain::Comments,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: comment_like_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_set_like(ctx, args)),
        },
        ToolSpec {
            name: "comments_set_pin",
            title: "Pin or unpin comment",
            description: "Pin or unpin a comment on an authorized parent record.",
            domain: McpDomain::Comments,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: comment_pin_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_set_pin(ctx, args)),
        },
        ToolSpec {
            name: "activity_list",
            title: "List record activity",
            description: "List minimized audit activity history for an authorized task, note, committee, KPI, or person.",
            domain: McpDomain::Comments,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: activity_list_in,
            output_schema: activity_list_out,
            handler: |ctx, args| Box::pin(handle_activity_list(ctx, args)),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    entity_type: String,
    entity_id: Uuid,
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddArgs {
    request_id: String,
    entity_type: String,
    entity_id: Uuid,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteArgs {
    request_id: String,
    id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LikeArgs {
    request_id: String,
    id: Uuid,
    liked: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PinArgs {
    request_id: String,
    id: Uuid,
    pinned: bool,
}

fn parent_domain(kind: &str) -> Option<McpDomain> {
    match kind {
        "task" => Some(McpDomain::Tasks),
        "person" => Some(McpDomain::People),
        "kpi" => Some(McpDomain::Kpis),
        "note" => Some(McpDomain::Notes),
        "committee" => Some(McpDomain::Committees),
        _ => None,
    }
}

/// Checks parent visibility & comment permission (returns `not_found` for hidden/missing, `forbidden` for subtask-only).
async fn check_comment_parent(ctx: &McpRequestContext, kind: &str, id: Uuid) -> ToolResult<()> {
    let Some(domain) =
        parent_domain(kind).filter(|d| matches!(d, McpDomain::Tasks | McpDomain::People | McpDomain::Kpis))
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx.allows_domain(domain) {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Domain is excluded for this connection.",
        ));
    }

    match kind {
        "task" => {
            let Some(task) = Task::find(id)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            else {
                return Err(ToolError::not_found(&ctx.trace_id));
            };
            if !ctx
                .user
                .can(TaskPolicy::view, &task)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            if !ctx
                .user
                .can(TaskPolicy::comment, &task)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::forbidden(
                    &ctx.trace_id,
                    "Comments are not permitted on this task.",
                ));
            }
        }
        "person" => {
            let Some(person) = Person::find(id)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            else {
                return Err(ToolError::not_found(&ctx.trace_id));
            };
            if !ctx
                .user
                .can(PersonPolicy::view, &person)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            if !ctx
                .user
                .can(PersonPolicy::comment, &person)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::forbidden(
                    &ctx.trace_id,
                    "Comments are not permitted on this person.",
                ));
            }
        }
        "kpi" => {
            let Some(kpi) = Kpi::find(id).await.map_err(|_| ToolError::unavailable(&ctx.trace_id))? else {
                return Err(ToolError::not_found(&ctx.trace_id));
            };
            if !ctx
                .user
                .can(KpiPolicy::view, &kpi)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            if !ctx
                .user
                .can(KpiPolicy::comment, &kpi)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::forbidden(
                    &ctx.trace_id,
                    "Comments are not permitted on this KPI.",
                ));
            }
        }
        _ => return Err(ToolError::not_found(&ctx.trace_id)),
    }
    Ok(())
}

async fn handle_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let entity_type = args.get("entity_type").and_then(Value::as_str).unwrap_or("").to_owned();
    let entity_id = extract_routing_uuid(&args, "entity_id", &ctx.trace_id)?;
    check_comment_parent(&ctx, &entity_type, entity_id).await?;

    let input: ListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let items: Vec<Value> = comments::list(&input.entity_type, input.entity_id, &ctx.user)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|c| {
            json!({
                "id": c.id,
                "author": c.author.map(|a| json!({ "id": a.id, "name": a.name })),
                "body": c.body,
                "created_at": c.created_at,
                "pinned": c.pinned,
                "likes": c.likes,
                "liked": c.liked,
                "can_delete": c.can_delete,
            })
        })
        .collect();

    let filters = json!({ "entity_type": &input.entity_type });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "comments_list",
        Some(input.entity_id),
        None,
        &filters,
        items,
        (input.cursor.as_deref(), limit),
    )?;

    Ok(json!({
        "items": page,
        "next_cursor": next_cursor,
        "max_pinned": comments::max_pinned(),
    }))
}

async fn handle_add(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let entity_type = args.get("entity_type").and_then(Value::as_str).unwrap_or("").to_owned();
    let entity_id = extract_routing_uuid(&args, "entity_id", &ctx.trace_id)?;
    check_comment_parent(&ctx, &entity_type, entity_id).await?;

    let input: AddArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let body = input.body.trim().to_owned();
    if body.is_empty() || body.chars().count() > 1_000 {
        return Err(ToolError::validation(&ctx.trace_id, "body", "invalid_length"));
    }
    let digest = canonical_json_digest(&json!({
        "entity_type": &input.entity_type,
        "entity_id": input.entity_id,
        "body": &body,
    }));

    run_db_write(&ctx, "comments_add", request_id, &digest, None, || async {
        let id = comments::add(&ctx.user, input.entity_type.clone(), input.entity_id, body.clone())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        Ok(json!({ "request_id": request_id, "ok": true, "id": id }))
    })
    .await
}

async fn handle_delete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(comment) = Comment::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    check_comment_parent(&ctx, &comment.entity_type, comment.entity_id).await?;

    if !ctx
        .user
        .can(CommentPolicy::delete, &comment)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Only the comment author or an administrator may delete this comment.",
        ));
    }

    let input: DeleteArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "comments_delete".to_owned(),
            title: "Delete comment".to_owned(),
            summary: format!("Permanently delete comment {}", comment.id),
            effects: vec!["Deletes the comment and its likes permanently.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "comments_delete", request_id, &digest, Some(approval), || async {
        comments::remove(&comment)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        Ok(ack_json(request_id))
    })
    .await
}

async fn handle_set_like(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(comment) = Comment::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    check_comment_parent(&ctx, &comment.entity_type, comment.entity_id).await?;

    let input: LikeArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "liked": input.liked }));

    run_db_write(&ctx, "comments_set_like", request_id, &digest, None, || async {
        if input.liked {
            comments::like(&ctx.user, &comment)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        } else {
            comments::unlike(&ctx.user, &comment)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        }
        Ok(ack_json(request_id))
    })
    .await
}

async fn handle_set_pin(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(comment) = Comment::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    check_comment_parent(&ctx, &comment.entity_type, comment.entity_id).await?;

    let input: PinArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "pinned": input.pinned }));

    run_db_write(&ctx, "comments_set_pin", request_id, &digest, None, || async {
        comments::pin(&comment, input.pinned)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        Ok(ack_json(request_id))
    })
    .await
}

async fn handle_activity_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let entity_type = args.get("entity_type").and_then(Value::as_str).unwrap_or("").to_owned();
    let entity_id = extract_routing_uuid(&args, "entity_id", &ctx.trace_id)?;

    let Some(domain) = parent_domain(&entity_type) else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx.allows_domain(domain) {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Domain is excluded for this connection.",
        ));
    }

    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let activity = match entity_type.as_str() {
        "task" => {
            let Some(task) = Task::find(entity_id)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            else {
                return Err(ToolError::not_found(&ctx.trace_id));
            };
            if !ctx
                .user
                .can(TaskPolicy::view, &task)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            // Deny activity_list on subtask-only parents before querying.
            if task.is_subtask_only_for(viewer) {
                return Err(ToolError::forbidden(
                    &ctx.trace_id,
                    "Activity is not available on subtask-only parent tasks.",
                ));
            }
            let parts = Task::query()
                .filter(Task::parent_id.eq(task.id))
                .get()
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
                .into_iter()
                .map(|subtask| audit::Part {
                    id: subtask.id,
                    name: subtask.title,
                    added_at: subtask.created_at,
                    added_by: subtask.created_by,
                })
                .collect();
            audit::history(task.id, task.created_at, "subtask", parts)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        }
        "note" => {
            let Some(note) = Note::find(entity_id)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            else {
                return Err(ToolError::not_found(&ctx.trace_id));
            };
            if !ctx
                .user
                .can(NotePolicy::view, &note)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            audit::history(note.id, note.created_at, "", Vec::new())
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        }
        "committee" => {
            let Some(committee) = Committee::find(entity_id)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            else {
                return Err(ToolError::not_found(&ctx.trace_id));
            };
            if !ctx
                .user
                .can(CommitteePolicy::view, &committee)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            audit::history(committee.id, committee.created_at, "", Vec::new())
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        }
        "kpi" => {
            let Some(kpi) = Kpi::find(entity_id)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            else {
                return Err(ToolError::not_found(&ctx.trace_id));
            };
            if !ctx
                .user
                .can(KpiPolicy::view, &kpi)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            audit::history(kpi.id, kpi.created_at, "", Vec::new())
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        }
        "person" => {
            let Some(person) = Person::find(entity_id)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            else {
                return Err(ToolError::not_found(&ctx.trace_id));
            };
            if !ctx
                .user
                .can(PersonPolicy::view, &person)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            audit::history(person.id, person.created_at, "", Vec::new())
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        }
        _ => return Err(ToolError::not_found(&ctx.trace_id)),
    };

    let input: ListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let items: Vec<Value> = activity
        .into_iter()
        .map(|a| json!({ "action": a.action, "actor": a.actor, "at": a.at }))
        .collect();

    let filters = json!({ "entity_type": &input.entity_type });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "activity_list",
        Some(input.entity_id),
        None,
        &filters,
        items,
        (input.cursor.as_deref(), limit),
    )?;

    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

fn comments_list_in() -> rmcp::model::JsonObject {
    let mut props = page_props();
    props.push(("entity_type", enum_s(&["task", "person", "kpi"])));
    props.push(("entity_id", uuid_s()));
    object_schema(props, &["entity_type", "entity_id"])
}

fn comments_list_out() -> rmcp::model::JsonObject {
    let comment = nested_object(
        vec![
            ("id", uuid_s()),
            ("author", nullable(choice_s())),
            ("body", str_s(None, None)),
            ("created_at", time_s()),
            ("pinned", bool_s()),
            ("likes", int_s(Some(0), None)),
            ("liked", bool_s()),
            ("can_delete", bool_s()),
        ],
        &[
            "id",
            "author",
            "body",
            "created_at",
            "pinned",
            "likes",
            "liked",
            "can_delete",
        ],
    );
    object_schema(
        vec![
            ("items", array_s(comment, None, None)),
            ("next_cursor", nullable(str_s(None, None))),
            ("max_pinned", int_s(Some(0), None)),
        ],
        &["items", "next_cursor", "max_pinned"],
    )
}

fn comments_add_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("entity_type", enum_s(&["task", "person", "kpi"])),
            ("entity_id", uuid_s()),
            ("body", str_s(Some(1), Some(1000))),
        ],
        &["request_id", "entity_type", "entity_id", "body"],
    )
}

fn comments_add_out() -> rmcp::model::JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("ok", json!({ "const": true })),
            ("id", uuid_s()),
        ],
        &["request_id", "ok", "id"],
    )
}

fn comment_delete_in() -> rmcp::model::JsonObject {
    object_schema(vec![("request_id", uuid_s()), ("id", uuid_s())], &["request_id", "id"])
}

fn comment_like_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("id", uuid_s()), ("liked", bool_s())],
        &["request_id", "id", "liked"],
    )
}

fn comment_pin_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("id", uuid_s()), ("pinned", bool_s())],
        &["request_id", "id", "pinned"],
    )
}

fn activity_list_in() -> rmcp::model::JsonObject {
    let mut props = page_props();
    props.push(("entity_type", enum_s(&["task", "note", "committee", "kpi", "person"])));
    props.push(("entity_id", uuid_s()));
    object_schema(props, &["entity_type", "entity_id"])
}

fn activity_list_out() -> rmcp::model::JsonObject {
    page_of_schema(nested_object(
        vec![
            ("action", str_s(None, None)),
            ("actor", nullable(str_s(None, None))),
            ("at", time_s()),
        ],
        &["action", "actor", "at"],
    ))
}
