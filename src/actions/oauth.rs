use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::db::{self, Json};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::{self, Uuid};
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::actions::settings;
use crate::models::{OAuthClient, OAuthGrant, OAuthToken, OAuthTokenKind, User};
use crate::support::digest::sha256;

pub const READ: &str = "enan.read";
pub const WRITE: &str = "enan.write";
pub const OFFLINE: &str = "offline_access";

/// MCP-B01, B22: whether the connector is on.
pub async fn enabled() -> laravel::Result<bool> {
    Ok(settings::get("mcp.enabled").await? == true)
}

/// MCP-B20: whether a connection may change records today, whatever its member allowed.
pub async fn writable() -> laravel::Result<bool> {
    Ok(settings::get("mcp.read_only").await? != true)
}

/// MCP-B06, MCP-B20: what an app can ask for here.
pub async fn offered() -> laravel::Result<Vec<&'static str>> {
    let writable = writable().await?;

    Ok([READ, WRITE, OFFLINE]
        .into_iter()
        .filter(|scope| *scope != WRITE || writable)
        .collect())
}

/// Where Claude.ai and Claude Desktop take the answer. Claude Code listens on the member's own machine.
const HOSTED_CALLBACKS: [&str; 2] = [
    "https://claude.ai/api/mcp/auth_callback",
    "https://claude.com/api/mcp/auth_callback",
];
const LOOPBACK_HOSTS: [&str; 2] = ["http://localhost", "http://127.0.0.1"];

const CODE_SECONDS: i64 = 60;
const ACCESS_SECONDS: i64 = 15 * 60;
/// MCP-B08: a connection nobody uses for this long ends.
const IDLE_HOURS: i64 = 30 * 24;
const CLIENT_IDLE_HOURS: i64 = 2 * IDLE_HOURS;
const MAX_CLIENTS: u64 = 500;
const MAX_REDIRECTS: usize = 10;
const MAX_NAME: usize = 120;

/// The error body OAuth clients read (RFC 6749, section 5.2).
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct OAuthError {
    pub error: &'static str,
    pub error_description: &'static str,
}

impl OAuthError {
    pub const fn new(error: &'static str, error_description: &'static str) -> Self {
        Self {
            error,
            error_description,
        }
    }
}

const INVALID_GRANT: OAuthError = OAuthError::new("invalid_grant", "The code or token is invalid, expired or used.");

/// MCP-B04: an app registers itself, which by itself gives it access to nothing.
pub async fn register(
    name: Option<&str>,
    redirect_uris: Vec<String>,
) -> laravel::Result<Result<OAuthClient, OAuthError>> {
    let known = |uri: &String| HOSTED_CALLBACKS.contains(&uri.as_str()) || loopback_host(uri).is_some();

    if redirect_uris.is_empty() || redirect_uris.len() > MAX_REDIRECTS || !redirect_uris.iter().all(known) {
        return Ok(Err(OAuthError::new(
            "invalid_redirect_uri",
            "Only Claude's own callback addresses are accepted.",
        )));
    }

    let registered = OAuthClient::query().count().await?;
    if registered >= MAX_CLIENTS {
        // MCP-B09: anyone can register, so the oldest apps nobody connected make room. Refusing instead
        // would let a stranger keep every new app out. Registrations at the same moment can pass the
        // limit, so whatever is over it goes too.
        let oldest: Vec<Uuid> = OAuthClient::query()
            .filter(!OAuthClient::grants.exists())
            .order_by(OAuthClient::last_used_at.asc())
            .limit(registered + 1 - MAX_CLIENTS)
            .get()
            .await?
            .into_iter()
            .map(|client| client.id)
            .collect();
        if oldest.is_empty() {
            return Ok(Err(OAuthError::new(
                "invalid_client_metadata",
                "Too many apps are registered. Try again later.",
            )));
        }
        OAuthClient::query()
            .filter(OAuthClient::id.is_in(&oldest) & !OAuthClient::grants.exists())
            .delete()
            .await?;
    }

    let client = create!(OAuthClient {
        name: client_name(name),
        redirect_uris: Json(redirect_uris),
        last_used_at: laravel::now().timestamp(),
    })
    .await?;

    Ok(Ok(client))
}

fn client_name(name: Option<&str>) -> String {
    let shown: String = name
        .unwrap_or_default()
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_NAME)
        .collect();

    match shown.trim() {
        "" => "MCP client".to_owned(),
        name => name.to_owned(),
    }
}

/// `http://localhost:<port>/callback`, which only a program on the member's own machine can answer.
fn loopback_host(uri: &str) -> Option<&'static str> {
    LOOPBACK_HOSTS.into_iter().find(|host| {
        uri.strip_prefix(host)
            .and_then(|rest| rest.strip_suffix("/callback"))
            .is_some_and(|port| {
                port.is_empty() || port.strip_prefix(':').is_some_and(|port| port.parse::<u16>().is_ok())
            })
    })
}

/// The registered client, when it may be answered at this address. Claude Code picks a free port each time.
pub async fn client_at(client_id: Uuid, redirect_uri: &str) -> laravel::Result<Option<OAuthClient>> {
    let host = loopback_host(redirect_uri);

    Ok(OAuthClient::find(client_id).await?.filter(|client| {
        client
            .redirect_uris
            .0
            .iter()
            .any(|uri| uri == redirect_uri || (host.is_some() && loopback_host(uri) == host))
    }))
}

/// What the member is asked to allow, kept in their session until they answer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Consent {
    pub handle: String,
    pub client_id: Uuid,
    pub redirect_uri: String,
    pub code_challenge: String,
    pub scopes: Vec<String>,
    pub state: Option<String>,
}

/// MCP-B06: what is asked for and Enan has. An app that names no scope asks for all.
pub async fn scopes(asked: Option<&str>) -> laravel::Result<Vec<String>> {
    Ok(offered()
        .await?
        .into_iter()
        .filter(|scope| asked.is_none_or(|asked| asked.split_whitespace().any(|name| name == *scope)))
        .map(str::to_owned)
        .collect())
}

pub fn is_challenge(challenge: &str) -> bool {
    URL_SAFE_NO_PAD.decode(challenge).is_ok_and(|digest| digest.len() == 32)
}

/// MCP-B05: the member said yes. The app gets a code it must exchange within a minute, and until
/// then there is no connection to list.
pub async fn approve(user: &User, consent: &Consent) -> laravel::Result<String> {
    let expires_at = laravel::now().timestamp() + CODE_SECONDS.seconds();

    db::transaction(async |_| {
        let grant = create!(OAuthGrant {
            user_id: user.id,
            client_id: consent.client_id,
            scopes: Json(consent.scopes.clone()),
            redirect_uri: consent.redirect_uri.as_str(),
            code_challenge: consent.code_challenge.as_str(),
            expires_at: expires_at,
        })
        .await?;

        issue(&grant, OAuthTokenKind::Code, expires_at).await
    })
    .await
}

/// The answer of the token endpoint.
#[derive(Debug, Serialize)]
pub struct Tokens {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub scope: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
}

pub async fn exchange_code(
    client_id: Uuid,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> laravel::Result<Result<Tokens, OAuthError>> {
    db::transaction(async |_| {
        let Some(grant) = redeem(client_id, OAuthTokenKind::Code, code).await? else {
            return Ok(Err(INVALID_GRANT));
        };
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));

        if grant.redirect_uri != redirect_uri || grant.code_challenge != challenge {
            return Ok(Err(INVALID_GRANT));
        }

        // Connecting the same app again takes the place of the connection it had.
        OAuthGrant::query()
            .filter(OAuthGrant::user_id.eq(grant.user_id) & OAuthGrant::client_id.eq(client_id))
            .filter(OAuthGrant::id.ne(grant.id) & OAuthGrant::revoked_at.is_null())
            .update()
            .revoked_at(laravel::now().timestamp())
            .await?;

        tokens(&grant).await.map(Ok)
    })
    .await
}

pub async fn refresh(client_id: Uuid, token: &str) -> laravel::Result<Result<Tokens, OAuthError>> {
    db::transaction(
        async |_| match redeem(client_id, OAuthTokenKind::Refresh, token).await? {
            Some(grant) => tokens(&grant).await.map(Ok),
            None => Ok(Err(INVALID_GRANT)),
        },
    )
    .await
}

/// MCP-B07: a code or refresh token works once. A second use means a copy is out there, so the
/// whole connection ends.
async fn redeem(client_id: Uuid, kind: OAuthTokenKind, secret: &str) -> laravel::Result<Option<OAuthGrant>> {
    let issued = OAuthToken::digest.eq(sha256(secret)) & OAuthToken::kind.eq(kind);
    let Some(token) = OAuthToken::first_where(issued).await? else {
        return Ok(None);
    };
    // The lock is on the connection, so two uses of one token are told apart.
    let Some(grant) = OAuthGrant::query()
        .filter(OAuthGrant::id.eq(token.grant_id) & OAuthGrant::client_id.eq(client_id) & OAuthGrant::live())
        .lock_for_update()
        .first()
        .await?
    else {
        return Ok(None);
    };
    let now = laravel::now().timestamp();
    let first_use = OAuthToken::query()
        .filter(OAuthToken::id.eq(token.id) & OAuthToken::used_at.is_null())
        .update()
        .used_at(now)
        .await?;

    if first_use == 0 {
        revoke(OAuthGrant::id.eq(grant.id)).await?;

        return Ok(None);
    }

    let active = User::query()
        .filter(User::id.eq(grant.user_id) & User::is_active.eq(true))
        .exists()
        .await?;

    Ok((active && token.expires_at > now).then_some(grant))
}

async fn tokens(grant: &OAuthGrant) -> laravel::Result<Tokens> {
    let now = laravel::now().timestamp();
    let access_until = now + ACCESS_SECONDS.seconds();
    let stays = grant.scopes.0.iter().any(|scope| scope == OFFLINE);
    let until = if stays { now + IDLE_HOURS.hours() } else { access_until };

    OAuthGrant::query()
        .filter(OAuthGrant::id.eq(grant.id))
        .update()
        .expires_at(until)
        .await?;
    OAuthClient::query()
        .filter(OAuthClient::id.eq(grant.client_id))
        .update()
        .last_used_at(now)
        .await?;

    Ok(Tokens {
        access_token: issue(grant, OAuthTokenKind::Access, access_until).await?,
        token_type: "Bearer",
        expires_in: ACCESS_SECONDS,
        scope: grant.scopes.0.join(" "),
        refresh_token: match stays {
            true => Some(issue(grant, OAuthTokenKind::Refresh, until).await?),
            false => None,
        },
    })
}

async fn issue(grant: &OAuthGrant, kind: OAuthTokenKind, expires_at: Timestamp) -> laravel::Result<String> {
    let secret = str::random(64);

    create!(OAuthToken {
        grant_id: grant.id,
        kind: kind,
        digest: sha256(&secret),
        expires_at: expires_at,
    })
    .await?;

    Ok(secret)
}

/// Who is behind an access token, and what they may do with it.
pub struct Caller {
    pub user: User,
    pub app: String,
    pub writes: bool,
}

/// MCP-B10: the member behind an access token, looked up on every call so a change to the account
/// or the connection counts at once.
pub async fn authenticate(token: &str) -> laravel::Result<Option<Caller>> {
    let now = laravel::now().timestamp();
    let issued = OAuthToken::digest.eq(sha256(token)) & OAuthToken::kind.eq(OAuthTokenKind::Access);
    let Some(token) = OAuthToken::first_where(issued & OAuthToken::expires_at.gt(now)).await? else {
        return Ok(None);
    };
    let Some(grant) = OAuthGrant::query()
        .filter(OAuthGrant::id.eq(token.grant_id) & OAuthGrant::live())
        .with(OAuthGrant::client)
        .first()
        .await?
    else {
        return Ok(None);
    };

    // To the minute is enough for "last used", and saves a write on every call.
    if grant.last_used_at.is_none_or(|at| at < now - 1.minute()) {
        OAuthGrant::query()
            .filter(OAuthGrant::id.eq(grant.id))
            .update()
            .last_used_at(now)
            .await?;
    }

    let user = User::first_where(User::id.eq(grant.user_id) & User::is_active.eq(true)).await?;

    let writable = writable().await?;

    Ok(user.map(|user| Caller {
        user,
        app: grant.client.name.clone(),
        writes: writes(&grant, writable),
    }))
}

/// MCP-B20: the member allowed changes, and so does the server today.
fn writes(grant: &OAuthGrant, writable: bool) -> bool {
    writable && grant.scopes.0.iter().any(|scope| scope == WRITE)
}

#[derive(Debug, Serialize)]
pub struct Connection {
    pub id: Uuid,
    pub name: String,
    pub writes: bool,
    pub connected_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
}

pub async fn connections(user: &User) -> laravel::Result<Vec<Connection>> {
    let grants = OAuthGrant::query()
        .filter(OAuthGrant::user_id.eq(user.id) & OAuthGrant::live())
        .with(OAuthGrant::client)
        .order_by(OAuthGrant::created_at.desc())
        .get()
        .await?;

    let writable = writable().await?;

    Ok(grants
        .into_iter()
        .map(|grant| Connection {
            id: grant.id,
            name: grant.client.name.clone(),
            writes: writes(&grant, writable),
            connected_at: grant.created_at,
            last_used_at: grant.last_used_at,
        })
        .collect())
}

/// MCP-B22: how many connections turning the connector off would stop.
pub async fn connection_count() -> laravel::Result<u64> {
    OAuthGrant::query().filter(OAuthGrant::live()).count().await
}

pub async fn disconnect(grant: &OAuthGrant) -> laravel::Result<()> {
    revoke(OAuthGrant::id.eq(grant.id)).await
}

/// MCP-B11: deactivation, recovery and an administrator's password reset end every connection.
pub async fn disconnect_user(user_id: Uuid) -> laravel::Result<()> {
    revoke(OAuthGrant::user_id.eq(user_id)).await
}

/// The app gives a token back (RFC 7009), which ends its connection.
pub async fn revoke_token(client_id: Uuid, token: &str) -> laravel::Result<()> {
    match OAuthToken::first_where(OAuthToken::digest.eq(sha256(token))).await? {
        Some(token) => revoke(OAuthGrant::id.eq(token.grant_id) & OAuthGrant::client_id.eq(client_id)).await,
        None => Ok(()),
    }
}

async fn revoke(which: db::Condition) -> laravel::Result<()> {
    OAuthGrant::query()
        .filter(which)
        .filter(OAuthGrant::revoked_at.is_null())
        .update()
        .revoked_at(laravel::now().timestamp())
        .await?;

    Ok(())
}

/// MCP-B09: the nightly clean-up. A client outlives its last connection, because Claude remembers its
/// registration and may come back with it.
pub async fn prune_idle() -> laravel::Result<()> {
    let now = laravel::now().timestamp();

    OAuthToken::query()
        .filter(OAuthToken::expires_at.lt(now))
        .delete()
        .await?;
    OAuthGrant::query().filter(!OAuthGrant::live()).delete().await?;
    OAuthClient::query()
        .filter(OAuthClient::last_used_at.lt(now - CLIENT_IDLE_HOURS.hours()) & !OAuthClient::grants.exists())
        .delete()
        .await?;

    Ok(())
}
