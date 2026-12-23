use app::actions::{oauth, users};
use app::http::handlers::{
    account, account_connections, account_passwords, mcp, oauth_clients, oauth_consents, oauth_metadata,
    oauth_revocations, oauth_tokens, sessions, user_password_resets,
};
use app::jobs::PurgeConnections;
use app::models::{AccessScope, OAuthClient, OAuthGrant, OAuthToken, Role, User};
use laravel::db::Json;
use laravel::http::StatusCode;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";
const RESOURCE: &str = "https://enan.example/mcp";
/// The example pair of RFC 7636, appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

pub fn with_connector() -> Application {
    app::testing::configure()
        .with_env("MCP_ENABLED", "true")
        .with_env("APP_URL", "https://enan.example")
        .create()
}

/// A finished connection, as Claude ends up holding it.
pub async fn connect(user: &User) -> laravel::Result<oauth::Tokens> {
    let client = oauth::register(Some("Claude"), vec![CALLBACK.to_owned()])
        .await?
        .expect("Claude may register");

    connect_with(&client, user).await
}

/// A connection whose member allowed only reading.
pub async fn connect_reading(user: &User) -> laravel::Result<oauth::Tokens> {
    let client = oauth::register(Some("Claude"), vec![CALLBACK.to_owned()])
        .await?
        .expect("Claude may register");

    connect_for(&client, user, oauth::scopes(Some("enan.read offline_access")).await?).await
}

async fn connect_with(client: &OAuthClient, user: &User) -> laravel::Result<oauth::Tokens> {
    connect_for(client, user, oauth::scopes(None).await?).await
}

async fn connect_for(client: &OAuthClient, user: &User, scopes: Vec<String>) -> laravel::Result<oauth::Tokens> {
    let consent = oauth::Consent {
        handle: String::new(),
        client_id: client.id,
        redirect_uri: CALLBACK.to_owned(),
        code_challenge: CHALLENGE.to_owned(),
        scopes,
        state: None,
    };
    let code = oauth::approve(user, &consent).await?;

    Ok(oauth::exchange_code(client.id, &code, CALLBACK, VERIFIER)
        .await?
        .expect("a fresh code is exchanged"))
}

pub async fn call(app: &Application, token: &str, message: Value) -> TestResponse {
    app.post(route!(mcp::store).unwrap())
        .json(message)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("authorization", format!("Bearer {token}"))
        .await
}

async fn works(app: &Application, token: &str) -> bool {
    let answer = call(app, token, json!({"jsonrpc": "2.0", "id": 1, "method": "ping"})).await;

    match answer.status() {
        StatusCode::OK => true,
        StatusCode::UNAUTHORIZED => false,
        status => panic!("unexpected {status}"),
    }
}

fn authorize(client: &str, changes: &[(&str, &str)]) -> String {
    let mut asked = vec![
        ("client_id", client),
        ("redirect_uri", CALLBACK),
        ("response_type", "code"),
        ("code_challenge", CHALLENGE),
        ("code_challenge_method", "S256"),
        ("resource", RESOURCE),
        ("scope", "enan.read enan.write offline_access"),
        ("state", "a b&c"),
    ];
    for (name, value) in changes {
        asked.retain(|(asked, _)| asked != name);
        asked.push((name, value));
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(asked)
        .finish();

    format!("{}?{query}", route!(oauth_consents::show).unwrap())
}

fn location(response: &TestResponse) -> String {
    response.header("location").expect("a redirect").to_owned()
}

#[laravel::test]
async fn mcp_b01_nothing_of_the_connector_exists_while_it_is_off(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(oauth_metadata::index)?).await.assert_not_found();
    app.get(route!(oauth_metadata::show)?).await.assert_not_found();
    app.post(route!(oauth_clients::store)?)
        .json(json!({}))
        .await
        .assert_not_found();
    app.post(route!(oauth_tokens::store)?)
        .json(json!({}))
        .await
        .assert_not_found();
    app.post(route!(mcp::store)?).json(json!({})).await.assert_not_found();
    app.get(route!(oauth_consents::show)?)
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get(route!(account_connections::index)?)
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get(route!(account::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("connector", false);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b03_claude_finds_the_sign_in_from_the_address_alone(app: Application) -> laravel::Result<()> {
    let refused = app.post(route!(mcp::store)?).json(json!({})).await;
    refused.assert_status(401);
    assert_eq!(
        refused.header("www-authenticate"),
        Some(
            r#"Bearer resource_metadata="https://enan.example/.well-known/oauth-protected-resource/mcp", scope="enan.read enan.write""#
        )
    );

    app.get("/.well-known/oauth-protected-resource/mcp")
        .await
        .assert_ok()
        .assert_json_path("resource", RESOURCE)
        .assert_json_path("authorization_servers.0", "https://enan.example");
    app.get(route!(oauth_metadata::show)?)
        .await
        .assert_ok()
        .assert_json_path("issuer", "https://enan.example")
        .assert_json_path("token_endpoint", "https://enan.example/oauth/token")
        .assert_json_path("code_challenge_methods_supported.0", "S256");

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b04_only_claudes_own_callbacks_register(app: Application) -> laravel::Result<()> {
    for uri in [
        CALLBACK,
        "https://claude.com/api/mcp/auth_callback",
        "http://localhost:53682/callback",
        "http://127.0.0.1/callback",
    ] {
        app.post(route!(oauth_clients::store)?)
            .json(json!({"client_name": "Claude", "redirect_uris": [uri]}))
            .await
            .assert_status(201)
            .assert_json_path("token_endpoint_auth_method", "none");
    }
    for uri in [
        "https://evil.example/callback",
        "https://claude.ai.evil.example/api/mcp/auth_callback",
        "http://localhost.evil.example/callback",
        "http://localhost:80@evil.example/callback",
        "http://localhost:1/elsewhere/callback",
        "javascript:alert(1)",
    ] {
        app.post(route!(oauth_clients::store)?)
            .json(json!({"redirect_uris": [CALLBACK, uri]}))
            .await
            .assert_status(400)
            .assert_json_path("error", "invalid_redirect_uri");
    }
    app.post(route!(oauth_clients::store)?)
        .json(json!({"client_name": "Claude"}))
        .await
        .assert_status(400)
        .assert_json_path("error", "invalid_client_metadata");

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b05_a_member_connects_claude_and_reads(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let registered = app
        .post(route!(oauth_clients::store)?)
        .json(json!({"client_name": "Claude", "redirect_uris": [CALLBACK]}))
        .await;
    let client = registered.json()["client_id"].as_str().unwrap().to_owned();

    // A guest signs in first and then comes back to the question.
    app.get(authorize(&client, &[]))
        .await
        .assert_redirect_to(route!(sessions::create)?);

    let asked = app.get(authorize(&client, &[])).acting_as(&user).await;
    asked
        .assert_ok()
        .assert_inertia()
        .component("oauth/Consent")
        .equals("consent.client", "Claude")
        .equals("consent.destination", CALLBACK)
        .equals("consent.can_write", true)
        .equals("consent.stays_connected", true);
    let mut handle = String::new();
    asked.assert_session_where("oauth.consent", |consent: oauth::Consent| {
        handle = consent.handle;
        true
    });

    let allowed = app
        .post(route!(oauth_consents::store)?)
        .with_cookies_from(&asked)
        .acting_as(&user)
        .header("x-inertia", "true")
        .form([("handle", handle.as_str()), ("decision", "allow")])
        .await;
    allowed.assert_status(409);
    allowed.assert_session_missing("oauth.consent");
    let answer = allowed
        .header("x-inertia-location")
        .expect("an external Inertia redirect")
        .to_owned();
    let code = answer
        .strip_prefix(&format!("{CALLBACK}?code="))
        .and_then(|rest| rest.strip_suffix("&state=a+b%26c"))
        .expect("the code and the app's own state");

    let tokens = app
        .post(route!(oauth_tokens::store)?)
        .form([
            ("grant_type", "authorization_code"),
            ("client_id", client.as_str()),
            ("code", code),
            ("redirect_uri", CALLBACK),
            ("code_verifier", VERIFIER),
            ("resource", RESOURCE),
        ])
        .await;
    tokens
        .assert_ok()
        .assert_header("cache-control", "no-store")
        .assert_json_path("token_type", "Bearer")
        .assert_json_path("scope", "enan.read enan.write offline_access");
    let tokens = tokens.json();
    assert!(works(&app, tokens["access_token"].as_str().unwrap()).await);

    // Neither token is kept as it is.
    for token in ["access_token", "refresh_token"] {
        assert!(
            !OAuthToken::query()
                .filter(OAuthToken::digest.eq(tokens[token].as_str().unwrap()))
                .exists()
                .await?
        );
    }

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b05_saying_no_or_answering_another_question_connects_nothing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let client = oauth::register(None, vec![CALLBACK.to_owned()]).await?.unwrap();
    let consent = json!({
        "handle": "asked", "client_id": client.id, "redirect_uri": CALLBACK,
        "code_challenge": CHALLENGE, "scopes": ["enan.read"], "state": null,
    });

    let denied = app
        .post(route!(oauth_consents::store)?)
        .acting_as(&user)
        .with_session(json!({"oauth": {"consent": consent}}))
        .form([("handle", "asked"), ("decision", "deny")])
        .await;
    assert_eq!(location(&denied), format!("{CALLBACK}?error=access_denied"));

    app.post(route!(oauth_consents::store)?)
        .acting_as(&user)
        .with_session(json!({"oauth": {"consent": consent}}))
        .form([("handle", "another"), ("decision", "allow")])
        .await
        .assert_status(400)
        .assert_inertia()
        .equals("consent", Value::Null);

    // The app was cleared away while the page was open.
    OAuthClient::query()
        .filter(OAuthClient::id.eq(client.id))
        .delete()
        .await?;
    app.post(route!(oauth_consents::store)?)
        .acting_as(&user)
        .with_session(json!({"oauth": {"consent": consent}}))
        .form([("handle", "asked"), ("decision", "allow")])
        .await
        .assert_status(400)
        .assert_inertia()
        .equals("consent", Value::Null);
    assert_eq!(OAuthGrant::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b06_a_bad_request_is_told_to_the_app_only_at_its_own_address(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let client = oauth::register(None, vec![CALLBACK.to_owned()]).await?.unwrap();
    let id = client.id.to_string();

    for changed in [
        ("client_id", "0195c1f0-0000-7000-8000-000000000011"),
        ("redirect_uri", "https://evil.example/callback"),
        ("redirect_uri", "http://localhost:1/callback"),
    ] {
        app.get(authorize(&id, &[changed]))
            .acting_as(&user)
            .await
            .assert_status(400)
            .assert_inertia()
            .equals("consent", Value::Null);
    }
    for (changed, error) in [
        (("response_type", "token"), "unsupported_response_type"),
        (("code_challenge_method", "plain"), "invalid_request"),
        (("code_challenge", "short"), "invalid_request"),
        (("resource", "https://other.example/mcp"), "invalid_target"),
        (("scope", "offline_access"), "invalid_scope"),
    ] {
        let refused = app.get(authorize(&id, &[changed])).acting_as(&user).await;

        assert!(
            location(&refused).starts_with(&format!("{CALLBACK}?error={error}&")),
            "{changed:?}"
        );
    }

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b04_claude_code_may_answer_on_any_port_of_its_own_machine(_app: Application) -> laravel::Result<()> {
    let client = oauth::register(None, vec!["http://localhost:1000/callback".to_owned()])
        .await?
        .unwrap();

    assert!(
        oauth::client_at(client.id, "http://localhost:2000/callback")
            .await?
            .is_some()
    );
    assert!(
        oauth::client_at(client.id, "http://127.0.0.1:1000/callback")
            .await?
            .is_none()
    );
    assert!(oauth::client_at(client.id, CALLBACK).await?.is_none());

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b07_a_code_needs_its_proof_and_works_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let client = oauth::register(None, vec![CALLBACK.to_owned()]).await?.unwrap();
    let other = oauth::register(None, vec![CALLBACK.to_owned()]).await?.unwrap();
    let consent = oauth::Consent {
        handle: String::new(),
        client_id: client.id,
        redirect_uri: CALLBACK.to_owned(),
        code_challenge: CHALLENGE.to_owned(),
        scopes: oauth::scopes(None).await?,
        state: None,
    };

    let code = oauth::approve(&user, &consent).await?;
    assert!(
        oauth::exchange_code(other.id, &code, CALLBACK, VERIFIER)
            .await?
            .is_err()
    );
    assert!(
        oauth::exchange_code(client.id, &code, CALLBACK, "guessed")
            .await?
            .is_err()
    );

    let code = oauth::approve(&user, &consent).await?;
    assert!(
        oauth::exchange_code(client.id, &code, "http://localhost/callback", VERIFIER)
            .await?
            .is_err()
    );

    let code = oauth::approve(&user, &consent).await?;
    app.travel(61.seconds());
    assert!(
        oauth::exchange_code(client.id, &code, CALLBACK, VERIFIER)
            .await?
            .is_err()
    );

    let code = oauth::approve(&user, &consent).await?;
    let tokens = oauth::exchange_code(client.id, &code, CALLBACK, VERIFIER)
        .await?
        .unwrap();
    assert!(works(&app, &tokens.access_token).await);

    // The same code again: someone has a copy, so the connection ends.
    assert!(
        oauth::exchange_code(client.id, &code, CALLBACK, VERIFIER)
            .await?
            .is_err()
    );
    assert!(!works(&app, &tokens.access_token).await);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b07_a_refresh_token_is_replaced_and_its_reuse_ends_the_connection(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = connect(&user).await?;
    let client = OAuthClient::query().first_or_fail().await?;
    let spent = first.refresh_token.unwrap();

    app.travel(16.minutes());
    assert!(!works(&app, &first.access_token).await);

    let refreshed = app
        .post(route!(oauth_tokens::store)?)
        .form([
            ("grant_type", "refresh_token"),
            ("client_id", client.id.to_string().as_str()),
            ("refresh_token", spent.as_str()),
        ])
        .await;
    refreshed.assert_ok();
    let access = refreshed.json()["access_token"].as_str().unwrap().to_owned();
    assert!(works(&app, &access).await);

    assert!(oauth::refresh(client.id, &spent).await?.is_err());
    assert!(!works(&app, &access).await);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b08_a_connection_ends_when_unused_or_given_back(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let tokens = connect(&user).await?;
    let client = OAuthClient::query().first_or_fail().await?;

    app.post(route!(oauth_revocations::store)?)
        .form([
            ("client_id", client.id.to_string()),
            ("token", tokens.refresh_token.unwrap()),
        ])
        .await
        .assert_ok();
    assert!(!works(&app, &tokens.access_token).await);

    // Each use starts the 30 days again.
    let mut used = connect_with(&client, &user).await?;
    for _ in 0..2 {
        app.travel(20.days());
        used = oauth::refresh(client.id, &used.refresh_token.unwrap()).await?.unwrap();
    }
    assert!(works(&app, &used.access_token).await);

    app.travel(31.days());
    assert!(oauth::refresh(client.id, &used.refresh_token.unwrap()).await?.is_err());
    assert!(oauth::connections(&user).await?.is_empty());

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b09_the_clean_up_keeps_what_is_connected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    connect(&user).await?;
    oauth::register(Some("Abandoned"), vec![CALLBACK.to_owned()])
        .await?
        .unwrap();

    app.travel(29.days());
    app.job(PurgeConnections).await.assert_succeeded();
    assert_eq!(OAuthClient::query().count().await?, 2);
    assert_eq!(OAuthGrant::query().count().await?, 1);

    // The connection has ended, but Claude may still come back with the app it registered.
    app.travel(2.days());
    app.job(PurgeConnections).await.assert_succeeded();
    assert_eq!(OAuthGrant::query().count().await?, 0);
    assert_eq!(OAuthToken::query().count().await?, 0);
    assert_eq!(OAuthClient::query().count().await?, 2);

    app.travel(30.days());
    app.job(PurgeConnections).await.assert_succeeded();
    assert_eq!(OAuthClient::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b09_the_oldest_app_nobody_connected_makes_room_for_a_new_one(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let tokens = connect(&user).await?;
    app.travel(1.minute());
    let oldest = oauth::register(None, vec![CALLBACK.to_owned()]).await?.unwrap();
    app.travel(1.minute());
    for _ in 2..500 {
        oauth::register(None, vec![CALLBACK.to_owned()]).await?.unwrap();
    }
    assert!(OAuthClient::find(oldest.id).await?.is_some());
    // What registrations at the same moment can leave: more than there is room for.
    for _ in 0..3 {
        create!(OAuthClient {
            name: "Extra",
            redirect_uris: Json(vec![CALLBACK.to_owned()]),
            last_used_at: laravel::now().timestamp(),
        })
        .await?;
    }

    let newest = oauth::register(None, vec![CALLBACK.to_owned()]).await?.unwrap();
    assert_eq!(OAuthClient::query().count().await?, 500);
    assert!(OAuthClient::find(oldest.id).await?.is_none());
    assert!(OAuthClient::find(newest.id).await?.is_some());
    let client = OAuthClient::query()
        .filter(OAuthClient::name.eq("Claude"))
        .first_or_fail()
        .await?;
    assert!(oauth::refresh(client.id, &tokens.refresh_token.unwrap()).await?.is_ok());

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b10_a_browser_session_does_not_open_the_connector(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let tokens = connect(&user).await?;

    let signed_in = app
        .post(route!(sessions::store)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    signed_in.assert_authenticated_as(&user);
    app.post(route!(mcp::store)?)
        .with_cookies_from(&signed_in)
        .json(json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
        .await
        .assert_status(401);
    // A refresh token is not an access token.
    assert!(!works(&app, &tokens.refresh_token.unwrap()).await);
    // A page on another site, or on another port of this host, cannot use a token it got hold of.
    for origin in ["https://evil.example", "https://enan.example:8443"] {
        app.post(route!(mcp::store)?)
            .json(json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
            .header("accept", "application/json, text/event-stream")
            .header("origin", origin)
            .header("authorization", format!("Bearer {}", tokens.access_token))
            .await
            .assert_status(403);
    }

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b11_deactivation_and_a_reset_disconnect_but_a_members_own_new_password_does_not(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    let bystander = connect(&admin).await?.access_token;

    let token = connect(&member).await?.access_token;
    app.put(route!(account_passwords::update)?)
        .acting_as(&member)
        .form([("current", "password"), ("password", "a-new-long-password")])
        .await
        .assert_redirect();
    assert!(works(&app, &token).await);

    app.post(route!(user_password_resets::store, member.id)?)
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(!works(&app, &token).await);

    let token = connect(&member).await?.access_token;
    let active = async |active: bool| {
        let member = User::find_or_fail(member.id).await?;
        let saved = users::update(
            &admin,
            &member,
            member.revision,
            &member.name,
            Role::Member,
            AccessScope::All,
            active,
        );

        saved.await.map(|saved| assert!(saved.is_ok()))
    };
    active(false).await?;
    assert!(!works(&app, &token).await);
    // Coming back does not bring the connection back.
    active(true).await?;
    assert!(!works(&app, &token).await);
    assert!(works(&app, &bystander).await);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b12_a_member_sees_and_ends_only_their_own_connections(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let other = User::factory().create().await?;
    let token = connect(&member).await?.access_token;
    let grant = OAuthGrant::query().first_or_fail().await?;

    app.get(route!(account_connections::index)?)
        .acting_as(&other)
        .await
        .assert_inertia()
        .component("account/Connections")
        .equals("address", RESOURCE)
        .has_count("connections", 0);
    app.delete(route!(account_connections::destroy, &grant)?)
        .acting_as(&other)
        .await
        .assert_not_found();
    assert!(works(&app, &token).await);

    app.get(route!(account_connections::index)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("connections.0.name", "Claude");
    app.delete(route!(account_connections::destroy, &grant)?)
        .acting_as(&member)
        .await
        .assert_redirect();
    assert!(!works(&app, &token).await);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b12_connecting_the_same_app_again_replaces_its_connection(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let first = connect(&member).await?.access_token;
    let client = OAuthClient::query().first_or_fail().await?;
    let second = connect_with(&client, &member).await?.access_token;

    assert!(!works(&app, &first).await);
    assert!(works(&app, &second).await);
    assert_eq!(oauth::connections(&member).await?.len(), 1);

    Ok(())
}
