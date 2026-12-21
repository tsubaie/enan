use app::actions::{oauth, settings, users};
use app::config::mcp::{
    ALL_RESOURCE_SCOPES, DEFAULT_HOSTED_CALLBACK, Mcp, McpDomain, SCOPE_ACCOUNT, SCOPE_ADMIN_READ, SCOPE_ADMIN_WRITE,
    SCOPE_DELETE, SCOPE_OFFLINE_ACCESS, SCOPE_READ, SCOPE_WRITE,
};
use app::http::handlers::account_connections;
use app::jobs::PurgeMcpState;
use app::models::{AccessScope, LoginSession, OAuthClient, OAuthGrant, Person, Role, Task, User};
use app::support::settings::{NAME, TIMEZONE};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

pub(crate) const PUBLIC_ORIGIN: &str = "https://enan.example";
pub(crate) const RESOURCE_URI: &str = "https://enan.example/mcp";
pub(crate) const HOST_HEADER: &str = "enan.example";

pub(crate) fn mcp_app_full() -> Application {
    app::testing::configure()
        .with_env("MCP_ENABLED", "true")
        .with_env("MCP_PUBLIC_ORIGIN", PUBLIC_ORIGIN)
        .with_env("MCP_ENABLED_SCOPES", ALL_RESOURCE_SCOPES.join(","))
        .with_env("MCP_CHALLENGE_SCOPES", format!("{SCOPE_READ},{SCOPE_WRITE}"))
        .with_env("MCP_ALLOWED_ORIGINS", "https://claude.ai")
        .with_env("MCP_ALLOWED_HOSTS", "localhost")
        .create()
}

pub(crate) fn mcp_app_read_only() -> Application {
    app::testing::configure()
        .with_env("MCP_ENABLED", "true")
        .with_env("MCP_READ_ONLY", "true")
        .with_env("MCP_PUBLIC_ORIGIN", PUBLIC_ORIGIN)
        .with_env("MCP_ENABLED_SCOPES", ALL_RESOURCE_SCOPES.join(","))
        .with_env("MCP_ALLOWED_HOSTS", "localhost")
        .create()
}

pub(crate) fn mcp_app_restricted_domains() -> Application {
    app::testing::configure()
        .with_env("MCP_ENABLED", "true")
        .with_env("MCP_PUBLIC_ORIGIN", PUBLIC_ORIGIN)
        .with_env("MCP_ENABLED_SCOPES", ALL_RESOURCE_SCOPES.join(","))
        .with_env("MCP_ENABLED_DOMAINS", "workspace,tasks")
        .with_env("MCP_ALLOWED_HOSTS", "localhost")
        .create()
}

pub(crate) fn mcp_app_small_response() -> Application {
    app::testing::configure()
        .with_env("MCP_ENABLED", "true")
        .with_env("MCP_PUBLIC_ORIGIN", PUBLIC_ORIGIN)
        .with_env("MCP_ENABLED_SCOPES", ALL_RESOURCE_SCOPES.join(","))
        .with_env("MCP_MAX_RESPONSE_BYTES", "128")
        .with_env("MCP_ALLOWED_HOSTS", "localhost")
        .create()
}

fn mcp_app_invalid_origin() -> Application {
    app::testing::configure()
        .with_env("MCP_ENABLED", "true")
        .with_env("MCP_PUBLIC_ORIGIN", "http://enan.example")
        .create()
}

pub(crate) fn s256_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

pub(crate) fn rpc_initialize(id: u64, version: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": version,
            "capabilities": {},
            "clientInfo": {"name": "enan-test-client", "version": "1.0.0"},
        },
    })
    .to_string()
}

pub(crate) struct IssuedGrant {
    pub client_id: String,
    pub grant_id: Uuid,
    pub access_token: String,
    pub refresh_token: Option<String>,
}

/// Completes a full DCR + authorize + consent + PKCE token exchange for `user`.
pub(crate) async fn mint_bearer_grant(
    app: &Application,
    user: &User,
    scopes: &[&str],
    domains: &[McpDomain],
) -> laravel::Result<IssuedGrant> {
    let cfg = Mcp::current().validated().expect("MCP enabled in test app");
    let client_resp = oauth::register_client(
        &cfg,
        oauth::ClientRegistrationInput {
            client_name: Some("Claude Test".to_owned()),
            redirect_uris: Some(vec![DEFAULT_HOSTED_CALLBACK.to_owned()]),
            grant_types: Some(vec!["authorization_code".to_owned(), "refresh_token".to_owned()]),
            response_types: Some(vec!["code".to_owned()]),
            token_endpoint_auth_method: Some("none".to_owned()),
            scope: Some(scopes.join(" ")),
        },
    )
    .await?
    .expect("DCR succeeds");

    let client = OAuthClient::query()
        .filter(OAuthClient::client_id.eq(client_resp.client_id.as_str()))
        .first_or_fail()
        .await?;

    let verifier = "test-pkce-verifier-with-sufficient-entropy-0123456789abcdefghijklmnopqrstuvwxyz";
    let challenge = s256_challenge(verifier);
    let requested: Vec<String> = scopes.iter().map(|s| (*s).to_owned()).collect();
    let pending = oauth::store_pending(
        &client,
        DEFAULT_HOSTED_CALLBACK.to_owned(),
        RESOURCE_URI.to_owned(),
        challenge,
        requested.clone(),
        Some("state-mint".to_owned()),
        "binding-mint".to_owned(),
    )
    .await?;

    let (grant, code) = oauth::approve_consent(&cfg, user, &pending, &requested, domains)
        .await?
        .expect("consent approved");

    let token_res = app
        .post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "authorization_code")
                .append_pair("client_id", &client.client_id)
                .append_pair("code", &code)
                .append_pair("redirect_uri", DEFAULT_HOSTED_CALLBACK)
                .append_pair("code_verifier", verifier)
                .append_pair("resource", RESOURCE_URI)
                .finish(),
        )
        .await;
    token_res.assert_ok();

    let body: Value = serde_json::from_str(&token_res.text())?;
    Ok(IssuedGrant {
        client_id: client.client_id,
        grant_id: grant.id,
        access_token: body["access_token"].as_str().unwrap().to_owned(),
        refresh_token: body["refresh_token"].as_str().map(ToOwned::to_owned),
    })
}

pub(crate) async fn mcp_post_raw(app: &Application, token: &str, body: String) -> laravel::testing::TestResponse {
    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-11-25")
        .body(body)
        .await
}

pub(crate) async fn mcp_call_tool(
    app: &Application,
    token: &str,
    tool: &str,
    arguments: Value,
) -> laravel::testing::TestResponse {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": tool,
            "arguments": arguments,
        },
    })
    .to_string();
    mcp_post_raw(app, token, body).await
}

pub(crate) async fn mcp_call_ok(app: &Application, token: &str, tool: &str, arguments: Value) -> Value {
    let resp = mcp_call_tool(app, token, tool, arguments).await;
    resp.assert_ok();
    let json: Value = serde_json::from_str(&resp.text()).expect("JSON-RPC response");
    assert!(
        json.get("error").is_none(),
        "unexpected JSON-RPC error for {tool}: {json}"
    );
    let result = &json["result"];
    assert_ne!(
        result.get("isError").and_then(Value::as_bool),
        Some(true),
        "unexpected tool error for {tool}: {result}"
    );
    result["structuredContent"].clone()
}

pub(crate) async fn mcp_call_err(app: &Application, token: &str, tool: &str, arguments: Value) -> Value {
    let resp = mcp_call_tool(app, token, tool, arguments).await;
    resp.assert_ok();
    let json: Value = serde_json::from_str(&resp.text()).expect("JSON-RPC response");
    assert!(
        json.get("error").is_none(),
        "expected tool error (isError:true), got JSON-RPC error for {tool}: {json}"
    );
    let result = &json["result"];
    assert_eq!(
        result.get("isError").and_then(Value::as_bool),
        Some(true),
        "expected isError:true for {tool}, got: {result}"
    );
    assert!(
        result.get("structuredContent").is_none(),
        "error responses must not populate structuredContent"
    );
    let text = result["content"][0]["text"].as_str().expect("error content text JSON");
    serde_json::from_str(text).expect("error payload JSON")
}

pub(crate) fn approval_path_from_error(err: &Value) -> String {
    let url = err["review_url"].as_str().expect("review_url in approval_required");
    let parsed = Url::parse(url).expect("valid review_url");
    parsed.path().to_owned()
}

pub(crate) async fn decide_approval_in_browser(
    app: &Application,
    user: &User,
    review_url: &str,
    decision: &str,
) -> laravel::testing::TestResponse {
    let parsed = Url::parse(review_url).expect("valid review_url");
    let path = parsed.path().to_owned();
    app.post(&path)
        .from(&path)
        .acting_as(user)
        .form([("decision", decision)])
        .await
}

fn encode_query(pairs: &[(&str, &str)]) -> String {
    let mut ser = form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(k, v);
    }
    ser.finish()
}

pub(crate) fn fresh_req_id() -> String {
    laravel::str::uuid().to_string()
}

// ---------------------------------------------------------------------------
// MCP-S01 / MCP-S02: Real endpoint default-off & stateless per-request isolation
// ---------------------------------------------------------------------------

#[laravel::test]
async fn mcp_s01_normal_app_does_not_expose_mcp(app: Application) -> laravel::Result<()> {
    app.post("/mcp")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(rpc_initialize(1, "2025-11-25"))
        .await
        .assert_not_found();
    app.get("/mcp").await.assert_not_found();
    app.get("/.well-known/oauth-protected-resource/mcp")
        .await
        .assert_not_found();
    app.get("/.well-known/oauth-authorization-server")
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = mcp_app_full)]
async fn mcp_s02_stateless_mcp_interleaves_users_and_loads_workspace_settings(app: Application) -> laravel::Result<()> {
    let alice = create!(User::factory() { name: "Alice" }).await?;
    let bob = create!(User::factory() { name: "Bob" }).await?;

    let _ = settings::update(&alice, NAME, &json!("Riyadh Office")).await?;
    let _ = settings::update(&alice, TIMEZONE, &json!("Asia/Riyadh")).await?;

    let alice_grant = mint_bearer_grant(&app, &alice, &[SCOPE_READ], McpDomain::ALL).await?;
    let bob_grant = mint_bearer_grant(&app, &bob, &[SCOPE_READ], McpDomain::ALL).await?;

    // Initialize interleaved across Alice and Bob; stateless (no Mcp-Session-Id).
    for (id, token) in [(1, &alice_grant.access_token), (2, &bob_grant.access_token)] {
        mcp_post_raw(&app, token, rpc_initialize(id, "2025-11-25"))
            .await
            .assert_ok()
            .assert_header("content-type", "application/json")
            .assert_header_missing("mcp-session-id")
            .assert_json_path("jsonrpc", "2.0")
            .assert_json_path("id", id)
            .assert_json_path("result.protocolVersion", "2025-11-25")
            .assert_json_missing_path("result.capabilities.prompts")
            .assert_json_missing_path("result.capabilities.resources");
    }

    // Interleave account_get & workspace_get to prove per-request actor + workspace settings context.
    let a_acct = mcp_call_ok(&app, &alice_grant.access_token, "account_get", json!({})).await;
    let b_acct = mcp_call_ok(&app, &bob_grant.access_token, "account_get", json!({})).await;
    let a_acct2 = mcp_call_ok(&app, &alice_grant.access_token, "account_get", json!({})).await;
    assert_eq!(a_acct["name"], "Alice");
    assert_eq!(b_acct["name"], "Bob");
    assert_eq!(a_acct2["name"], "Alice");

    let ws = mcp_call_ok(&app, &alice_grant.access_token, "workspace_get", json!({})).await;
    assert_eq!(ws["name"], "Riyadh Office");
    assert_eq!(ws["timezone"], "Asia/Riyadh");
    assert!(ws["today"].as_str().unwrap().len() == 10);

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-I01: Disabled / invalid config / session cookie vs bearer isolation
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_invalid_origin)]
async fn mcp_i01_invalid_non_https_origin_fails_closed(app: Application) -> laravel::Result<()> {
    app.get("/.well-known/oauth-protected-resource/mcp")
        .await
        .assert_not_found();
    app.post("/mcp")
        .header("content-type", "application/json")
        .body(rpc_initialize(1, "2025-11-25"))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = mcp_app_full)]
async fn mcp_i01_session_cookie_alone_gets_401_and_bearer_wins_over_cookie(app: Application) -> laravel::Result<()> {
    let _alice = create!(User::factory() {
        name: "Alice Cookie",
        email: "alice.cookie@office.sa",
        password: "alice-password-123456",
    })
    .await?;
    let bob = create!(User::factory() { name: "Bob Bearer" }).await?;
    let bob_grant = mint_bearer_grant(&app, &bob, &[SCOPE_READ], McpDomain::ALL).await?;

    // Sign Alice in via real browser login so we hold a real browser session cookie.
    let alice_login = app
        .post("/login")
        .from("/login")
        .form([
            ("email", "alice.cookie@office.sa"),
            ("password", "alice-password-123456"),
        ])
        .await;
    alice_login.assert_redirect();

    // Valid browser session cookie alone must still receive HTTP 401 with Bearer challenge (never 200 or redirect).
    let unauth = app
        .post("/mcp")
        .with_cookies_from(&alice_login)
        .header("host", HOST_HEADER)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-11-25")
        .body(rpc_initialize(1, "2025-11-25"))
        .await;
    unauth.assert_unauthorized();
    let www = unauth.header("www-authenticate").expect("WWW-Authenticate header");
    assert!(www.contains("Bearer"));
    assert!(www.contains("resource_metadata=\"https://enan.example/.well-known/oauth-protected-resource/mcp\""));
    assert!(www.contains("scope=\"enan.read enan.write\""));
    assert_eq!(unauth.header("cache-control"), Some("no-store"));

    // Alice's real session cookie + Bob's bearer resolves strictly to Bob.
    let resp = app
        .post("/mcp")
        .with_cookies_from(&alice_login)
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", bob_grant.access_token))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-11-25")
        .body(
            json!({
                "jsonrpc": "2.0",
                "id": 9,
                "method": "tools/call",
                "params": {"name": "account_get", "arguments": {}}
            })
            .to_string(),
        )
        .await;
    resp.assert_ok();
    let payload: Value = serde_json::from_str(&resp.text())?;
    assert_eq!(payload["result"]["structuredContent"]["name"], "Bob Bearer");

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-I02: Discovery, DCR, hosted & loopback callbacks, login continuation,
//          consent subset, denial+state, S256, RFC 8707, refresh, revoke, negatives
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_i02_full_oauth_discovery_dcr_browser_consent_pkce_refresh_revoke_and_negatives(
    app: Application,
) -> laravel::Result<()> {
    // Workspace setup incomplete (no users yet) -> /oauth/authorize refuses with 503.
    app.get("/oauth/authorize?client_id=missing")
        .header("host", HOST_HEADER)
        .await
        .assert_status(503);

    let member = create!(User::factory() {
        name: "Nadia Member",
        email: "nadia@office.sa",
        password: "correct-horse-battery-staple",
    })
    .await?;

    // 1. Both well-known protected resource paths return identical canonical JSON.
    let pr_mcp = app
        .get("/.well-known/oauth-protected-resource/mcp")
        .header("host", HOST_HEADER)
        .await;
    pr_mcp.assert_ok();
    let pr_root = app
        .get("/.well-known/oauth-protected-resource")
        .header("host", HOST_HEADER)
        .await;
    pr_root.assert_ok();
    assert_eq!(pr_mcp.text(), pr_root.text());
    let pr_json: Value = serde_json::from_str(&pr_mcp.text())?;
    assert_eq!(pr_json["resource"], RESOURCE_URI);
    assert_eq!(pr_json["authorization_servers"], json!([PUBLIC_ORIGIN]));
    assert_eq!(pr_json["bearer_methods_supported"], json!(["header"]));

    // 2. Authorization server metadata.
    let as_meta = app
        .get("/.well-known/oauth-authorization-server")
        .header("host", HOST_HEADER)
        .await;
    as_meta.assert_ok();
    let as_json: Value = serde_json::from_str(&as_meta.text())?;
    assert_eq!(as_json["issuer"], PUBLIC_ORIGIN);
    assert_eq!(
        as_json["authorization_endpoint"],
        "https://enan.example/oauth/authorize"
    );
    assert_eq!(as_json["token_endpoint"], "https://enan.example/oauth/token");
    assert_eq!(as_json["registration_endpoint"], "https://enan.example/oauth/register");
    assert_eq!(as_json["revocation_endpoint"], "https://enan.example/oauth/revoke");
    assert_eq!(as_json["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(as_json["token_endpoint_auth_methods_supported"], json!(["none"]));

    // 3. DCR: Hosted client registration succeeds.
    let hosted_reg = app
        .post("/oauth/register")
        .header("host", HOST_HEADER)
        .header("content-type", "application/json")
        .body(
            json!({
                "client_name": "Claude Web",
                "redirect_uris": [DEFAULT_HOSTED_CALLBACK],
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none"
            })
            .to_string(),
        )
        .await;
    hosted_reg.assert_created();
    let hosted_client_id = serde_json::from_str::<Value>(&hosted_reg.text())?["client_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // 4. DCR: Native loopback client registration succeeds; mixed hosted+loopback or wildcard rejected.
    let native_reg = app
        .post("/oauth/register")
        .header("host", HOST_HEADER)
        .header("content-type", "application/json")
        .body(
            json!({
                "client_name": "Claude Code",
                "redirect_uris": ["http://127.0.0.1:43111/callback", "http://localhost:43112/callback"],
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none"
            })
            .to_string(),
        )
        .await;
    native_reg.assert_created();
    let native_client_id = serde_json::from_str::<Value>(&native_reg.text())?["client_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Negative DCR: mixing hosted and native callbacks is refused.
    app.post("/oauth/register")
        .header("host", HOST_HEADER)
        .header("content-type", "application/json")
        .body(
            json!({
                "client_name": "Mixed Bad",
                "redirect_uris": [DEFAULT_HOSTED_CALLBACK, "http://127.0.0.1:9999/callback"],
                "token_endpoint_auth_method": "none"
            })
            .to_string(),
        )
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_redirect_uri");

    // Negative DCR: wildcard / untrusted redirect is refused.
    app.post("/oauth/register")
        .header("host", HOST_HEADER)
        .header("content-type", "application/json")
        .body(
            json!({
                "client_name": "Evil",
                "redirect_uris": ["https://evil.example/cb"],
                "token_endpoint_auth_method": "none"
            })
            .to_string(),
        )
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_redirect_uri");

    // 5. Negative authorize: untrusted redirect rejected locally (no redirect); wrong resource -> invalid_target.
    app.get(format!(
        "/oauth/authorize?client_id={hosted_client_id}&redirect_uri=https://evil.example/cb&response_type=code&code_challenge={}&code_challenge_method=S256&resource={RESOURCE_URI}",
        s256_challenge("verifier-1-0123456789012345678901234567890123456789012345")
    ))
    .header("host", HOST_HEADER)
    .await
    .assert_bad_request();

    let bad_resource = app
        .get(format!(
            "/oauth/authorize?{}",
            encode_query(&[
                ("client_id", &hosted_client_id),
                ("redirect_uri", DEFAULT_HOSTED_CALLBACK),
                ("response_type", "code"),
                (
                    "code_challenge",
                    &s256_challenge("verifier-1-0123456789012345678901234567890123456789012345"),
                ),
                ("code_challenge_method", "S256"),
                ("resource", "https://other.example/mcp"),
                ("state", "st-bad-res"),
            ]),
        ))
        .header("host", HOST_HEADER)
        .await;
    bad_resource.assert_redirect();
    let bad_res_loc = bad_resource.header("location").unwrap();
    assert!(bad_res_loc.contains("error=invalid_target"));
    assert!(bad_res_loc.contains("state=st-bad-res"));

    // 6. Browser login continuation + consent security headers + denial preserving state.
    let verifier_deny = "deny-verifier-0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let auth_start = app
        .get(format!(
            "/oauth/authorize?{}",
            encode_query(&[
                ("client_id", &hosted_client_id),
                ("redirect_uri", DEFAULT_HOSTED_CALLBACK),
                ("response_type", "code"),
                ("code_challenge", &s256_challenge(verifier_deny)),
                ("code_challenge_method", "S256"),
                ("resource", RESOURCE_URI),
                ("scope", "enan.read enan.write"),
                ("state", "state-deny-1"),
            ]),
        ))
        .header("host", HOST_HEADER)
        .await;
    auth_start.assert_redirect();
    let consent_raw = auth_start.header("location").unwrap();
    let consent_path = Url::parse(consent_raw)
        .map(|u| u.path().to_owned())
        .unwrap_or_else(|_| consent_raw.to_owned());
    assert!(consent_path.starts_with("/oauth/consent/"));

    // Accessing consent while unauthenticated redirects to /login (carrying session cookie).
    let login_redirect = app.get(&consent_path).with_cookies_from(&auth_start).await;
    login_redirect.assert_redirect();
    assert!(login_redirect.header("location").unwrap().contains("/login"));

    // Sign in with password; Laravel regenerates session while preserving session data (`oauth.consent_binding`).
    let signed_in = app
        .post("/login")
        .with_cookies_from(&login_redirect)
        .from("/login")
        .form([
            ("email", "nadia@office.sa"),
            ("password", "correct-horse-battery-staple"),
        ])
        .await;
    signed_in.assert_redirect();

    // Now the consent page renders with security headers.
    let consent_page = app.get(&consent_path).with_cookies_from(&signed_in).await;
    consent_page.assert_ok();
    assert_eq!(consent_page.header("cache-control"), Some("no-store"));
    assert_eq!(consent_page.header("x-frame-options"), Some("DENY"));
    assert_eq!(
        consent_page.header("content-security-policy"),
        Some("frame-ancestors 'none'")
    );

    // Deny preserves exact `state`.
    let denied = app
        .post(&consent_path)
        .with_cookies_from(&consent_page)
        .from(&consent_path)
        .form([("decision", "deny")])
        .await;
    denied.assert_redirect();
    let deny_loc = denied.header("location").unwrap();
    assert!(deny_loc.starts_with(DEFAULT_HOSTED_CALLBACK));
    assert!(deny_loc.contains("error=access_denied"));
    assert!(deny_loc.contains("state=state-deny-1"));

    // 7. Native loopback client with ephemeral port (different from registered port) + consent subset
    //    (non-admin requesting enan.admin.read gets it stripped!).
    let ephemeral_cb = "http://127.0.0.1:58888/callback";
    let verifier_ok = "ok-verifier-0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let authorize_url = format!(
        "/oauth/authorize?{}",
        encode_query(&[
            ("client_id", &native_client_id),
            ("redirect_uri", ephemeral_cb),
            ("response_type", "code"),
            ("code_challenge", &s256_challenge(verifier_ok)),
            ("code_challenge_method", "S256"),
            ("resource", RESOURCE_URI),
            ("scope", "enan.read enan.write enan.admin.read offline_access"),
            ("state", "st-loopback"),
        ]),
    );
    let empty = app
        .get(&authorize_url)
        .with_cookies_from(&signed_in)
        .header("host", HOST_HEADER)
        .await;
    let empty_path = empty.header("location").unwrap();
    let refused = app
        .post(empty_path)
        .with_cookies_from(&empty)
        .json(json!({"decision":"approve", "scopes":["enan.read"], "domains":[]}))
        .await;
    refused.assert_redirect();
    assert!(refused.header("location").unwrap().contains("error=access_denied"));
    app.post(empty_path)
        .with_cookies_from(&empty)
        .json(json!({"decision":"approve", "scopes":["enan.read"], "domains":["tasks"]}))
        .await
        .assert_status(410);

    let auth_ok = app
        .get(authorize_url)
        .with_cookies_from(&signed_in)
        .header("host", HOST_HEADER)
        .await;
    auth_ok.assert_redirect();
    let consent_ok_raw = auth_ok.header("location").unwrap();
    let consent_ok = Url::parse(consent_ok_raw)
        .map(|u| u.path().to_owned())
        .unwrap_or_else(|_| consent_ok_raw.to_owned());

    // Approve with subset (only enan.read + offline_access; even if admin scope were submitted, non-admin can't get it).
    let approved = app
        .post(&consent_ok)
        .with_cookies_from(&auth_ok)
        .from(&consent_ok)
        .json(json!({
            "decision": "approve",
            "scopes": ["enan.read", "enan.admin.read", "offline_access"],
            "domains": ["workspace", "tasks"]
        }))
        .await;
    approved.assert_redirect();
    let approve_loc = approved.header("location").unwrap();
    let approve_url = Url::parse(approve_loc)?;
    assert_eq!(approve_url.port(), Some(58888));
    let code = approve_url
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned())
        .expect("authorization code");
    let state = approve_url
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned())
        .expect("state");
    assert_eq!(state, "st-loopback");

    // 8. Negative token exchange checks before valid exchange:
    // Wrong redirect port -> rejected.
    app.post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "authorization_code")
                .append_pair("client_id", &native_client_id)
                .append_pair("code", &code)
                .append_pair("redirect_uri", "http://127.0.0.1:43111/callback")
                .append_pair("code_verifier", verifier_ok)
                .append_pair("resource", RESOURCE_URI)
                .finish(),
        )
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");

    // Missing resource -> invalid_target.
    app.post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "authorization_code")
                .append_pair("client_id", &native_client_id)
                .append_pair("code", &code)
                .append_pair("redirect_uri", ephemeral_cb)
                .append_pair("code_verifier", verifier_ok)
                .finish(),
        )
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_target");

    // Wrong PKCE verifier -> invalid_grant.
    app.post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "authorization_code")
                .append_pair("client_id", &native_client_id)
                .append_pair("code", &code)
                .append_pair("redirect_uri", ephemeral_cb)
                .append_pair("code_verifier", "wrong-verifier-0123456789012345678901234567890123456")
                .append_pair("resource", RESOURCE_URI)
                .finish(),
        )
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");

    // Valid token exchange succeeds with actual granted scopes (no enan.write, no enan.admin.read).
    let exchanged = app
        .post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "authorization_code")
                .append_pair("client_id", &native_client_id)
                .append_pair("code", &code)
                .append_pair("redirect_uri", ephemeral_cb)
                .append_pair("code_verifier", verifier_ok)
                .append_pair("resource", RESOURCE_URI)
                .finish(),
        )
        .await;
    exchanged.assert_ok();
    assert_eq!(exchanged.header("cache-control"), Some("no-store"));
    assert_eq!(exchanged.header("pragma"), Some("no-cache"));
    let tokens: Value = serde_json::from_str(&exchanged.text())?;
    assert_eq!(tokens["token_type"], "Bearer");
    assert_eq!(tokens["scope"], "enan.read offline_access");
    let access_1 = tokens["access_token"].as_str().unwrap().to_owned();
    let refresh_1 = tokens["refresh_token"].as_str().unwrap().to_owned();

    // Refresh cannot widen scope.
    app.post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "refresh_token")
                .append_pair("client_id", &native_client_id)
                .append_pair("refresh_token", &refresh_1)
                .append_pair("scope", "enan.read enan.write")
                .finish(),
        )
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_scope");

    // Valid refresh rotates token even when client omits `resource`.
    let refreshed = app
        .post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "refresh_token")
                .append_pair("client_id", &native_client_id)
                .append_pair("refresh_token", &refresh_1)
                .finish(),
        )
        .await;
    refreshed.assert_ok();
    let tokens_2: Value = serde_json::from_str(&refreshed.text())?;
    let access_2 = tokens_2["access_token"].as_str().unwrap().to_owned();
    assert_ne!(access_1, access_2);

    // RFC 7009 revocation succeeds with 200 for both unknown and real tokens, and immediately invalidates access.
    app.post("/oauth/revoke")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("client_id", &native_client_id)
                .append_pair("token", "nonexistent-token")
                .finish(),
        )
        .await
        .assert_ok();

    app.post("/oauth/revoke")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("client_id", &native_client_id)
                .append_pair("token", &access_2)
                .finish(),
        )
        .await
        .assert_ok();

    mcp_post_raw(&app, &access_2, rpc_initialize(1, "2025-11-25"))
        .await
        .assert_unauthorized();

    // Ensure `member` is alive and used.
    assert!(member.is_active);
    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-I03: Refresh replay family revocation, Connected apps disconnect,
//          deactivation, role downgrade, person unlink, restore invalidation, purge
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_i03_overlapping_refreshes_invalidate_the_winning_replacement(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let grant = mint_bearer_grant(&app, &user, &[SCOPE_READ, SCOPE_OFFLINE_ACCESS], McpDomain::ALL).await?;
    let refresh = |token: &str| {
        app.post("/oauth/token")
            .header("host", HOST_HEADER)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(encode_query(&[
                ("grant_type", "refresh_token"),
                ("client_id", &grant.client_id),
                ("refresh_token", token),
            ]))
    };
    let original = grant.refresh_token.as_deref().unwrap();
    let (first, second) = laravel::task::join!(async { refresh(original).await }, async { refresh(original).await });
    let (winner, replay) = if first.status().is_success() {
        (first, second)
    } else {
        (second, first)
    };
    winner.assert_ok();
    replay.assert_bad_request().assert_json_path("error", "invalid_grant");
    let issued: Value = serde_json::from_str(&winner.text())?;
    mcp_post_raw(
        &app,
        issued["access_token"].as_str().unwrap(),
        rpc_initialize(1, "2025-11-25"),
    )
    .await
    .assert_unauthorized();
    refresh(issued["refresh_token"].as_str().unwrap())
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");
    Ok(())
}

#[laravel::test(app = mcp_app_full)]
async fn mcp_i03_refresh_replay_disconnect_deactivation_permission_changes_restore_and_purge(
    app: Application,
) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: "Admin" }).await?;
    let person = Person::factory().named("Samira Linked").create().await?;
    let member = create!(User::factory() {
        name: "Samira",
        access_scope: AccessScope::All,
    })
    .await?;
    let _ = users::link_person(&admin, &member, Some(person.id)).await?;
    let admin_task = create!(Task::factory() {
        title: "Admin Visible Task",
        created_by: admin.id,
        owner_id: Some(person.id),
    })
    .await?;

    // 1. Refresh replay revokes the entire token family, including the winner's replacement!
    let g1 = mint_bearer_grant(&app, &member, &[SCOPE_READ, SCOPE_OFFLINE_ACCESS], McpDomain::ALL).await?;
    let r1 = g1.refresh_token.clone().unwrap();

    // First refresh succeeds and produces (access_2, refresh_2).
    let win = app
        .post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "refresh_token")
                .append_pair("client_id", &g1.client_id)
                .append_pair("refresh_token", &r1)
                .finish(),
        )
        .await;
    win.assert_ok();
    let win_json: Value = serde_json::from_str(&win.text())?;
    let access_2 = win_json["access_token"].as_str().unwrap().to_owned();
    let refresh_2 = win_json["refresh_token"].as_str().unwrap().to_owned();

    // Winner works before replay.
    mcp_call_ok(&app, &access_2, "workspace_get", json!({})).await;

    // Replay of spent r1 returns invalid_grant AND revokes the entire family (access_2 and refresh_2).
    app.post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "refresh_token")
                .append_pair("client_id", &g1.client_id)
                .append_pair("refresh_token", &r1)
                .finish(),
        )
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");

    mcp_post_raw(&app, &access_2, rpc_initialize(1, "2025-11-25"))
        .await
        .assert_unauthorized();
    app.post("/oauth/token")
        .header("host", HOST_HEADER)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "refresh_token")
                .append_pair("client_id", &g1.client_id)
                .append_pair("refresh_token", &refresh_2)
                .finish(),
        )
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");

    // 2. Account -> Connected apps listing and browser disconnect immediately revokes bearer.
    let g2 = mint_bearer_grant(&app, &member, &[SCOPE_READ], McpDomain::ALL).await?;
    app.get(route!(account_connections::index)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .component("account/Connections");

    let grant_model = OAuthGrant::find(g2.grant_id).await?.unwrap();
    app.delete(route!(account_connections::destroy, &grant_model)?)
        .from("/account/connections")
        .acting_as(&member)
        .await
        .assert_redirect();

    mcp_post_raw(&app, &g2.access_token, rpc_initialize(1, "2025-11-25"))
        .await
        .assert_unauthorized();

    // 3. Access scope downgrade + person unlink apply on the very next MCP call without reconnect.
    let g3 = mint_bearer_grant(&app, &member, &[SCOPE_READ], McpDomain::ALL).await?;
    let before = mcp_call_ok(&app, &g3.access_token, "tasks_list", json!({"view": "all"})).await;
    assert_eq!(before["items"].as_array().unwrap().len(), 1);

    // Downgrade member from `all` to `own` and unlink person -> can no longer see admin's task.
    let member_fresh = User::find(member.id).await?.unwrap();
    let _ = users::update(
        &admin,
        &member_fresh,
        member_fresh.revision,
        &member_fresh.name,
        Role::Member,
        AccessScope::Own,
        true,
    )
    .await?;
    let _ = users::link_person(&admin, &member_fresh, None).await?;

    let after = mcp_call_ok(&app, &g3.access_token, "tasks_list", json!({"view": "all"})).await;
    assert_eq!(after["items"].as_array().unwrap().len(), 0);
    let err = mcp_call_err(&app, &g3.access_token, "tasks_get", json!({"id": admin_task.id})).await;
    assert_eq!(err["code"], "not_found");

    // 4. User deactivation via `actions::users::update` revokes active MCP grants in the transaction.
    let member_fresh = User::find(member.id).await?.unwrap();
    let _ = users::update(
        &admin,
        &member_fresh,
        member_fresh.revision,
        &member_fresh.name,
        Role::Member,
        AccessScope::Own,
        false,
    )
    .await?;
    mcp_post_raw(&app, &g3.access_token, rpc_initialize(1, "2025-11-25"))
        .await
        .assert_unauthorized();

    // Even if re-enabled later, the revoked grant stays dead (must reconnect).
    let member_fresh = User::find(member.id).await?.unwrap();
    let _ = users::update(
        &admin,
        &member_fresh,
        member_fresh.revision,
        &member_fresh.name,
        Role::Member,
        AccessScope::Own,
        true,
    )
    .await?;
    mcp_post_raw(&app, &g3.access_token, rpc_initialize(1, "2025-11-25"))
        .await
        .assert_unauthorized();

    // 5. Post-restore invalidation kills all active grants across all users.
    let admin_grant = mint_bearer_grant(&app, &admin, &[SCOPE_READ], McpDomain::ALL).await?;
    mcp_call_ok(&app, &admin_grant.access_token, "workspace_get", json!({})).await;
    let browser = LoginSession::factory().of(&admin).create().await?;
    oauth::invalidate_after_restore().await?;
    app.assert_model_exists(&browser).await;
    mcp_post_raw(&app, &admin_grant.access_token, rpc_initialize(1, "2025-11-25"))
        .await
        .assert_unauthorized();

    // 6. Scheduled purge job runs cleanly without failing.
    PurgeMcpState.handle().await?;

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-I07: GET/DELETE 401 vs 405, pre-dispatch 403 insufficient_scope
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_i07_get_delete_401_vs_405_and_pre_dispatch_403_insufficient_scope(
    app: Application,
) -> laravel::Result<()> {
    let member = create!(User::factory() { name: "Scoped User" }).await?;
    let read_grant = mint_bearer_grant(&app, &member, &[SCOPE_READ], McpDomain::ALL).await?;

    // Unauthenticated GET and DELETE get 401 + Bearer challenge.
    app.get("/mcp")
        .header("host", HOST_HEADER)
        .await
        .assert_unauthorized()
        .assert_header("cache-control", "no-store");
    app.delete("/mcp")
        .header("host", HOST_HEADER)
        .await
        .assert_unauthorized();

    // Authenticated GET and DELETE get 405 Method Not Allowed with Allow: POST.
    app.get("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", read_grant.access_token))
        .await
        .assert_status(405)
        .assert_header("allow", "POST");
    app.delete("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", read_grant.access_token))
        .await
        .assert_status(405)
        .assert_header("allow", "POST");

    // Pre-dispatch HTTP 403 insufficient_scope for an explicit out-of-scope write tool call.
    let forbidden = mcp_call_tool(
        &app,
        &read_grant.access_token,
        "tasks_create",
        json!({"request_id": fresh_req_id(), "title": "Not Allowed"}),
    )
    .await;
    forbidden.assert_forbidden();
    let www = forbidden.header("www-authenticate").expect("403 WWW-Authenticate");
    assert!(www.contains("error=\"insufficient_scope\""));
    assert!(www.contains("enan.write"));
    assert!(www.contains("resource_metadata=\"https://enan.example/.well-known/oauth-protected-resource/mcp\""));

    Ok(())
}

// ---------------------------------------------------------------------------
// MCP-B06: Protocol versions (2025-06-18, 2025-11-25, 2026-07-28 server/discover),
//          202 notifications, ping, Origin/Host, media types, body cap, expired token
// ---------------------------------------------------------------------------

#[laravel::test(app = mcp_app_full)]
async fn mcp_b06_transport_profiles_headers_media_types_limits_and_expired_token(
    app: Application,
) -> laravel::Result<()> {
    let member = create!(User::factory() { name: "Proto User" }).await?;
    let grant = mint_bearer_grant(&app, &member, &[SCOPE_READ], McpDomain::ALL).await?;

    // 1. 2025-06-18 and 2025-11-25 initialize negotiation (matching MCP-Protocol-Version header).
    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .body(rpc_initialize(1, "2025-06-18"))
        .await
        .assert_ok()
        .assert_json_path("result.protocolVersion", "2025-06-18");

    mcp_post_raw(&app, &grant.access_token, rpc_initialize(2, "2025-11-25"))
        .await
        .assert_ok()
        .assert_json_path("result.protocolVersion", "2025-11-25");

    // Mismatched MCP-Protocol-Version header vs initialize params -> 400 Bad Request.
    mcp_post_raw(&app, &grant.access_token, rpc_initialize(20, "2025-06-18"))
        .await
        .assert_bad_request();

    // 2. Accepted notification returns 202 with empty body.
    let notif = mcp_post_raw(
        &app,
        &grant.access_token,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string(),
    )
    .await;
    notif.assert_status(202);
    assert!(notif.text().is_empty());

    // 3. Ping works.
    mcp_post_raw(
        &app,
        &grant.access_token,
        json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}).to_string(),
    )
    .await
    .assert_ok()
    .assert_json_path("id", 3);

    // 4. Modern 2026-07-28 server/discover works.
    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", "server/discover")
        .body(
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "server/discover",
                "params": {
                    "_meta": {
                        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                        "io.modelcontextprotocol/clientCapabilities": {},
                        "io.modelcontextprotocol/clientInfo": {"name": "modern-client", "version": "1.0.0"}
                    }
                }
            })
            .to_string(),
        )
        .await
        .assert_ok()
        .assert_json_path("id", 4);

    // 5. Legacy 2025-03-26 request omits structuredContent (text-only fallback).
    let legacy = app
        .post("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(
            json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {"name": "workspace_get", "arguments": {}}
            })
            .to_string(),
        )
        .await;
    legacy.assert_ok();
    let legacy_json: Value = serde_json::from_str(&legacy.text())?;
    assert!(legacy_json["result"].get("structuredContent").is_none());
    assert!(
        legacy_json["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("timezone")
    );

    // 6. Origin & Host validation.
    // Allowlisted Origin passes.
    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("origin", "https://claude.ai")
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(json!({"jsonrpc": "2.0", "id": 6, "method": "ping"}).to_string())
        .await
        .assert_ok();

    // Disallowed Origin and Origin: null are rejected with 403.
    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("origin", "https://evil.example")
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .body(json!({"jsonrpc": "2.0", "id": 7, "method": "ping"}).to_string())
        .await
        .assert_forbidden();

    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("origin", "null")
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .body(json!({"jsonrpc": "2.0", "id": 8, "method": "ping"}).to_string())
        .await
        .assert_forbidden();

    // Disallowed Host is rejected with 403.
    app.post("/mcp")
        .header("host", "evil.example")
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .body(json!({"jsonrpc": "2.0", "id": 9, "method": "ping"}).to_string())
        .await
        .assert_forbidden();

    // 7. Unsupported media type (415), Not Acceptable (406), Payload Too Large (413).
    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "text/plain")
        .body("hello")
        .await
        .assert_status(415);

    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .header("accept", "text/html")
        .body(json!({"jsonrpc": "2.0", "id": 10, "method": "ping"}).to_string())
        .await
        .assert_status(406);

    let huge = format!(
        r#"{{"jsonrpc":"2.0","id":10,"method":"ping","params":{{"pad":"{}"}}}}"#,
        "a".repeat(600 * 1024)
    );
    app.post("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", format!("Bearer {}", grant.access_token))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(huge)
        .await
        .assert_status(413);

    // 8. Invalid / bogus bearer token receives 401 with error="invalid_token".
    let bad_tok = app
        .post("/mcp")
        .header("host", HOST_HEADER)
        .header("authorization", "Bearer enan_at_definitely_invalid")
        .header("content-type", "application/json")
        .body(json!({"jsonrpc": "2.0", "id": 11, "method": "ping"}).to_string())
        .await;
    bad_tok.assert_unauthorized();
    assert!(
        bad_tok
            .header("www-authenticate")
            .unwrap()
            .contains("error=\"invalid_token\"")
    );

    // Silence unused imports when scopes are used in sibling modules.
    let _ = (SCOPE_ACCOUNT, SCOPE_ADMIN_READ, SCOPE_ADMIN_WRITE, SCOPE_DELETE);
    Ok(())
}
