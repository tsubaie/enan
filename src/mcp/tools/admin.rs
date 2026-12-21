use laravel::auth::Authorizable;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::{
    admin, audit, backups, jobs, mail_settings, notifications, settings, sign_in_methods, updater, users,
};
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{
    AffectedVersion, ApprovalReviewPayload, ApprovalSpec, BrowserUserCreatePayload, ensure_approved,
};
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{
    SideEffectOutcome, canonical_json_digest, check_existing_receipt, run_db_write, run_side_effect_write,
};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    ack_schema, array_s, bool_s, choice_s, date_s, empty_input_schema, enum_s, int_s, mutation_only_input_schema,
    nested_object, nullable, object_schema, page_of_schema, page_only_input_schema, page_props, queued_schema,
    saved_schema, str_s, time_s, uuid_s,
};
use crate::mcp::tools::common::{
    ack_json, decode_strict, extract_routing_uuid, parse_request_id, queued_json, saved_json,
};
use crate::models::{
    AccessScope, AuditEntryPolicy, BackupPolicy, FailedJob, JobPolicy, MailSettingsPolicy, Role, SettingPolicy,
    UpdatePolicy, User, UserPolicy,
};
use crate::support::updater::Command;

const SAFE_SETTING_KEYS: &[&str] = &[
    "workspace.name",
    "workspace.default_locale",
    "workspace.timezone",
    "workspace.wallpaper",
    "workspace.arabic_numerals",
    "tasks.default_view",
    "notifications.channels",
];

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "admin_overview",
            title: "Get administration overview",
            description: "Get workspace administration telemetry and health counters (administrator only).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: empty_input_schema,
            output_schema: overview_out,
            handler: |ctx, args| Box::pin(handle_overview(ctx, args)),
        },
        ToolSpec {
            name: "users_list",
            title: "List workspace users",
            description: "List workspace user accounts and linked directory people (administrator only).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: page_only_input_schema,
            output_schema: users_list_out,
            handler: |ctx, args| Box::pin(handle_users_list(ctx, args)),
        },
        ToolSpec {
            name: "users_linkable_people",
            title: "List linkable people for users",
            description: "List live directory people and their current user linkage (administrator only).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: page_only_input_schema,
            output_schema: linkable_people_out,
            handler: |ctx, args| Box::pin(handle_users_linkable_people(ctx, args)),
        },
        ToolSpec {
            name: "users_create",
            title: "Create workspace user",
            description: "Propose a new workspace account. Executes ONLY on authenticated browser approval where the one-time temporary password is shown once; MCP retry returns only the receipt.",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: users_create_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_users_create(ctx, args)),
        },
        ToolSpec {
            name: "users_update",
            title: "Update workspace user",
            description: "Update a user's name, role, access_scope, and active status (preserves last_admin and own_account invariants; requires browser approval).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: users_update_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_users_update(ctx, args)),
        },
        ToolSpec {
            name: "users_link_person",
            title: "Link or unlink user directory person",
            description: "Link a user account to one live unlinked person, or pass null to unlink (requires browser approval).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: users_link_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_users_link_person(ctx, args)),
        },
        ToolSpec {
            name: "audit_list",
            title: "List audit log entries",
            description: "List minimized append-only audit log entries filtered by kind, change, and workspace calendar date range (administrator only).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: audit_list_in,
            output_schema: audit_list_out,
            handler: |ctx, args| Box::pin(handle_audit_list(ctx, args)),
        },
        ToolSpec {
            name: "settings_get",
            title: "Get workspace setting",
            description: "Read one allowlisted workspace setting key (administrator only).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: settings_get_in,
            output_schema: settings_get_out,
            handler: |ctx, args| Box::pin(handle_settings_get(ctx, args)),
        },
        ToolSpec {
            name: "settings_update",
            title: "Update workspace setting",
            description: "Update one allowlisted workspace setting key through the settings registry (requires browser approval).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: settings_update_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_settings_update(ctx, args)),
        },
        ToolSpec {
            name: "notification_channels_list",
            title: "List notification channels",
            description: "List workspace in-app and email notification channel settings per notification kind (administrator only).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: empty_input_schema,
            output_schema: channels_out,
            handler: |ctx, args| Box::pin(handle_notification_channels(ctx, args)),
        },
        ToolSpec {
            name: "mail_status",
            title: "Get outgoing mail status",
            description: "Check whether outgoing mail is configured (source, has_password, can_send; no credentials or SMTP addresses).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: empty_input_schema,
            output_schema: mail_status_out,
            handler: |ctx, args| Box::pin(handle_mail_status(ctx, args)),
        },
        ToolSpec {
            name: "sign_in_status",
            title: "Get sign-in methods status",
            description: "Check enabled sign-in methods and Google sign-in configuration status without exposing secrets.",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: empty_input_schema,
            output_schema: sign_in_status_out,
            handler: |ctx, args| Box::pin(handle_sign_in_status(ctx, args)),
        },
        ToolSpec {
            name: "backups_list",
            title: "List backups",
            description: "List retained database backups (ID, timestamp, bytes) and whether a backup is in progress.",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: page_only_input_schema,
            output_schema: backups_list_out,
            handler: |ctx, args| Box::pin(handle_backups_list(ctx, args)),
        },
        ToolSpec {
            name: "backups_create",
            title: "Create backup",
            description: "Queue a workspace database backup (requires browser approval; returns in_progress if busy).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: mutation_only_input_schema,
            output_schema: queued_schema,
            handler: |ctx, args| Box::pin(handle_backups_create(ctx, args)),
        },
        ToolSpec {
            name: "backups_delete",
            title: "Delete backup",
            description: "Permanently delete a retained backup by ID (requires browser approval).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::MPlusD,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: string_id_mutation_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_backups_delete(ctx, args)),
        },
        ToolSpec {
            name: "jobs_list",
            title: "List background jobs",
            description: "List recent failed and completed background jobs plus queue sizes (no payloads or stack traces).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: page_only_input_schema,
            output_schema: jobs_list_out,
            handler: |ctx, args| Box::pin(handle_jobs_list(ctx, args)),
        },
        ToolSpec {
            name: "jobs_retry",
            title: "Retry failed job",
            description: "Re-queue a failed background job by ID (may trigger external effects such as emails; requires browser approval).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
            admin_only: true,
            input_schema: string_id_mutation_in,
            output_schema: queued_schema,
            handler: |ctx, args| Box::pin(handle_jobs_retry(ctx, args)),
        },
        ToolSpec {
            name: "updates_status",
            title: "Get updater status",
            description: "Read current app release status without exposing paths or image commands.",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: empty_input_schema,
            output_schema: updates_status_out,
            handler: |ctx, args| Box::pin(handle_updates_status(ctx, args)),
        },
        ToolSpec {
            name: "updates_history",
            title: "List updater history",
            description: "List release check and update history events.",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: page_only_input_schema,
            output_schema: updates_history_out,
            handler: |ctx, args| Box::pin(handle_updates_history(ctx, args)),
        },
        ToolSpec {
            name: "updates_check",
            title: "Request update check",
            description: "Ask the updater service to check for new images (check only, never installs; requires browser approval).",
            domain: McpDomain::Admin,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: true,
            admin_only: true,
            input_schema: mutation_only_input_schema,
            output_schema: queued_schema,
            handler: |ctx, args| Box::pin(handle_updates_check(ctx, args)),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageArgs {
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MutationOnlyArgs {
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StringIdMutationArgs {
    request_id: String,
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsersCreateArgs {
    request_id: String,
    name: String,
    email: String,
    role: Role,
    access_scope: AccessScope,
    directory: String,
    person_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsersUpdateArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    name: String,
    role: Role,
    access_scope: AccessScope,
    is_active: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsersLinkArgs {
    request_id: String,
    id: Uuid,
    person_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuditListArgs {
    cursor: Option<String>,
    limit: Option<i64>,
    kind: Option<String>,
    change: Option<String>,
    from: Option<Date>,
    to: Option<Date>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsGetArgs {
    key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsUpdateArgs {
    request_id: String,
    key: String,
    value: Value,
}

async fn handle_overview(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(UserPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let ov = admin::overview()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    Ok(json!({
        "active": ov.members.active,
        "admins": ov.members.admins,
        "open_tasks": ov.stats.open_tasks,
        "overdue_tasks": ov.stats.overdue_tasks,
        "live_notes": ov.stats.live_notes,
        "active_committees": ov.stats.active_committees,
        "live_kpis": ov.stats.live_kpis,
        "objectives": ov.stats.objectives,
        "people": ov.stats.people,
        "failed_jobs": ov.failed_jobs,
        "last_backup": ov.last_backup,
    }))
}

async fn handle_users_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(UserPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let items: Vec<Value> = users::list()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "revision": m.revision,
                "name": m.name,
                "email": m.email,
                "role": m.role,
                "access_scope": m.access_scope,
                "is_active": m.is_active,
                "person": m.person.map(|p| json!({ "id": p.id, "name": p.name })),
            })
        })
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "users_list",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_users_linkable_people(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(UserPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let items: Vec<Value> = users::linkable_people()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|p| {
            json!({
                "id": p.id,
                "full_name": p.full_name,
                "user_id": p.user_id,
            })
        })
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "users_linkable_people",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_users_create(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(UserPolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }

    let input: UsersCreateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(ToolError::validation(&ctx.trace_id, "name", "invalid_length"));
    }
    let email = input.email.trim().to_ascii_lowercase();
    if email.is_empty() || email.len() > 320 || !email.contains('@') || email.contains(char::is_whitespace) {
        return Err(ToolError::validation(&ctx.trace_id, "email", "invalid_email"));
    }
    match input.directory.as_str() {
        "link" => {
            if input.person_id.is_none() {
                return Err(ToolError::validation(&ctx.trace_id, "person_id", "required"));
            }
        }
        "create" | "none" => {
            if input.person_id.is_some() {
                return Err(ToolError::validation(&ctx.trace_id, "person_id", "prohibited"));
            }
        }
        _ => return Err(ToolError::validation(&ctx.trace_id, "directory", "invalid")),
    }

    let digest = canonical_json_digest(&json!({
        "name": &name,
        "email": &email,
        "role": input.role,
        "access_scope": input.access_scope,
        "directory": &input.directory,
        "person_id": input.person_id,
    }));

    // If the browser confirmation POST already executed `users_create` and committed the receipt,
    // return ONLY the receipt (`request_id`, `ok`, `id`, `revision`) — NEVER any password!
    if let Some(receipt) = check_existing_receipt(&ctx, "users_create", request_id, &digest).await? {
        return Ok(receipt);
    }

    let spec = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "users_create".to_owned(),
            title: "Create workspace user account".to_owned(),
            summary: format!("Create account for {name} ({email}) as {:?}", input.role),
            effects: vec![
                "Creates a new workspace account upon your confirmation in this browser.".to_owned(),
                "The one-time temporary password will be shown once here and never sent to Claude.".to_owned(),
            ],
            browser_executes: true,
            user_create: Some(BrowserUserCreatePayload {
                name,
                email,
                role: input.role,
                access_scope: input.access_scope,
                directory: input.directory,
                person_id: input.person_id,
            }),
        },
    };

    // Never executes directly on MCP — always awaits browser POST execution (which writes the receipt).
    let _ = ensure_approved(&ctx, "users_create", request_id, &digest, spec).await?;
    Err(ToolError::conflict(
        &ctx.trace_id,
        "User provisioning must be completed through the browser approval page.",
    ))
}

async fn handle_users_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(UserPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(member) = User::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(UserPolicy::update, &member)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }

    let input: UsersUpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(ToolError::validation(&ctx.trace_id, "name", "invalid_length"));
    }

    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "name": &name,
        "role": input.role,
        "access_scope": input.access_scope,
        "is_active": input.is_active,
    }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "user".to_owned(),
            id: member.id,
            revision: member.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "users_update".to_owned(),
            title: "Update workspace user".to_owned(),
            summary: format!(
                "Update {} ({}) -> role={:?}, scope={:?}, active={}",
                member.name, member.email, input.role, input.access_scope, input.is_active
            ),
            effects: vec!["Deactivating a user immediately ends all sessions and revokes all MCP grants.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "users_update", request_id, &digest, Some(approval), || async {
        match users::update(
            &ctx.user,
            &member,
            input.revision,
            &name,
            input.role,
            input.access_scope,
            input.is_active,
        )
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Ok(()) => Ok(saved_json(request_id, member.id, input.revision + 1)),
            Err(users::Refused::Conflict) => Err(ToolError::conflict(&ctx.trace_id, "User revision is stale.")),
            Err(users::Refused::LastAdmin) => Err(ToolError::validation(&ctx.trace_id, "role", "last_admin")),
            Err(users::Refused::OwnAccount) => Err(ToolError::validation(&ctx.trace_id, "is_active", "own_account")),
            Err(users::Refused::PersonTaken) => Err(ToolError::validation(&ctx.trace_id, "person_id", "person_taken")),
        }
    })
    .await
}

async fn handle_users_link_person(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(member) = User::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(UserPolicy::update, &member)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }

    let input: UsersLinkArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "person_id": input.person_id }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "user".to_owned(),
            id: member.id,
            revision: member.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "users_link_person".to_owned(),
            title: "Change user directory linkage".to_owned(),
            summary: format!(
                "Set linked directory person for {} to {:?}",
                member.name, input.person_id
            ),
            effects: vec!["Changes which assigned tasks, KPIs, and note mentions belong to this user.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "users_link_person",
        request_id,
        &digest,
        Some(approval),
        || async {
            match users::link_person(&ctx.user, &member, input.person_id)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                Ok(()) => Ok(ack_json(request_id)),
                Err(users::Refused::PersonTaken) => {
                    Err(ToolError::validation(&ctx.trace_id, "person_id", "person_taken"))
                }
                Err(_) => Err(ToolError::conflict(&ctx.trace_id, "Could not update linkage.")),
            }
        },
    )
    .await
}

async fn handle_audit_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(AuditEntryPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: AuditListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;

    if let Some(kind) = input.kind.as_deref()
        && !audit::KINDS.iter().any(|(k, _)| *k == kind)
    {
        return Err(ToolError::validation(&ctx.trace_id, "kind", "invalid_kind"));
    }
    if let Some(change) = input.change.as_deref()
        && !audit::CHANGES.iter().any(|(c, _)| *c == change)
    {
        return Err(ToolError::validation(&ctx.trace_id, "change", "invalid_change"));
    }

    let zone = settings::text("workspace.timezone")
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let filter = audit::EntryFilter {
        kind: input.kind.clone(),
        change: input.change.clone(),
        from: input.from,
        to: input.to,
        limit: Some(500),
    };
    let (entries, _) = audit::entries(&filter, &zone)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    // Omit raw details and reasons per §6.
    let items: Vec<Value> = entries
        .into_iter()
        .map(|e| {
            json!({
                "id": e.id,
                "action": e.action,
                "actor": e.actor,
                "at": e.at,
            })
        })
        .collect();
    let filters = json!({
        "kind": input.kind,
        "change": input.change,
        "from": input.from.map(|d| d.to_string()),
        "to": input.to.map(|d| d.to_string()),
    });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "audit_list",
        None,
        None,
        &filters,
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_settings_get(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(SettingPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: SettingsGetArgs = decode_strict(args, &ctx.trace_id)?;
    if !SAFE_SETTING_KEYS.contains(&input.key.as_str()) {
        return Err(ToolError::validation(&ctx.trace_id, "key", "unknown_key"));
    }
    let rows = settings::all()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let value = rows
        .into_iter()
        .find(|row| row.key == input.key)
        .map(|row| row.value)
        .unwrap_or(Value::Null);
    Ok(json!({ "key": input.key, "value": value }))
}

async fn handle_settings_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(SettingPolicy::update, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: SettingsUpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    if !SAFE_SETTING_KEYS.contains(&input.key.as_str()) {
        return Err(ToolError::validation(&ctx.trace_id, "key", "unknown_key"));
    }
    let Some(accepted) = crate::support::settings::accept(&input.key, &input.value) else {
        return Err(ToolError::validation(&ctx.trace_id, "value", "invalid"));
    };
    let digest = canonical_json_digest(&json!({ "key": &input.key, "value": &accepted }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "settings_update".to_owned(),
            title: "Update workspace setting".to_owned(),
            summary: format!("Set {} to {}", input.key, accepted),
            effects: vec!["Applies immediately across the workspace and writes an audit entry.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "settings_update", request_id, &digest, Some(approval), || async {
        match settings::update(&ctx.user, &input.key, &accepted)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Ok(_) => Ok(ack_json(request_id)),
            Err(code) => Err(ToolError::validation(&ctx.trace_id, "value", code)),
        }
    })
    .await
}

async fn handle_notification_channels(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(SettingPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let items: Vec<Value> = notifications::channels()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|(kind, ch)| json!({ "kind": kind, "in_app": ch.in_app, "email": ch.email }))
        .collect();
    Ok(json!({ "items": items }))
}

async fn handle_mail_status(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(MailSettingsPolicy::view, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let status = mail_settings::status()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let can_send = mail_settings::can_send()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    Ok(json!({
        "source": status.source,
        "has_password": status.has_password,
        "can_send": can_send,
    }))
}

async fn handle_sign_in_status(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(SettingPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let methods = sign_in_methods::status()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let google = sign_in_methods::google_status()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    Ok(json!({
        "enabled": methods.enabled,
        "google": {
            "source": google.source,
            "has_secret": google.has_secret,
        },
    }))
}

async fn handle_backups_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(BackupPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let dir = backups::dir().map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let in_progress = backups::in_progress()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let items: Vec<Value> = backups::rows(&dir)
        .into_iter()
        .map(|b| json!({ "id": b.id, "created_at": b.created_at, "bytes": b.bytes }))
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "backups_list",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor, "in_progress": in_progress }))
}

async fn handle_backups_create(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(BackupPolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: MutationOnlyArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({}));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "backups_create".to_owned(),
            title: "Create database backup".to_owned(),
            summary: "Queue a new workspace database backup job".to_owned(),
            effects: vec!["Dispatches the CreateBackup background job onto the workspace queue.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_side_effect_write(ctx, "backups_create", request_id, &digest, approval, |ctx| async move {
        match backups::enqueue(&ctx.user).await {
            Ok(true) => SideEffectOutcome::Committed(queued_json(request_id)),
            Ok(false) => SideEffectOutcome::RefusedBeforeDispatch(ToolError::in_progress(
                &ctx.trace_id,
                "A backup is already queued or running.",
            )),
            Err(_) => SideEffectOutcome::Uncertain,
        }
    })
    .await
}

async fn handle_backups_delete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(BackupPolicy::delete, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: StringIdMutationArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let dir = backups::dir().map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let digest = canonical_json_digest(&json!({ "id": &input.id }));
    if backups::read(&dir, &input.id).is_none() {
        if let Some(result) = check_existing_receipt(&ctx, "backups_delete", request_id, &digest).await? {
            return Ok(result);
        }
        return Err(ToolError::not_found(&ctx.trace_id));
    }

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "backups_delete".to_owned(),
            title: "Delete backup".to_owned(),
            summary: format!("Permanently delete backup {}", input.id),
            effects: vec!["Removes the backup archive from disk permanently.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_side_effect_write(ctx, "backups_delete", request_id, &digest, approval, |ctx| async move {
        match backups::delete(&ctx.user, &dir, &input.id).await {
            Ok(true) => SideEffectOutcome::Committed(ack_json(request_id)),
            Ok(false) => SideEffectOutcome::RefusedBeforeDispatch(ToolError::not_found(&ctx.trace_id)),
            Err(_) => SideEffectOutcome::Uncertain,
        }
    })
    .await
}

async fn handle_jobs_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(JobPolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let counts = jobs::counts()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .unwrap_or(jobs::QueueCounts {
            pending: 0,
            delayed: 0,
            running: 0,
        });
    let items: Vec<Value> = jobs::list()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|j| {
            json!({
                "id": j.id,
                "kind": j.kind,
                "state": j.state,
                "at": j.at,
                "attempts": j.attempts,
            })
        })
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "jobs_list",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({
        "items": page,
        "next_cursor": next_cursor,
        "pending": counts.pending,
        "delayed": counts.delayed,
        "running": counts.running,
    }))
}

async fn handle_jobs_retry(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(JobPolicy::retry, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: StringIdMutationArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let exists = FailedJob::query()
        .filter(FailedJob::job_id.eq(&input.id))
        .exists()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let digest = canonical_json_digest(&json!({ "id": &input.id }));
    if !exists {
        if let Some(result) = check_existing_receipt(&ctx, "jobs_retry", request_id, &digest).await? {
            return Ok(result);
        }
        return Err(ToolError::not_found(&ctx.trace_id));
    }

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "jobs_retry".to_owned(),
            title: "Retry failed background job".to_owned(),
            summary: format!("Re-queue failed job {}", input.id),
            effects: vec![
                "Re-dispatches the failed job with its original payload.".to_owned(),
                "Warning: retrying a job may trigger external side effects such as sending emails or notifications."
                    .to_owned(),
            ],
            browser_executes: false,
            user_create: None,
        },
    };

    run_side_effect_write(ctx, "jobs_retry", request_id, &digest, approval, |ctx| async move {
        match jobs::retry(&ctx.user, &input.id).await {
            Ok(true) => SideEffectOutcome::Committed(queued_json(request_id)),
            Ok(false) => SideEffectOutcome::RefusedBeforeDispatch(ToolError::not_found(&ctx.trace_id)),
            Err(_) => SideEffectOutcome::Uncertain,
        }
    })
    .await
}

async fn handle_updates_status(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(UpdatePolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let status = updater::status();
    Ok(match status {
        Some(s) => json!({
            "state": s.state,
            "step": s.step,
            "running_version": s.running.and_then(|r| r.version),
            "candidate_version": s.candidate.and_then(|c| c.version),
            "last_check_at": s.last_check_at,
        }),
        None => json!({
            "state": null,
            "step": null,
            "running_version": null,
            "candidate_version": null,
            "last_check_at": null,
        }),
    })
}

async fn handle_updates_history(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(UpdatePolicy::view_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let items: Vec<Value> = updater::history()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|ev| {
            json!({
                "at": ev.at,
                "event": ev.event,
                "version": ev.image.and_then(|i| i.version),
                "actor": ev.actor,
            })
        })
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "updates_history",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_updates_check(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(UpdatePolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Administrator required."));
    }
    let input: MutationOnlyArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({}));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "updates_check".to_owned(),
            title: "Check for updates".to_owned(),
            summary: "Ask the updater service to check the release registry for a newer image".to_owned(),
            effects: vec![
                "Contacts the configured container registry to check for updates (does not install).".to_owned(),
            ],
            browser_executes: false,
            user_create: None,
        },
    };

    run_side_effect_write(ctx, "updates_check", request_id, &digest, approval, |ctx| async move {
        match updater::ask(&ctx.user, Command::Check).await {
            Ok(()) => SideEffectOutcome::Committed(queued_json(request_id)),
            Err(_) => SideEffectOutcome::Uncertain,
        }
    })
    .await
}

fn overview_out() -> JsonObject {
    object_schema(
        vec![
            ("active", int_s(Some(0), None)),
            ("admins", int_s(Some(0), None)),
            ("open_tasks", int_s(Some(0), None)),
            ("overdue_tasks", int_s(Some(0), None)),
            ("live_notes", int_s(Some(0), None)),
            ("active_committees", int_s(Some(0), None)),
            ("live_kpis", int_s(Some(0), None)),
            ("objectives", int_s(Some(0), None)),
            ("people", int_s(Some(0), None)),
            ("failed_jobs", int_s(Some(0), None)),
            ("last_backup", nullable(time_s())),
        ],
        &[
            "active",
            "admins",
            "open_tasks",
            "overdue_tasks",
            "live_notes",
            "active_committees",
            "live_kpis",
            "objectives",
            "people",
            "failed_jobs",
            "last_backup",
        ],
    )
}

fn users_list_out() -> JsonObject {
    page_of_schema(nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(None, None)),
            ("email", str_s(None, None)),
            ("role", enum_s(&["admin", "member"])),
            ("access_scope", enum_s(&["own", "all"])),
            ("is_active", bool_s()),
            ("person", nullable(choice_s())),
        ],
        &[
            "id",
            "revision",
            "name",
            "email",
            "role",
            "access_scope",
            "is_active",
            "person",
        ],
    ))
}

fn linkable_people_out() -> JsonObject {
    page_of_schema(nested_object(
        vec![
            ("id", uuid_s()),
            ("full_name", str_s(None, None)),
            ("user_id", nullable(uuid_s())),
        ],
        &["id", "full_name", "user_id"],
    ))
}

fn users_create_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("name", str_s(Some(1), Some(200))),
            ("email", str_s(Some(3), Some(320))),
            ("role", enum_s(&["admin", "member"])),
            ("access_scope", enum_s(&["own", "all"])),
            ("directory", enum_s(&["create", "link", "none"])),
            ("person_id", nullable(uuid_s())),
        ],
        &["request_id", "name", "email", "role", "access_scope", "directory"],
    )
}

fn users_update_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(Some(1), Some(200))),
            ("role", enum_s(&["admin", "member"])),
            ("access_scope", enum_s(&["own", "all"])),
            ("is_active", bool_s()),
        ],
        &[
            "request_id",
            "id",
            "revision",
            "name",
            "role",
            "access_scope",
            "is_active",
        ],
    )
}

fn users_link_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("person_id", nullable(uuid_s())),
        ],
        &["request_id", "id", "person_id"],
    )
}

fn audit_list_in() -> JsonObject {
    let mut props = page_props();
    props.push((
        "kind",
        enum_s(&[
            "sign_in",
            "tasks",
            "notes",
            "people",
            "committees",
            "kpis",
            "users",
            "settings",
            "maintenance",
        ]),
    ));
    props.push(("change", enum_s(&["added", "changed", "removed"])));
    props.push(("from", date_s()));
    props.push(("to", date_s()));
    object_schema(props, &[])
}

fn audit_list_out() -> JsonObject {
    page_of_schema(nested_object(
        vec![
            ("id", uuid_s()),
            ("action", str_s(None, None)),
            ("actor", nullable(str_s(None, None))),
            ("at", time_s()),
        ],
        &["id", "action", "actor", "at"],
    ))
}

fn settings_get_in() -> JsonObject {
    object_schema(vec![("key", enum_s(SAFE_SETTING_KEYS))], &["key"])
}

fn setting_value_s() -> Value {
    json!({
        "oneOf": [
            { "type": "string" },
            { "type": "boolean" },
            { "type": "null" },
            { "type": "object", "additionalProperties": { "type": "object", "properties": { "in_app": { "type": "boolean" }, "email": { "type": "boolean" } }, "required": ["in_app", "email"], "additionalProperties": false } }
        ]
    })
}

fn settings_get_out() -> JsonObject {
    object_schema(
        vec![("key", enum_s(SAFE_SETTING_KEYS)), ("value", setting_value_s())],
        &["key", "value"],
    )
}

fn settings_update_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("key", enum_s(SAFE_SETTING_KEYS)),
            ("value", setting_value_s()),
        ],
        &["request_id", "key", "value"],
    )
}

fn channels_out() -> JsonObject {
    let item = nested_object(
        vec![
            (
                "kind",
                enum_s(&[
                    "task.assigned",
                    "task.due_today",
                    "task.overdue",
                    "task.snooze_ended",
                    "note.mentioned",
                    "comment.mentioned",
                    "kpi.off_target",
                    "kpi.reading_due",
                ]),
            ),
            ("in_app", bool_s()),
            ("email", bool_s()),
        ],
        &["kind", "in_app", "email"],
    );
    object_schema(vec![("items", array_s(item, None, None))], &["items"])
}

fn mail_status_out() -> JsonObject {
    object_schema(
        vec![
            ("source", str_s(None, None)),
            ("has_password", bool_s()),
            ("can_send", bool_s()),
        ],
        &["source", "has_password", "can_send"],
    )
}

fn sign_in_status_out() -> JsonObject {
    object_schema(
        vec![
            ("enabled", array_s(str_s(None, None), None, None)),
            (
                "google",
                nested_object(
                    vec![("source", str_s(None, None)), ("has_secret", bool_s())],
                    &["source", "has_secret"],
                ),
            ),
        ],
        &["enabled", "google"],
    )
}

fn backups_list_out() -> JsonObject {
    let row = nested_object(
        vec![
            ("id", str_s(None, None)),
            ("created_at", time_s()),
            ("bytes", int_s(Some(0), None)),
        ],
        &["id", "created_at", "bytes"],
    );
    object_schema(
        vec![
            ("items", array_s(row, None, None)),
            ("next_cursor", nullable(str_s(None, None))),
            ("in_progress", bool_s()),
        ],
        &["items", "next_cursor", "in_progress"],
    )
}

fn string_id_mutation_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("id", str_s(Some(1), Some(200)))],
        &["request_id", "id"],
    )
}

fn jobs_list_out() -> JsonObject {
    let row = nested_object(
        vec![
            ("id", str_s(None, None)),
            ("kind", str_s(None, None)),
            ("state", str_s(None, None)),
            ("at", time_s()),
            ("attempts", nullable(int_s(Some(0), None))),
        ],
        &["id", "kind", "state", "at", "attempts"],
    );
    object_schema(
        vec![
            ("items", array_s(row, None, None)),
            ("next_cursor", nullable(str_s(None, None))),
            ("pending", int_s(Some(0), None)),
            ("delayed", int_s(Some(0), None)),
            ("running", int_s(Some(0), None)),
        ],
        &["items", "next_cursor", "pending", "delayed", "running"],
    )
}

fn updates_status_out() -> JsonObject {
    object_schema(
        vec![
            ("state", nullable(str_s(None, None))),
            ("step", nullable(str_s(None, None))),
            ("running_version", nullable(str_s(None, None))),
            ("candidate_version", nullable(str_s(None, None))),
            ("last_check_at", nullable(time_s())),
        ],
        &["state", "step", "running_version", "candidate_version", "last_check_at"],
    )
}

fn updates_history_out() -> JsonObject {
    page_of_schema(nested_object(
        vec![
            ("at", time_s()),
            ("event", str_s(None, None)),
            ("version", nullable(str_s(None, None))),
            ("actor", nullable(str_s(None, None))),
        ],
        &["at", "event", "version", "actor"],
    ))
}
