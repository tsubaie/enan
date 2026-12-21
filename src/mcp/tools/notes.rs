use laravel::auth::Authorizable;
use laravel::str::{self, Uuid};
use laravel::time::civil::Date;
use laravel::validation::Sometimes;
use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::{committees, notes, people};
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{AffectedVersion, ApprovalReviewPayload, ApprovalSpec};
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{canonical_json_digest, run_db_write};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    ack_schema, batch_schema, bool_s, choice_s, counted_schema, date_s, enum_s, ids_s, int_s, link_s, list_schema,
    nested_object, nullable, object_schema, page_of_schema, page_of_val, page_only_input_schema, page_props,
    patch_object, removed_schema, saved_schema, str_s, tags_s, text_s, time_s, title_s, uuid_s,
};
use crate::mcp::tools::common::{
    ack_json, batch_json, check_detail_cursor, counted_json, decode_strict, ensure_nonempty_patch,
    extract_routing_uuid, normalize_patch_title, normalize_title, parse_request_id, removed_json, saved_json,
    validate_ids, validate_markdown_opt, validate_tags,
};
use crate::models::{
    Committee, CommitteePolicy, Note, NotePolicy, NoteType, PersonKind, PersonPolicy, Task, TaskPolicy,
};
use crate::support::notes::{NoteSort, NoteView};

const NOTE_VIEWS: &[&str] = &[
    "all",
    "this_week",
    "board_meeting",
    "executive_meeting",
    "sector_meeting",
    "one_on_one",
    "personal",
    "other",
    "archived",
    "trash",
];

const NOTE_TYPES: &[&str] = &[
    "board_meeting",
    "executive_meeting",
    "sector_meeting",
    "one_on_one",
    "personal",
    "other",
];

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "notes_list",
            title: "List notes",
            description: "List visible notes and view counts with optional search, type, tag, person, and committee filters.",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: list_in,
            output_schema: || list_schema(note_row_schema(), NOTE_VIEWS),
            handler: |ctx, args| Box::pin(handle_list(ctx, args)),
        },
        ToolSpec {
            name: "notes_get",
            title: "Get note detail",
            description: "Get one visible note with Markdown content, rights, and paginated participants and linked tasks.",
            domain: McpDomain::Notes,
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
            name: "notes_tags",
            title: "List note tags",
            description: "List tags used across visible live notes.",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: page_only_input_schema,
            output_schema: || page_of_schema(str_s(None, None)),
            handler: |ctx, args| Box::pin(handle_tags(ctx, args)),
        },
        ToolSpec {
            name: "notes_attachable_tasks",
            title: "List attachable tasks",
            description: "List visible open unlinked top-level tasks that can be attached to a note.",
            domain: McpDomain::Notes,
            extra_domains: &[McpDomain::Tasks],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: page_only_input_schema,
            output_schema: || page_of_schema(link_s()),
            handler: |ctx, args| Box::pin(handle_attachable_tasks(ctx, args)),
        },
        ToolSpec {
            name: "notes_create",
            title: "Create note",
            description: "Create a Markdown note (defaults note_date to workspace today; preserves Markdown whitespace).",
            domain: McpDomain::Notes,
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
            name: "notes_update",
            title: "Update note",
            description: "Patch one or more fields of a live note. Mentioned participants may patch content only.",
            domain: McpDomain::Notes,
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
            name: "notes_toggle_checklist_item",
            title: "Toggle note checklist item",
            description: "Toggle a zero-based Markdown checklist item on a live note.",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: toggle_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_toggle_checklist(ctx, args)),
        },
        ToolSpec {
            name: "notes_archive",
            title: "Archive note",
            description: "Archive a live note at the expected revision.",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_archive(ctx, args)),
        },
        ToolSpec {
            name: "notes_unarchive",
            title: "Unarchive note",
            description: "Unarchive a live archived note at the expected revision.",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_unarchive(ctx, args)),
        },
        ToolSpec {
            name: "notes_archive_many",
            title: "Archive multiple notes",
            description: "Archive up to 200 editable live notes (requires browser approval).",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: ids_in,
            output_schema: counted_schema,
            handler: |ctx, args| Box::pin(handle_archive_many(ctx, args)),
        },
        ToolSpec {
            name: "notes_tag_many",
            title: "Tag multiple notes",
            description: "Add one tag to up to 200 editable live notes (all or none; requires browser approval).",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: tag_many_in,
            output_schema: counted_schema,
            handler: |ctx, args| Box::pin(handle_tag_many(ctx, args)),
        },
        ToolSpec {
            name: "notes_create_mention_person",
            title: "Create external person for note mention",
            description: "Create an external, non-assignable directory person for inserting an @mention in a note.",
            domain: McpDomain::Notes,
            extra_domains: &[McpDomain::People],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: mention_person_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_create_mention_person(ctx, args)),
        },
        ToolSpec {
            name: "notes_create_task",
            title: "Create task from note",
            description: "Create a new task linked to a live editable note.",
            domain: McpDomain::Notes,
            extra_domains: &[McpDomain::Tasks],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: create_task_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_create_task(ctx, args)),
        },
        ToolSpec {
            name: "notes_attach_task",
            title: "Attach task to note",
            description: "Link an existing editable open unlinked task to a live editable note.",
            domain: McpDomain::Notes,
            extra_domains: &[McpDomain::Tasks],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: note_task_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_attach_task(ctx, args)),
        },
        ToolSpec {
            name: "notes_detach_task",
            title: "Detach task from note",
            description: "Unlink a task from a note (requires edit permission on both).",
            domain: McpDomain::Notes,
            extra_domains: &[McpDomain::Tasks],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: note_task_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_detach_task(ctx, args)),
        },
        ToolSpec {
            name: "notes_delete",
            title: "Move note to trash",
            description: "Soft-delete a note with a fresh server op UUID (requires browser approval).",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: removed_schema,
            handler: |ctx, args| Box::pin(handle_delete(ctx, args)),
        },
        ToolSpec {
            name: "notes_restore",
            title: "Restore note from trash",
            description: "Restore a soft-deleted note using its revision and original deletion op UUID.",
            domain: McpDomain::Notes,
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
            name: "notes_delete_many",
            title: "Move multiple notes to trash",
            description: "Soft-delete up to 200 editable notes under one server op UUID (requires browser approval).",
            domain: McpDomain::Notes,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: ids_in,
            output_schema: batch_schema,
            handler: |ctx, args| Box::pin(handle_delete_many(ctx, args)),
        },
        ToolSpec {
            name: "notes_restore_operation",
            title: "Restore note deletion batch",
            description: "Restore editable notes trashed under one op UUID (requires browser approval).",
            domain: McpDomain::Notes,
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

pub fn project_note_row(ctx: &McpRequestContext, row: &notes::NoteRow) -> Value {
    let committee = if ctx.allows_domain(McpDomain::Committees) {
        row.committee.as_ref().map(|c| json!({ "id": c.id, "name": c.name }))
    } else {
        None
    };

    json!({
        "id": row.id,
        "revision": row.revision,
        "title": row.title,
        "note_type": row.note_type,
        "note_date": row.note_date.to_string(),
        "committee": committee,
        "tags": row.tags,
        "archived_at": row.archived_at,
        "open_tasks": if ctx.allows_domain(McpDomain::Tasks) { row.open_tasks } else { 0 },
        "done_tasks": if ctx.allows_domain(McpDomain::Tasks) { row.done_tasks } else { 0 },
    })
}

async fn load_visible_note(ctx: &McpRequestContext, id: Uuid) -> ToolResult<Note> {
    let Some(note) = Note::find(id)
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
    Ok(note)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    cursor: Option<String>,
    limit: Option<i64>,
    #[serde(default)]
    view: NoteView,
    q: Option<String>,
    sort: Option<NoteSort>,
    note_type: Option<NoteType>,
    tag: Option<String>,
    person: Option<Uuid>,
    committee: Option<Uuid>,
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
struct PageArgs {
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    request_id: String,
    title: String,
    content: Option<String>,
    note_type: Option<NoteType>,
    note_date: Option<Date>,
    committee_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotePatch {
    #[serde(default)]
    title: Sometimes<String>,
    #[serde(default)]
    content: Sometimes<Option<String>>,
    #[serde(default)]
    note_type: Sometimes<Option<NoteType>>,
    #[serde(default)]
    note_date: Sometimes<Date>,
    #[serde(default)]
    committee_id: Sometimes<Option<Uuid>>,
    #[serde(default)]
    tags: Sometimes<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    changes: NotePatch,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToggleArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    index: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VersionArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdsArgs {
    request_id: String,
    ids: Vec<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TagManyArgs {
    request_id: String,
    ids: Vec<Uuid>,
    tag: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MentionPersonArgs {
    request_id: String,
    note_id: Uuid,
    full_name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateTaskArgs {
    request_id: String,
    note_id: Uuid,
    title: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteTaskArgs {
    request_id: String,
    note_id: Uuid,
    task_id: Uuid,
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
struct RestoreOpArgs {
    request_id: String,
    op: Uuid,
}

async fn handle_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: ListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let query = notes::NoteQuery {
        view: input.view,
        sort: input.sort,
        search: input.q.clone(),
        note_type: input.note_type,
        tag: input.tag.clone(),
        person: input.person,
        committee: input.committee,
        viewer,
    };

    let counts = notes::counts(&query)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let rows = notes::list_page(&query, 500)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_items();
    let items: Vec<Value> = rows.iter().map(|r| project_note_row(&ctx, r)).collect();

    let filters = json!({
        "view": input.view,
        "q": input.q,
        "sort": input.sort,
        "note_type": input.note_type,
        "tag": input.tag,
        "person": input.person,
        "committee": input.committee,
    });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "notes_list",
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
    let note = load_visible_note(&ctx, id).await?;

    let input: GetArgs = decode_strict(args, &ctx.trace_id)?;
    check_detail_cursor(input.cursor.as_deref(), input.section.as_deref(), &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    if let Some(sec) = input.section.as_deref()
        && !matches!(sec, "participants" | "tasks")
    {
        return Err(ToolError::validation(&ctx.trace_id, "section", "invalid_section"));
    }

    let detail = notes::detail(note, &ctx.user)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let mut obj = project_note_row(&ctx, &detail.row)
        .as_object()
        .cloned()
        .unwrap_or_default();
    obj.insert("content".to_owned(), json!(detail.content));
    obj.insert("deleted_at".to_owned(), json!(detail.deleted_at));
    obj.insert("deleted_op_id".to_owned(), json!(detail.deleted_op_id));
    obj.insert("can_edit".to_owned(), json!(detail.can_edit));
    obj.insert("can_delete".to_owned(), json!(detail.can_delete));

    let participants: Vec<Value> = if ctx.allows_domain(McpDomain::People) {
        detail
            .participants
            .into_iter()
            .map(|p| json!({ "id": p.id, "name": p.name }))
            .collect()
    } else {
        Vec::new()
    };

    let tasks_items: Vec<Value> = if ctx.allows_domain(McpDomain::Tasks) {
        detail
            .tasks
            .into_iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "revision": t.revision,
                    "title": t.title,
                    "status": t.status,
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    match input.section.as_deref() {
        None => {
            if ctx.allows_domain(McpDomain::People) {
                let (p, n) = paginate_slice(
                    &ctx,
                    "notes_get",
                    Some(id),
                    Some("participants"),
                    &json!({}),
                    participants,
                    (None, limit),
                )?;
                obj.insert("participants".to_owned(), json!({ "items": p, "next_cursor": n }));
            }
            if ctx.allows_domain(McpDomain::Tasks) {
                let (p, n) = paginate_slice(
                    &ctx,
                    "notes_get",
                    Some(id),
                    Some("tasks"),
                    &json!({}),
                    tasks_items,
                    (None, limit),
                )?;
                obj.insert("tasks".to_owned(), json!({ "items": p, "next_cursor": n }));
            }
        }
        Some("participants") => {
            let (p, n) = paginate_slice(
                &ctx,
                "notes_get",
                Some(id),
                Some("participants"),
                &json!({}),
                participants,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("participants".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        Some("tasks") => {
            let (p, n) = paginate_slice(
                &ctx,
                "notes_get",
                Some(id),
                Some("tasks"),
                &json!({}),
                tasks_items,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("tasks".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        _ => {}
    }

    Ok(Value::Object(obj))
}

async fn handle_tags(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let items: Vec<Value> = notes::tags(viewer)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|t| json!(t.tag))
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "notes_tags",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_attachable_tasks(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let items: Vec<Value> = notes::tasks::attachable(viewer)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|t| json!({ "id": t.id, "title": t.title }))
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "notes_attachable_tasks",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_create(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(NotePolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Note creation is forbidden."));
    }

    let input: CreateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let title = normalize_title(&input.title, "title", &ctx.trace_id)?;
    let content = validate_markdown_opt(input.content, "content", &ctx.trace_id)?;

    if let Some(committee_id) = input.committee_id {
        if !ctx.allows_domain(McpDomain::Committees) {
            return Err(ToolError::forbidden(&ctx.trace_id, "Committees domain is excluded."));
        }
        let Some(committee) = Committee::find(committee_id)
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
        if !committees::takes_work(Some(&Some(committee_id)), None)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::validation(&ctx.trace_id, "committee_id", "archived"));
        }
    }

    let digest = canonical_json_digest(&json!({
        "title": &title,
        "content": &content,
        "note_type": input.note_type,
        "note_date": input.note_date.map(|d| d.to_string()),
        "committee_id": input.committee_id,
    }));

    let new_note = notes::NewNote {
        title,
        content,
        note_type: input.note_type,
        note_date: input.note_date,
        committee_id: input.committee_id,
    };

    run_db_write(&ctx, "notes_create", request_id, &digest, None, || async {
        let created = notes::create(&ctx.user, new_note)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        Ok(saved_json(request_id, created.id, created.revision))
    })
    .await
}

async fn handle_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, id).await?;

    ensure_nonempty_patch(&args, &ctx.trace_id)?;
    let input: UpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;

    let title = normalize_patch_title(input.changes.title, "title", &ctx.trace_id)?;
    let content = match input.changes.content {
        Sometimes::Present(c) => Sometimes::Present(validate_markdown_opt(c, "content", &ctx.trace_id)?),
        _ => Sometimes::default(),
    };
    let tags = match input.changes.tags {
        Sometimes::Present(t) => Sometimes::Present(validate_tags(&t, 10, &ctx.trace_id)?),
        _ => Sometimes::default(),
    };

    let edit = notes::EditNote {
        revision: input.revision,
        title,
        content,
        note_type: input.changes.note_type,
        note_date: input.changes.note_date,
        committee_id: input.changes.committee_id,
        tags,
    };

    let authorized = if edit.content_only() {
        ctx.user.can(NotePolicy::update_content, &note).await
    } else {
        ctx.user.can(NotePolicy::update, &note).await
    }
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    if !authorized {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot edit these note fields.",
        ));
    }

    if notes::over_tagged(&note, &edit) {
        return Err(ToolError::validation(&ctx.trace_id, "tags", "tag_limit"));
    }

    if let Some(Some(committee_id)) = edit.committee_id.present() {
        if !ctx.allows_domain(McpDomain::Committees) {
            return Err(ToolError::forbidden(&ctx.trace_id, "Committees domain is excluded."));
        }
        let Some(committee) = Committee::find(*committee_id)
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
        if !committees::takes_work(Some(&Some(*committee_id)), note.committee_id)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::validation(&ctx.trace_id, "committee_id", "archived"));
        }
    }

    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "title": edit.title.present(),
        "content": edit.content.present(),
        "note_type": edit.note_type.present(),
        "note_date": edit.note_date.present().map(|d| d.to_string()),
        "committee_id": edit.committee_id.present(),
        "tags": edit.tags.present(),
    }));

    run_db_write(&ctx, "notes_update", request_id, &digest, None, || async {
        let ok = notes::update(&ctx.user, &note, edit)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Note revision is stale."));
        }
        let rev = Note::find(note.id)
            .await
            .ok()
            .flatten()
            .map(|n| n.revision)
            .unwrap_or(input.revision);
        Ok(saved_json(request_id, note.id, rev))
    })
    .await
}

async fn handle_toggle_checklist(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, id).await?;
    if !ctx
        .user
        .can(NotePolicy::update_content, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot edit this note's checklist.",
        ));
    }

    let input: ToggleArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "index": input.index,
    }));

    run_db_write(
        &ctx,
        "notes_toggle_checklist_item",
        request_id,
        &digest,
        None,
        || async {
            match notes::toggle_item(&ctx.user, &note, input.index, input.revision)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                Some(true) => Ok(saved_json(request_id, note.id, input.revision + 1)),
                Some(false) => Err(ToolError::conflict(&ctx.trace_id, "Note revision is stale.")),
                None => Err(ToolError::validation(&ctx.trace_id, "index", "not_found")),
            }
        },
    )
    .await
}

async fn handle_archive(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, id).await?;
    if !ctx
        .user
        .can(NotePolicy::update, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot archive this note."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    run_db_write(&ctx, "notes_archive", request_id, &digest, None, || async {
        let ok = notes::archive(&ctx.user, &note, input.revision)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Note revision or state is stale."));
        }
        Ok(saved_json(request_id, note.id, input.revision + 1))
    })
    .await
}

async fn handle_unarchive(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, id).await?;
    if !ctx
        .user
        .can(NotePolicy::update, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot unarchive this note."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    run_db_write(&ctx, "notes_unarchive", request_id, &digest, None, || async {
        let ok = notes::unarchive(&ctx.user, &note, input.revision)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Note revision or state is stale."));
        }
        Ok(saved_json(request_id, note.id, input.revision + 1))
    })
    .await
}

async fn handle_archive_many(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(NotePolicy::update_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Bulk note archiving is forbidden."));
    }

    let input: IdsArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "ids": &input.ids }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "notes_archive_many".to_owned(),
            title: "Archive multiple notes".to_owned(),
            summary: format!("Archive up to {} editable note(s)", input.ids.len()),
            effects: vec!["Archives editable live notes that are not already archived.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "notes_archive_many",
        request_id,
        &digest,
        Some(approval),
        || async {
            let affected = notes::archive_many(&ctx.user, &input.ids)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(counted_json(request_id, affected))
        },
    )
    .await
}

async fn handle_tag_many(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(NotePolicy::update_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Bulk note tagging is forbidden."));
    }

    let input: TagManyArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let tag = input.tag.trim().to_owned();
    if tag.is_empty() || tag.chars().count() > 50 {
        return Err(ToolError::validation(&ctx.trace_id, "tag", "invalid_tag"));
    }
    let digest = canonical_json_digest(&json!({ "ids": &input.ids, "tag": &tag }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "notes_tag_many".to_owned(),
            title: "Tag multiple notes".to_owned(),
            summary: format!("Add tag \"{tag}\" to up to {} editable note(s)", input.ids.len()),
            effects: vec!["Adds the tag to editable notes that do not already have it.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "notes_tag_many", request_id, &digest, Some(approval), || async {
        match notes::tag_many(&ctx.user, &input.ids, &tag)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            notes::Tagging::Done(affected) => Ok(counted_json(request_id, affected)),
            notes::Tagging::Full(_) => Err(ToolError::rule_violation(
                &ctx.trace_id,
                "One or more notes already have the maximum number of tags.",
            )),
        }
    })
    .await
}

async fn handle_create_mention_person(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let note_id = extract_routing_uuid(&args, "note_id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, note_id).await?;
    if !ctx
        .user
        .can(NotePolicy::update, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        || !ctx
            .user
            .can(PersonPolicy::create, ())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Requires both note edit and person create permissions.",
        ));
    }

    let input: MentionPersonArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let full_name = normalize_title(&input.full_name, "full_name", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "note_id": input.note_id, "full_name": &full_name }));

    let new_person = people::NewPerson {
        full_name,
        kind: PersonKind::External,
        is_assignable: false,
        notes: None,
        confirm_duplicate: false,
    };

    run_db_write(
        &ctx,
        "notes_create_mention_person",
        request_id,
        &digest,
        None,
        || async {
            match people::create(&ctx.user, new_person)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                Some(person) => Ok(saved_json(request_id, person.id, person.revision)),
                None => Err(ToolError::duplicate(
                    &ctx.trace_id,
                    "A person with this name already exists in the directory.",
                )),
            }
        },
    )
    .await
}

async fn handle_create_task(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let note_id = extract_routing_uuid(&args, "note_id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, note_id).await?;
    if !ctx
        .user
        .can(NotePolicy::update, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        || !ctx
            .user
            .can(TaskPolicy::create, ())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot create tasks linked to this note.",
        ));
    }

    let input: CreateTaskArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let title = normalize_title(&input.title, "title", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "note_id": input.note_id, "title": &title }));

    run_db_write(&ctx, "notes_create_task", request_id, &digest, None, || async {
        match notes::tasks::add(&ctx.user, &note, title.clone())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Some(task) => Ok(saved_json(request_id, task.id, task.revision)),
            None => Err(ToolError::rule_violation(
                &ctx.trace_id,
                "Cannot create tasks on a trashed note.",
            )),
        }
    })
    .await
}

async fn handle_attach_task(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let note_id = extract_routing_uuid(&args, "note_id", &ctx.trace_id)?;
    let task_id = extract_routing_uuid(&args, "task_id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, note_id).await?;
    let Some(task) = Task::find(task_id)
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
        .can(NotePolicy::update, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        || !ctx
            .user
            .can(TaskPolicy::update, &task)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Both note and task must be editable to attach.",
        ));
    }

    let input: NoteTaskArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "note_id": input.note_id, "task_id": input.task_id }));

    run_db_write(&ctx, "notes_attach_task", request_id, &digest, None, || async {
        let ok = notes::tasks::attach(&ctx.user, &note, &task)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::rule_violation(
                &ctx.trace_id,
                "Task must be open, top-level, and unlinked, and note must be live.",
            ));
        }
        Ok(ack_json(request_id))
    })
    .await
}

async fn handle_detach_task(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let note_id = extract_routing_uuid(&args, "note_id", &ctx.trace_id)?;
    let task_id = extract_routing_uuid(&args, "task_id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, note_id).await?;
    let Some(task) = Task::find(task_id)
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
        .can(NotePolicy::update, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        || !ctx
            .user
            .can(TaskPolicy::update, &task)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Both note and task must be editable to detach.",
        ));
    }

    let input: NoteTaskArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "note_id": input.note_id, "task_id": input.task_id }));

    run_db_write(&ctx, "notes_detach_task", request_id, &digest, None, || async {
        let ok = notes::tasks::detach(&ctx.user, &note, &task)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::rule_violation(
                &ctx.trace_id,
                "Task is not linked to this note.",
            ));
        }
        Ok(ack_json(request_id))
    })
    .await
}

async fn handle_delete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, id).await?;
    if !ctx
        .user
        .can(NotePolicy::delete, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot delete this note."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "note".to_owned(),
            id: note.id,
            revision: note.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "notes_delete".to_owned(),
            title: "Move note to trash".to_owned(),
            summary: format!("Move note \"{}\" to trash", note.title),
            effects: vec!["Moves the note to trash (reversible via restore).".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "notes_delete", request_id, &digest, Some(approval), || async {
        let op = str::uuid7();
        let ok = notes::delete(&ctx.user, &note, input.revision, op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Note revision is stale."));
        }
        Ok(removed_json(request_id, note.id, input.revision + 1, op))
    })
    .await
}

async fn handle_restore(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let note = load_visible_note(&ctx, id).await?;
    if !ctx
        .user
        .can(NotePolicy::restore, &note)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot restore this note."));
    }

    let input: RestoreArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision, "op": input.op }));

    run_db_write(&ctx, "notes_restore", request_id, &digest, None, || async {
        let ok = notes::restore(&ctx.user, &note, input.revision, input.op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Note revision or op is stale."));
        }
        Ok(saved_json(request_id, note.id, input.revision + 1))
    })
    .await
}

async fn handle_delete_many(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(NotePolicy::delete_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Bulk note deletion is forbidden."));
    }

    let input: IdsArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "ids": &input.ids }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "notes_delete_many".to_owned(),
            title: "Move multiple notes to trash".to_owned(),
            summary: format!("Move up to {} editable note(s) to trash", input.ids.len()),
            effects: vec!["Moves only editable live notes to trash.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "notes_delete_many",
        request_id,
        &digest,
        Some(approval),
        || async {
            let op = str::uuid7();
            let affected = notes::delete_many(&ctx.user, op, &input.ids)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(batch_json(request_id, affected, op))
        },
    )
    .await
}

async fn handle_restore_operation(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: RestoreOpArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "op": input.op }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "notes_restore_operation".to_owned(),
            title: "Restore trashed note batch".to_owned(),
            summary: format!("Restore editable notes deleted under operation {}", input.op),
            effects: vec!["Restores only editable notes trashed in this batch.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "notes_restore_operation",
        request_id,
        &digest,
        Some(approval),
        || async {
            let affected = notes::restore_operation(&ctx.user, input.op)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(batch_json(request_id, affected, input.op))
        },
    )
    .await
}

pub fn note_row_schema() -> Value {
    nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("title", str_s(None, None)),
            ("note_type", nullable(enum_s(NOTE_TYPES))),
            ("note_date", date_s()),
            ("committee", nullable(choice_s())),
            ("tags", tags_s(10)),
            ("archived_at", nullable(time_s())),
            ("open_tasks", int_s(Some(0), None)),
            ("done_tasks", int_s(Some(0), None)),
        ],
        &[
            "id",
            "revision",
            "title",
            "note_type",
            "note_date",
            "committee",
            "tags",
            "archived_at",
            "open_tasks",
            "done_tasks",
        ],
    )
}

fn list_in() -> JsonObject {
    let mut props = page_props();
    props.push(("view", enum_s(NOTE_VIEWS)));
    props.push(("q", str_s(None, Some(200))));
    props.push(("sort", enum_s(&["title", "created_at"])));
    props.push(("note_type", enum_s(NOTE_TYPES)));
    props.push(("tag", str_s(None, Some(50))));
    props.push(("person", uuid_s()));
    props.push(("committee", uuid_s()));
    object_schema(props, &[])
}

fn get_in() -> JsonObject {
    let mut props = page_props();
    props.push(("id", uuid_s()));
    props.push(("section", enum_s(&["participants", "tasks"])));
    object_schema(props, &["id"])
}

fn get_out() -> JsonObject {
    let note_task = nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("title", str_s(None, None)),
            (
                "status",
                enum_s(&["inbox", "next_action", "waiting_on", "someday", "completed", "closed"]),
            ),
        ],
        &["id", "revision", "title", "status"],
    );
    object_schema(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("title", str_s(None, None)),
            ("note_type", nullable(enum_s(NOTE_TYPES))),
            ("note_date", date_s()),
            ("committee", nullable(choice_s())),
            ("tags", tags_s(10)),
            ("archived_at", nullable(time_s())),
            ("open_tasks", int_s(Some(0), None)),
            ("done_tasks", int_s(Some(0), None)),
            ("content", nullable(text_s())),
            ("deleted_at", nullable(time_s())),
            ("deleted_op_id", nullable(uuid_s())),
            ("can_edit", bool_s()),
            ("can_delete", bool_s()),
            ("participants", page_of_val(choice_s())),
            ("tasks", page_of_val(note_task)),
        ],
        &["id", "revision", "title", "note_date", "tags", "can_edit", "can_delete"],
    )
}

fn create_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("title", title_s()),
            ("content", nullable(text_s())),
            ("note_type", nullable(enum_s(NOTE_TYPES))),
            ("note_date", date_s()),
            ("committee_id", nullable(uuid_s())),
        ],
        &["request_id", "title"],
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
                    ("title", title_s()),
                    ("content", nullable(text_s())),
                    ("note_type", nullable(enum_s(NOTE_TYPES))),
                    ("note_date", date_s()),
                    ("committee_id", nullable(uuid_s())),
                    ("tags", tags_s(10)),
                ]),
            ),
        ],
        &["request_id", "id", "revision", "changes"],
    )
}

fn toggle_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("index", int_s(Some(0), None)),
        ],
        &["request_id", "id", "revision", "index"],
    )
}

fn version_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
        ],
        &["request_id", "id", "revision"],
    )
}

fn ids_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("ids", ids_s(1, 200))],
        &["request_id", "ids"],
    )
}

fn tag_many_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("ids", ids_s(1, 200)),
            ("tag", str_s(Some(1), Some(50))),
        ],
        &["request_id", "ids", "tag"],
    )
}

fn mention_person_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("note_id", uuid_s()),
            ("full_name", title_s()),
        ],
        &["request_id", "note_id", "full_name"],
    )
}

fn create_task_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("note_id", uuid_s()), ("title", title_s())],
        &["request_id", "note_id", "title"],
    )
}

fn note_task_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("note_id", uuid_s()), ("task_id", uuid_s())],
        &["request_id", "note_id", "task_id"],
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

fn restore_op_in() -> JsonObject {
    object_schema(vec![("request_id", uuid_s()), ("op", uuid_s())], &["request_id", "op"])
}
