use laravel::auth::Authorizable;
use laravel::str::{self, Uuid};
use laravel::validation::Sometimes;
use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::people;
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{AffectedVersion, ApprovalReviewPayload, ApprovalSpec};
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{canonical_json_digest, run_db_write};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    array_s, batch_schema, bool_s, date_s, empty_input_schema, enum_s, ids_s, int_s, link_s, list_schema,
    nested_object, nullable, object_schema, page_of_schema, page_of_val, page_props, patch_object, removed_schema,
    saved_schema, str_s, tags_s, text_s, time_s, title_s, uuid_s,
};
use crate::mcp::tools::common::{
    MAX_TEXT_CHARS, batch_json, check_detail_cursor, decode_strict, ensure_nonempty_patch, extract_routing_uuid,
    normalize_opt_string, normalize_patch_opt_string, normalize_patch_title, normalize_title, parse_request_id,
    removed_json, saved_json, validate_ids, validate_tags,
};
use crate::models::{Person, PersonKind, PersonPolicy};
use crate::support::people::PersonView;

const PERSON_VIEWS: &[&str] = &["all", "assignable", "internal", "external", "trash"];

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "people_list",
            title: "List people",
            description: "List directory people and view counts with optional search, tag, and organization filters.",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: list_in,
            output_schema: || list_schema(person_row_s(), PERSON_VIEWS),
            handler: |ctx, args| Box::pin(handle_list(ctx, args)),
        },
        ToolSpec {
            name: "people_get",
            title: "Get person detail",
            description: "Get one person's authorized profile, contact fields, rights, and scoped recent notes and tasks.",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: get_in,
            output_schema: get_out,
            handler: |ctx, args| Box::pin(handle_get(ctx, args)),
        },
        ToolSpec {
            name: "people_directory",
            title: "List people directory choices",
            description: "List live people for mention or task/KPI assignment pickers (set assignable_only=true for assignment).",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: directory_in,
            output_schema: directory_out,
            handler: |ctx, args| Box::pin(handle_directory(ctx, args)),
        },
        ToolSpec {
            name: "people_facets",
            title: "Get people facets",
            description: "Get live people tags (with counts) and organizations.",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: empty_input_schema,
            output_schema: facets_out,
            handler: |ctx, args| Box::pin(handle_facets(ctx, args)),
        },
        ToolSpec {
            name: "people_create",
            title: "Create person",
            description: "Create a person in the directory. Refuses duplicate names unless confirm_duplicate=true (requires browser approval).",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: create_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_create(ctx, args)),
        },
        ToolSpec {
            name: "people_update",
            title: "Update person",
            description: "Patch one or more fields of a live person at the expected revision.",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: update_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_update(ctx, args)),
        },
        ToolSpec {
            name: "people_delete",
            title: "Move person to trash",
            description: "Soft-delete a person (requires browser approval).",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: delete_in,
            output_schema: removed_schema,
            handler: |ctx, args| Box::pin(handle_delete(ctx, args)),
        },
        ToolSpec {
            name: "people_restore",
            title: "Restore person from trash",
            description: "Restore a soft-deleted person using its revision and original deletion op UUID.",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: restore_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_restore(ctx, args)),
        },
        ToolSpec {
            name: "people_delete_many",
            title: "Move multiple people to trash",
            description: "Soft-delete up to 200 people under one server op UUID (requires browser approval).",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: delete_many_in,
            output_schema: batch_schema,
            handler: |ctx, args| Box::pin(handle_delete_many(ctx, args)),
        },
        ToolSpec {
            name: "people_restore_operation",
            title: "Restore people deletion batch",
            description: "Restore people trashed under one op UUID (requires browser approval).",
            domain: McpDomain::People,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: restore_op_in,
            output_schema: batch_schema,
            handler: |ctx, args| Box::pin(handle_restore_operation(ctx, args)),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    cursor: Option<String>,
    limit: Option<i64>,
    #[serde(default)]
    view: PersonView,
    q: Option<String>,
    tag: Option<String>,
    organization: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetArgs {
    #[serde(rename = "id")]
    _id: Uuid,
    cursor: Option<String>,
    limit: Option<i64>,
    section: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DirectoryArgs {
    cursor: Option<String>,
    limit: Option<i64>,
    #[serde(default)]
    assignable_only: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    request_id: String,
    full_name: String,
    #[serde(default)]
    kind: PersonKind,
    #[serde(default)]
    is_assignable: bool,
    notes: Option<String>,
    #[serde(default)]
    confirm_duplicate: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PersonPatch {
    #[serde(default)]
    full_name: Sometimes<String>,
    #[serde(default)]
    kind: Sometimes<PersonKind>,
    #[serde(default)]
    is_assignable: Sometimes<bool>,
    #[serde(default)]
    notes: Sometimes<Option<String>>,
    #[serde(default)]
    display_name: Sometimes<Option<String>>,
    #[serde(default)]
    honorific: Sometimes<Option<String>>,
    #[serde(default)]
    organization: Sometimes<Option<String>>,
    #[serde(default)]
    role_title: Sometimes<Option<String>>,
    #[serde(default)]
    email: Sometimes<Option<String>>,
    #[serde(default)]
    phone: Sometimes<Option<String>>,
    #[serde(default)]
    tags: Sometimes<Vec<String>>,
    #[serde(default)]
    color_hue: Sometimes<Option<i64>>,
    #[serde(default)]
    initials: Sometimes<Option<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    changes: PersonPatch,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    op: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteManyArgs {
    request_id: String,
    ids: Vec<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreOpArgs {
    request_id: String,
    op: Uuid,
}

fn project_person_row(ctx: &McpRequestContext, row: &people::PersonRow) -> Value {
    json!({
        "id": row.id,
        "revision": row.revision,
        "full_name": row.full_name,
        "display_name": row.display_name,
        "organization": row.organization,
        "role_title": row.role_title,
        "kind": row.kind,
        "is_assignable": row.is_assignable,
        "tags": row.tags,
        "open_tasks": if ctx.allows_domain(McpDomain::Tasks) { row.open_tasks } else { 0 },
        "late_tasks": if ctx.allows_domain(McpDomain::Tasks) { row.late_tasks } else { 0 },
        "note_count": if ctx.allows_domain(McpDomain::Notes) { row.note_count } else { 0 },
    })
}

async fn handle_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: ListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let query = people::PersonQuery {
        view: input.view,
        search: input.q.clone(),
        tag: input.tag.clone(),
        organization: input.organization.clone(),
        viewer,
    };

    let counts = people::counts(&query)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let rows = people::list(&query)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_items();

    let items: Vec<Value> = rows.iter().map(|r| project_person_row(&ctx, r)).collect();
    let filters = json!({
        "view": input.view,
        "q": input.q,
        "tag": input.tag,
        "organization": input.organization,
    });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "people_list",
        None,
        None,
        &filters,
        items,
        (input.cursor.as_deref(), limit),
    )?;

    Ok(json!({
        "items": page,
        "next_cursor": next_cursor,
        "counts": counts,
    }))
}

async fn handle_get(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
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

    let input: GetArgs = decode_strict(args, &ctx.trace_id)?;
    check_detail_cursor(input.cursor.as_deref(), input.section.as_deref(), &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    if let Some(sec) = input.section.as_deref()
        && !matches!(sec, "recent_notes" | "tasks")
    {
        return Err(ToolError::validation(&ctx.trace_id, "section", "invalid_section"));
    }

    let can_comment = ctx
        .user
        .can(PersonPolicy::comment, &person)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let detail = people::detail(person, &ctx.user, can_comment)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    // Note: account details and grant access flags are intentionally excluded from MCP person responses (§6).
    let mut obj = project_person_row(&ctx, &detail.row)
        .as_object()
        .cloned()
        .unwrap_or_default();
    obj.insert("honorific".to_owned(), json!(detail.row.honorific));
    obj.insert("email".to_owned(), json!(detail.row.email));
    obj.insert("phone".to_owned(), json!(detail.row.phone));
    obj.insert("color_hue".to_owned(), json!(detail.row.color_hue));
    obj.insert("initials".to_owned(), json!(detail.row.initials));
    obj.insert("notes".to_owned(), json!(detail.notes));
    obj.insert("deleted_at".to_owned(), json!(detail.deleted_at));
    obj.insert("deleted_op_id".to_owned(), json!(detail.deleted_op_id));
    obj.insert("can_edit".to_owned(), json!(detail.can_edit));
    obj.insert("can_delete".to_owned(), json!(detail.can_delete));
    obj.insert("can_comment".to_owned(), json!(detail.can_comment));
    obj.insert(
        "completed_tasks".to_owned(),
        json!(if ctx.allows_domain(McpDomain::Tasks) {
            detail.completed_tasks
        } else {
            0
        }),
    );

    let notes_items: Vec<Value> = if ctx.allows_domain(McpDomain::Notes) {
        detail
            .recent_notes
            .into_iter()
            .map(|n| {
                json!({
                    "id": n.id,
                    "title": n.title,
                    "note_date": n.note_date.to_string(),
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    let task_items: Vec<Value> = if ctx.allows_domain(McpDomain::Tasks) {
        detail
            .tasks
            .into_iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "title": t.title,
                    "due_date": t.due_date.map(|d| d.to_string()),
                    "parent": t.parent.map(|p| json!({ "id": p.id, "title": p.title })),
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    match input.section.as_deref() {
        None => {
            if ctx.allows_domain(McpDomain::Notes) {
                let (p, n) = paginate_slice(
                    &ctx,
                    "people_get",
                    Some(id),
                    Some("recent_notes"),
                    &json!({}),
                    notes_items,
                    (None, limit),
                )?;
                obj.insert("recent_notes".to_owned(), json!({ "items": p, "next_cursor": n }));
            }
            if ctx.allows_domain(McpDomain::Tasks) {
                let (p, n) = paginate_slice(
                    &ctx,
                    "people_get",
                    Some(id),
                    Some("tasks"),
                    &json!({}),
                    task_items,
                    (None, limit),
                )?;
                obj.insert("tasks".to_owned(), json!({ "items": p, "next_cursor": n }));
            }
        }
        Some("recent_notes") => {
            let (p, n) = paginate_slice(
                &ctx,
                "people_get",
                Some(id),
                Some("recent_notes"),
                &json!({}),
                notes_items,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("recent_notes".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        Some("tasks") => {
            let (p, n) = paginate_slice(
                &ctx,
                "people_get",
                Some(id),
                Some("tasks"),
                &json!({}),
                task_items,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("tasks".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        _ => {}
    }

    Ok(Value::Object(obj))
}

async fn handle_directory(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: DirectoryArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let rows = if input.assignable_only {
        people::assignable().await
    } else {
        people::directory().await
    }
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let items: Vec<Value> = rows
        .into_iter()
        .map(|p| json!({ "id": p.id, "name": p.name, "full_name": p.full_name }))
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "people_directory",
        None,
        None,
        &json!({ "assignable_only": input.assignable_only }),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_facets(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let tags = people::tags()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let organizations = people::organizations()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    Ok(json!({
        "tags": tags.into_iter().map(|t| json!({ "tag": t.tag, "count": t.count })).collect::<Vec<_>>(),
        "organizations": organizations,
    }))
}

async fn handle_create(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(PersonPolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot create directory people.",
        ));
    }

    let input: CreateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let full_name = normalize_title(&input.full_name, "full_name", &ctx.trace_id)?;
    let notes = normalize_opt_string(input.notes, "notes", MAX_TEXT_CHARS, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "full_name": &full_name,
        "kind": input.kind,
        "is_assignable": input.is_assignable,
        "notes": &notes,
        "confirm_duplicate": input.confirm_duplicate,
    }));

    let approval = if input.confirm_duplicate {
        Some(ApprovalSpec {
            affected_versions: Vec::new(),
            review: ApprovalReviewPayload {
                tool: "people_create".to_owned(),
                title: "Create duplicate person entry".to_owned(),
                summary: format!("Create a second directory record named \"{full_name}\""),
                effects: vec!["Adds another person with an existing name to the directory.".to_owned()],
                browser_executes: false,
                user_create: None,
            },
        })
    } else {
        None
    };

    let new_person = people::NewPerson {
        full_name,
        kind: input.kind,
        is_assignable: input.is_assignable,
        notes,
        confirm_duplicate: input.confirm_duplicate,
    };

    run_db_write(&ctx, "people_create", request_id, &digest, approval, || async {
        match people::create(&ctx.user, new_person)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Some(created) => Ok(saved_json(request_id, created.id, created.revision)),
            None => Err(ToolError::duplicate(
                &ctx.trace_id,
                "A person with this name already exists. Confirm with the user before setting confirm_duplicate=true.",
            )),
        }
    })
    .await
}

async fn handle_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(person) = Person::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(PersonPolicy::update, &person)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot edit directory people."));
    }

    ensure_nonempty_patch(&args, &ctx.trace_id)?;
    let input: UpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;

    let full_name = normalize_patch_title(input.changes.full_name, "full_name", &ctx.trace_id)?;
    let display_name = normalize_patch_opt_string(input.changes.display_name, "display_name", 500, &ctx.trace_id)?;
    let honorific = normalize_patch_opt_string(input.changes.honorific, "honorific", 500, &ctx.trace_id)?;
    let organization = normalize_patch_opt_string(input.changes.organization, "organization", 500, &ctx.trace_id)?;
    let role_title = normalize_patch_opt_string(input.changes.role_title, "role_title", 500, &ctx.trace_id)?;
    let email = normalize_patch_opt_string(input.changes.email, "email", 500, &ctx.trace_id)?;
    if let Some(Some(addr)) = email.present()
        && (!addr.contains('@') || addr.contains(char::is_whitespace))
    {
        return Err(ToolError::validation(&ctx.trace_id, "email", "invalid_email"));
    }
    let phone = normalize_patch_opt_string(input.changes.phone, "phone", 500, &ctx.trace_id)?;
    let notes = normalize_patch_opt_string(input.changes.notes, "notes", MAX_TEXT_CHARS, &ctx.trace_id)?;
    let initials = normalize_patch_opt_string(input.changes.initials, "initials", 2, &ctx.trace_id)?;

    if let Some(Some(hue)) = input.changes.color_hue.present()
        && !(0..=359).contains(hue)
    {
        return Err(ToolError::validation(&ctx.trace_id, "color_hue", "out_of_range"));
    }

    let tags = match input.changes.tags {
        Sometimes::Present(list) => Sometimes::Present(validate_tags(&list, 5, &ctx.trace_id)?),
        _ => Sometimes::default(),
    };

    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "full_name": full_name.present(),
        "display_name": display_name.present(),
        "honorific": honorific.present(),
        "organization": organization.present(),
        "role_title": role_title.present(),
        "kind": input.changes.kind.present(),
        "email": email.present(),
        "phone": phone.present(),
        "notes": notes.present(),
        "tags": tags.present(),
        "is_assignable": input.changes.is_assignable.present(),
        "color_hue": input.changes.color_hue.present(),
        "initials": initials.present(),
    }));

    let edit = people::EditPerson {
        revision: input.revision,
        full_name,
        display_name,
        honorific,
        organization,
        role_title,
        kind: input.changes.kind,
        email,
        phone,
        notes,
        tags,
        is_assignable: input.changes.is_assignable,
        color_hue: input.changes.color_hue,
        initials,
    };

    run_db_write(&ctx, "people_update", request_id, &digest, None, || async {
        let ok = people::update(&ctx.user, &person, edit)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Person revision is stale."));
        }
        let rev = Person::find(person.id)
            .await
            .ok()
            .flatten()
            .map(|p| p.revision)
            .unwrap_or(input.revision);
        Ok(saved_json(request_id, person.id, rev))
    })
    .await
}

async fn handle_delete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(person) = Person::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(PersonPolicy::delete, &person)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot delete directory people.",
        ));
    }

    let input: DeleteArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "person".to_owned(),
            id: person.id,
            revision: person.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "people_delete".to_owned(),
            title: "Move person to trash".to_owned(),
            summary: format!("Move \"{}\" to trash", person.full_name),
            effects: vec!["Moves the directory record to trash (reversible via restore).".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "people_delete", request_id, &digest, Some(approval), || async {
        let op = str::uuid7();
        let ok = people::delete(&ctx.user, &person, input.revision, op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Person revision is stale."));
        }
        Ok(removed_json(request_id, person.id, input.revision + 1, op))
    })
    .await
}

async fn handle_restore(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(person) = Person::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(PersonPolicy::restore, &person)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot restore directory people.",
        ));
    }

    let input: RestoreArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision, "op": input.op }));

    run_db_write(&ctx, "people_restore", request_id, &digest, None, || async {
        let ok = people::restore(&ctx.user, &person, input.revision, input.op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Person revision or op is stale."));
        }
        Ok(saved_json(request_id, person.id, input.revision + 1))
    })
    .await
}

async fn handle_delete_many(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(PersonPolicy::delete_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot bulk-delete directory people.",
        ));
    }

    let input: DeleteManyArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "ids": &input.ids }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "people_delete_many".to_owned(),
            title: "Move multiple people to trash".to_owned(),
            summary: format!("Move up to {} person record(s) to trash", input.ids.len()),
            effects: vec!["Moves selected live people to trash.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "people_delete_many",
        request_id,
        &digest,
        Some(approval),
        || async {
            let op = str::uuid7();
            let affected = people::delete_many(&ctx.user, op, &input.ids)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(batch_json(request_id, affected, op))
        },
    )
    .await
}

async fn handle_restore_operation(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(PersonPolicy::delete_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot restore directory people.",
        ));
    }

    let input: RestoreOpArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "op": input.op }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "people_restore_operation".to_owned(),
            title: "Restore trashed people batch".to_owned(),
            summary: format!("Restore people deleted under operation {}", input.op),
            effects: vec!["Restores trashed people belonging to this deletion batch.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "people_restore_operation",
        request_id,
        &digest,
        Some(approval),
        || async {
            let affected = people::restore_operation(&ctx.user, input.op)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(batch_json(request_id, affected, input.op))
        },
    )
    .await
}

fn kind_s() -> Value {
    enum_s(&["internal", "external"])
}

fn person_row_s() -> Value {
    nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("full_name", str_s(None, None)),
            ("display_name", nullable(str_s(None, None))),
            ("organization", nullable(str_s(None, None))),
            ("role_title", nullable(str_s(None, None))),
            ("kind", kind_s()),
            ("is_assignable", bool_s()),
            ("tags", tags_s(5)),
            ("open_tasks", int_s(Some(0), None)),
            ("late_tasks", int_s(Some(0), None)),
            ("note_count", int_s(Some(0), None)),
        ],
        &[
            "id",
            "revision",
            "full_name",
            "display_name",
            "organization",
            "role_title",
            "kind",
            "is_assignable",
            "tags",
            "open_tasks",
            "late_tasks",
            "note_count",
        ],
    )
}

fn list_in() -> JsonObject {
    let mut props = page_props();
    props.push(("view", enum_s(PERSON_VIEWS)));
    props.push(("q", str_s(None, Some(200))));
    props.push(("tag", str_s(None, Some(50))));
    props.push(("organization", str_s(None, Some(500))));
    object_schema(props, &[])
}

fn get_in() -> JsonObject {
    let mut props = page_props();
    props.push(("id", uuid_s()));
    props.push(("section", enum_s(&["recent_notes", "tasks"])));
    object_schema(props, &["id"])
}

fn get_out() -> JsonObject {
    let recent_note = nested_object(
        vec![("id", uuid_s()), ("title", str_s(None, None)), ("note_date", date_s())],
        &["id", "title", "note_date"],
    );
    let task_item = nested_object(
        vec![
            ("id", uuid_s()),
            ("title", str_s(None, None)),
            ("due_date", nullable(date_s())),
            ("parent", nullable(link_s())),
        ],
        &["id", "title", "due_date", "parent"],
    );
    object_schema(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("full_name", str_s(None, None)),
            ("display_name", nullable(str_s(None, None))),
            ("honorific", nullable(str_s(None, None))),
            ("organization", nullable(str_s(None, None))),
            ("role_title", nullable(str_s(None, None))),
            ("kind", kind_s()),
            ("email", nullable(str_s(None, None))),
            ("phone", nullable(str_s(None, None))),
            ("is_assignable", bool_s()),
            ("tags", tags_s(5)),
            ("color_hue", nullable(int_s(Some(0), Some(359)))),
            ("initials", nullable(str_s(None, Some(2)))),
            ("notes", nullable(text_s())),
            ("open_tasks", int_s(Some(0), None)),
            ("late_tasks", int_s(Some(0), None)),
            ("note_count", int_s(Some(0), None)),
            ("completed_tasks", int_s(Some(0), None)),
            ("deleted_at", nullable(time_s())),
            ("deleted_op_id", nullable(uuid_s())),
            ("can_edit", bool_s()),
            ("can_delete", bool_s()),
            ("can_comment", bool_s()),
            ("recent_notes", page_of_val(recent_note)),
            ("tasks", page_of_val(task_item)),
        ],
        &[
            "id",
            "revision",
            "full_name",
            "kind",
            "is_assignable",
            "can_edit",
            "can_delete",
            "can_comment",
        ],
    )
}

fn directory_in() -> JsonObject {
    let mut props = page_props();
    props.push(("assignable_only", bool_s()));
    object_schema(props, &[])
}

fn directory_out() -> JsonObject {
    page_of_schema(nested_object(
        vec![
            ("id", uuid_s()),
            ("name", str_s(None, None)),
            ("full_name", str_s(None, None)),
        ],
        &["id", "name", "full_name"],
    ))
}

fn facets_out() -> JsonObject {
    object_schema(
        vec![
            (
                "tags",
                array_s(
                    nested_object(
                        vec![("tag", str_s(None, None)), ("count", int_s(Some(0), None))],
                        &["tag", "count"],
                    ),
                    None,
                    None,
                ),
            ),
            ("organizations", array_s(str_s(None, None), None, None)),
        ],
        &["tags", "organizations"],
    )
}

fn create_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("full_name", title_s()),
            ("kind", kind_s()),
            ("is_assignable", bool_s()),
            ("notes", nullable(text_s())),
            ("confirm_duplicate", bool_s()),
        ],
        &["request_id", "full_name"],
    )
}

fn update_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            (
                "changes",
                patch_object(vec![
                    ("full_name", title_s()),
                    ("kind", kind_s()),
                    ("is_assignable", bool_s()),
                    ("notes", nullable(text_s())),
                    ("display_name", nullable(str_s(None, Some(500)))),
                    ("honorific", nullable(str_s(None, Some(500)))),
                    ("organization", nullable(str_s(None, Some(500)))),
                    ("role_title", nullable(str_s(None, Some(500)))),
                    ("email", nullable(str_s(None, Some(500)))),
                    ("phone", nullable(str_s(None, Some(500)))),
                    ("tags", tags_s(5)),
                    ("color_hue", nullable(int_s(Some(0), Some(359)))),
                    ("initials", nullable(str_s(None, Some(2)))),
                ]),
            ),
        ],
        &["request_id", "id", "revision", "changes"],
    )
}

fn delete_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
        ],
        &["request_id", "id", "revision"],
    )
}

fn restore_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("op", uuid_s()),
        ],
        &["request_id", "id", "revision", "op"],
    )
}

fn delete_many_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("ids", ids_s(1, 200))],
        &["request_id", "ids"],
    )
}

fn restore_op_in() -> JsonObject {
    object_schema(vec![("request_id", uuid_s()), ("op", uuid_s())], &["request_id", "op"])
}
