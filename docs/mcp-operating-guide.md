# Remote MCP Operating & Deployment Guide

This guide covers enabling, securing, troubleshooting, and rolling back Enan's built-in remote MCP endpoint (`https://<your-enan-host>/mcp`) for Claude.ai, Claude Desktop, and Claude Code.

## 1. Architecture & Preconditions

- Enan serves remote MCP over **Streamable HTTP** (`POST /mcp`) and acts as both OAuth 2.1 Protected Resource and Authorization Server inside the single Rust binary.
- **Default-off:** Remote MCP and OAuth 2.1 issuance are disabled until `MCP_ENABLED=true` **and** a canonical HTTPS `MCP_PUBLIC_ORIGIN` are configured. Invalid configuration fails closed (`404 Not Found`).
- **Workspace setup required:** Enan refuses `/oauth/authorize` (`503 Service Unavailable`) until first-run workspace setup is complete.
- **Public HTTPS on 443:** Hosted connectors (Claude.ai and Claude Desktop) connect from Anthropic infrastructure. The host must have a valid public TLS certificate, no browser anti-bot/WAF challenge, no proxy basic-auth login, and no redirect from `/mcp` to `/mcp/`.

## 2. Reverse Proxy Requirements

Enan runs behind one trusted reverse proxy on loopback (`trust_proxies(["*"])`). The edge proxy **must**:

1. **Strip untrusted client forwarding headers** (`X-Forwarded-For`, `X-Forwarded-Proto`, `X-Forwarded-Host`, `Forwarded`) before setting its own. Never expose the Enan application port directly to the public internet.
2. **Forward headers verbatim** to Enan: `Host`, `Authorization`, `Accept`, `Content-Type`, `Origin`, `MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name`, and preserve `WWW-Authenticate`, `Cache-Control`, and `Allow` response headers intact.
3. **Never redirect `/mcp` → `/mcp/`** or rewrite `/.well-known/oauth-protected-resource*` or `/.well-known/oauth-authorization-server`.
4. **Enforce TLS externally** and keep request/response timeouts generous enough for bounded replies (target < 10 s for discovery/DCR/token exchange, < 30 s for refresh).

### Example Nginx location block

```nginx
location ~ ^/(mcp|\.well-known/oauth-|oauth/) {
    proxy_pass http://127.0.0.1:8080;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $remote_addr;
    proxy_set_header X-Forwarded-Proto https;
    proxy_set_header X-Forwarded-Host $host;
    proxy_set_header Forwarded "";
    access_log off;
    proxy_buffering off;
    client_max_body_size 512k;
}
```

## 3. Configuration Reference

| Variable | Default | Description |
|---|---|---|
| `MCP_ENABLED` | `false` | Master switch for `/mcp` and OAuth 2.1 routes. |
| `MCP_READ_ONLY` | `false` | Emergency read-only fallback: hides and rejects all mutation tools while keeping reads live. |
| `MCP_PUBLIC_ORIGIN` | *(none)* | **Required when enabled.** Canonical HTTPS origin without path or trailing slash (e.g., `https://enan.example`). |
| `MCP_ENABLED_SCOPES` | `enan.read` | Comma-separated enabled resource scopes (`enan.read`, `enan.write`, `enan.delete`, `enan.account`, `enan.admin.read`, `enan.admin.write`). |
| `MCP_CHALLENGE_SCOPES` | *(same as enabled)* | Scopes advertised in anonymous `401 WWW-Authenticate` challenges. |
| `MCP_ALLOW_OFFLINE_ACCESS` | `true` | Allows `offline_access` (rotating refresh tokens). |
| `MCP_ENABLED_DOMAINS` | *(all 11 domains)* | Optional comma-separated domain allowlist (`workspace,tasks,notes,committees,kpis,objectives,people,comments,notifications,account,admin`). |
| `MCP_HOSTED_REDIRECT_URIS` | `https://claude.ai/api/mcp/auth_callback` | Exact hosted OAuth callback URIs allowed during DCR and authorization. |
| `MCP_ALLOW_LOOPBACK_REDIRECTS` | `true` | Permits RFC 8252 ephemeral-port loopback callbacks (`http://127.0.0.1:<port>/callback`, `http://localhost:<port>/callback`) for Claude Code. |
| `MCP_ALLOWED_ORIGINS` | *(empty — rejects present `Origin`)* | Explicit allowlist of browser `Origin` headers allowed on `/mcp`. Absent `Origin` is allowed for non-browser clients. |
| `MCP_ALLOWED_HOSTS` | *(derived from `MCP_PUBLIC_ORIGIN`)* | Additional `Host` headers accepted on `/mcp`. |
| `MCP_MAX_REQUEST_BYTES` | `524288` (512 KiB) | Maximum decoded request body on `/mcp`. |
| `MCP_MAX_RESPONSE_BYTES` | `1048576` (1 MiB) | Maximum serialized successful tool result, including text and structured content. |
| `MCP_ACCESS_TOKEN_TTL_SECONDS` | `900` (15 min) | Access token lifetime. |
| `MCP_REFRESH_TOKEN_TTL_DAYS` | `30` | Absolute refresh token & grant lifetime. |
| `MCP_APPROVAL_TTL_SECONDS` | `600` (10 min) | Browser approval link lifetime for sensitive operations. |
| `MCP_RECEIPT_TTL_HOURS` | `24` | Idempotent write receipt retention. |

## 4. Scope Meanings & Browser Approvals

A grant is strictly a **ceiling**: effective permissions are always `deployment ∩ grant ∩ live user policy ∩ row visibility`.

| Scope | Capability |
|---|---|
| `enan.read` | Baseline read access to workspace records the user can already see in Enan. |
| `enan.write` | Create and update records the user is allowed to edit (tasks, notes, committees, KPIs, readings, people, comments, notifications). |
| `enan.delete` | Trash/delete records (every delete requires explicit browser approval in Enan). |
| `enan.account` | Personal preferences and redacted session timestamps (no email/password/session takeover). |
| `enan.admin.read` | Admin-only read access to overview, users, audit log (redacted), settings, mail/sign-in status (secret-free), backups, jobs, and updater status. |
| `enan.admin.write` | Admin-only writes (objectives, users, settings, backups, job retries, update checks). Every `enan.admin.write` operation requires browser approval; `users_create` executes strictly on the admin's browser POST and flashes the temporary password only in the browser. |
| `offline_access` | Permits rotating refresh tokens. Browser sign-out does **not** revoke offline grants; disconnect from **Account → Connected apps**. |

## 5. Connecting Claude Clients (Automatic DCR)

All three Claude surfaces use **OAuth 2.1 with Automatic Dynamic Client Registration (DCR)** and PKCE S256. Do not paste static tokens or configure a local stdio binary.

1. **Claude.ai (Web):** Settings → Connectors → Add custom connector → enter `https://<your-enan-host>/mcp` → leave OAuth on Automatic registration → sign in to Enan → review scopes & domains → Allow.
2. **Claude Desktop:** Add the same remote HTTPS custom connector URL (`https://<your-enan-host>/mcp`). It uses the hosted callback (`https://claude.ai/api/mcp/auth_callback`) with no desktop subprocess configuration.
3. **Claude Code:** Add the remote HTTP URL natively:
   ```bash
   claude mcp add --transport http enan https://<your-enan-host>/mcp
   ```
   Complete browser sign-in when prompted; Claude Code completes the loopback callback on `http://127.0.0.1:<ephemeral-port>/callback`.

### Expanding permissions later

Tokens are never silently widened. To grant newly enabled scopes or domains, open **Account → Connected apps** in Enan, disconnect the existing connection, and reconnect from Claude.

## 6. Backup & Restore Security Procedure

OAuth grants, authorization codes, refresh tokens, and pending approvals are invalidated automatically inside `actions::backups::restore_database`. When restoring manually outside the UI:

1. Keep `MCP_ENABLED=false` while restoring the database.
2. Run the invalidation command before re-enabling MCP:
   ```bash
   laravel mcp:invalidate-restored
   ```
3. Confirm restored grants are revoked, then set `MCP_ENABLED=true`. Users must reconnect with fresh consent.

Expired tokens, unused DCR registrations, receipts, and approvals are automatically purged daily at `03:45 UTC` by `PurgeMcpState`.

## 7. Troubleshooting

| Symptom | Likely cause & fix |
|---|---|
| `404 Not Found` on `/mcp` or `/.well-known/*` | `MCP_ENABLED` is `false` or `MCP_PUBLIC_ORIGIN` is missing/not canonical HTTPS. |
| `401 Unauthorized` without refresh recovery | Access token expired and refresh token was revoked (e.g., replay detected, user deactivated, or grant disconnected). Disconnect and reconnect in Claude. |
| `403 Forbidden` with `error="insufficient_scope"` | The connected grant lacks the required scope (e.g., read-only grant calling a write tool). Disconnect and reconnect with the needed scope enabled. |
| `403 Forbidden` plain text (`Forbidden host` / `Forbidden origin`) | Proxy `Host` header does not match `MCP_PUBLIC_ORIGIN` (add to `MCP_ALLOWED_HOSTS` or fix `proxy_set_header Host`), or an unlisted browser `Origin` was sent. |
| `invalid_redirect_uri` during DCR or authorize | Callback URI is not in `MCP_HOSTED_REDIRECT_URIS` or violates loopback rules (`http://127.0.0.1:<port>/callback` or `http://localhost:<port>/callback`). |
| `invalid_target` on authorize or token exchange | Client omitted or sent a mismatched RFC 8707 `resource` parameter; must match `https://<your-enan-host>/mcp` exactly. |
| `approval_required` tool error | Expected for destructive, bulk, reorder, overwrite, or admin writes. Open the returned `review_url` while signed in as the same Enan user, approve, and let Claude retry. |
| `in_progress` on backup creation | Wait for the current backup to finish. Retry with the same UUIDv4 and arguments while approval remains valid. |
| `outcome_unknown` after a disconnect or crash | Check the receipt by repeating the same request ID and arguments. If still unknown, check the backup list, job history or updater status and audit trail before authorizing any new operation. Never assume a missing reply means the operation failed. |

## 8. Phased Rollout & Emergency Rollback Drill

### Phased enablement
1. **Read pilot:** `MCP_ENABLED=true`, `MCP_ENABLED_SCOPES=enan.read`, `MCP_READ_ONLY=true`.
2. **Core workflows:** Set `MCP_READ_ONLY=false`, `MCP_ENABLED_SCOPES=enan.read,enan.write`.
3. **Sensitive & admin tools:** Add `enan.delete`, `enan.account`, `enan.admin.read`, `enan.admin.write` independently only after verifying browser approval workflows.

### Emergency rollback drill
1. **Disable writes immediately:** Set `MCP_READ_ONLY=true` and restart/reload workers. All mutations are hidden and rejected while reads and web login continue normally.
2. **Full connector shutdown:** Set `MCP_ENABLED=false` and restart/reload workers. `/mcp` and OAuth endpoints immediately return `404` without affecting browser sessions or web sign-in.
3. **Revoke affected grants:** Have users disconnect individual grants in **Account → Connected apps**. Reserve `laravel mcp:invalidate-restored` for a full connector reset: it revokes every grant and flushes the cache, including pending OAuth requests. It leaves database browser sessions, audit history and domain records intact.

## 9. Staging Sign-off Matrix (`MCP-B07`)

Execute manually against disposable staging data before production rollout:

| Client | Expected Callback | Verification Checklist | Status |
|---|---|---|---|
| Claude.ai | `https://claude.ai/api/mcp/auth_callback` | Login, deny then allow, discover tools, search, create & update task, verify in Enan UI, refresh, revoke. | **Pending staging** |
| Claude Desktop | `https://claude.ai/api/mcp/auth_callback` | Hosted callback, read scoped note, add KPI reading, duplicate refusal, confirm zero hidden data, reconnect. | **Pending staging** |
| Claude Code | `http://127.0.0.1:<port>/callback` | Ephemeral loopback port, discovery, task conflict, read-only `403`, browser approval flow, refresh, disconnect. | **Pending staging** |
