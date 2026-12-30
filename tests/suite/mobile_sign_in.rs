use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::actions::mobile::{self, APP, CALLBACK, SCOPE};
use app::actions::{settings, users};
use app::http::handlers::{
    account_other_sessions, account_passwords, account_phones, app_authorizations, app_tokens, code_logins,
    device_browsers, device_phones, devices, google_sign_ins, home, login_codes, sessions, two_factor_challenges,
    user_password_resets,
};
use app::jobs::PurgeConnections;
use app::mail::LoginCode;
use app::models::{AccessScope, AppSignInCode, AuditEntry, LoginSession, Role, User};
use laravel::auth::social::{self, Provider};
use laravel::auth::{PersonalAccessToken, TwoFactorCredentials};
use laravel::hash::Password;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{db, mail};
use serde_json::{Value, json};

/// The example pair of RFC 7636, appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
/// Another valid challenge: 32 bytes in base64url.
const OTHER_CHALLENGE: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

fn with_google() -> Application {
    app::testing::configure()
        .with_envs([
            ("GOOGLE_CLIENT_ID", "fake-google-id"),
            ("GOOGLE_CLIENT_SECRET", "fake-google-secret"),
        ])
        .create()
}

fn with_stored_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

fn authorize(changes: &[(&str, &str)]) -> laravel::Result<String> {
    let mut asked = vec![
        ("code_challenge", CHALLENGE),
        ("code_challenge_method", "S256"),
        ("redirect_uri", CALLBACK),
        ("state", "from-the-app"),
    ];
    for (name, value) in changes {
        asked.retain(|(asked, _)| asked != name);
        asked.push((name, value));
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(asked)
        .finish();

    Ok(format!("{}?{query}", route!(app_authorizations::show)?))
}

fn decision<'a>(member: &'a str, decision: &'a str) -> [(&'static str, &'a str); 4] {
    [
        ("decision", decision),
        ("member", member),
        ("code_challenge", CHALLENGE),
        ("state", "from-the-app"),
    ]
}

/// What the browser hands to the app, by name.
fn answer(response: &TestResponse, name: &str) -> Option<String> {
    let location = response.header("location").expect("a redirect");
    let query = location
        .strip_prefix(CALLBACK)
        .and_then(|rest| rest.strip_prefix('?'))
        .unwrap_or_else(|| panic!("{location} is not the app"));

    form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

async fn approved(user: &User) -> laravel::Result<String> {
    Ok(mobile::approve(user, CHALLENGE).await?.expect("a code"))
}

async fn exchange(app: &Application, code: &str, verifier: &str) -> laravel::Result<TestResponse> {
    Ok(app
        .post(route!(app_tokens::store)?)
        .json(json!({ "code": code, "code_verifier": verifier, "device_name": "Noura's iPhone" }))
        .await)
}

async fn phone(user: &User, name: &str) -> laravel::Result<String> {
    let token = PersonalAccessToken::create(user, name).scopes([SCOPE]).await?;

    Ok(token.plain_text().to_owned())
}

async fn works(app: &Application, token: &str) -> laravel::Result<bool> {
    let status = app.get(route!(devices::index)?).token(token).await.status().as_u16();
    assert!([200, 401].contains(&status), "unexpected {status}");

    Ok(status == 200)
}

#[laravel::test]
async fn mobile_b07_a_member_continues_to_the_app_which_gets_a_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let member = user.id.to_string();

    // Opening the page, signed in, answers nothing by itself.
    app.get(authorize(&[])?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("app/Authorize")
        .equals("asked.name", user.name.as_str());
    assert_eq!(AppSignInCode::query().count().await?, 0);

    let continued = app
        .post(route!(app_authorizations::store)?)
        .acting_as(&user)
        .form(decision(&member, "continue"))
        .await;
    assert_eq!(answer(&continued, "state").as_deref(), Some("from-the-app"));
    let code = answer(&continued, "code").expect("a code");
    let stored = AppSignInCode::query().first_or_fail().await?;
    assert_ne!(stored.digest, code);

    let exchanged = exchange(&app, &code, VERIFIER).await?;
    exchanged
        .assert_ok()
        .assert_header_contains("cache-control", "no-store");
    let token = exchanged.json()["token"].as_str().expect("a token").to_owned();

    app.get(route!(devices::index)?)
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("phones.0.name", "Noura's iPhone")
        .assert_json_path("phones.0.current", true);

    Ok(())
}

#[laravel::test]
async fn mobile_b07_cancel_tells_the_app_and_a_changed_member_is_asked_again(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    let cancelled = app
        .post(route!(app_authorizations::store)?)
        .acting_as(&user)
        .form(decision(&user.id.to_string(), "cancel"))
        .await;
    assert_eq!(answer(&cancelled, "error").as_deref(), Some("access_denied"));

    // The page named someone else, who signed in here in another tab.
    app.post(route!(app_authorizations::store)?)
        .acting_as(&user)
        .form(decision(&other.id.to_string(), "continue"))
        .await
        .assert_redirect_to(authorize(&[])?);
    assert_eq!(AppSignInCode::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn mobile_b08_a_request_the_app_did_not_make_is_sent_nowhere(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for change in [
        ("code_challenge_method", "plain"),
        ("code_challenge", "short"),
        ("redirect_uri", "https://evil.example/"),
        ("redirect_uri", "enan://sign-in.evil"),
        ("state", ""),
    ] {
        app.get(authorize(&[change])?)
            .acting_as(&user)
            .await
            .assert_status(400)
            .assert_inertia()
            .equals("asked", Value::Null);
    }

    Ok(())
}

#[laravel::test]
async fn mobile_b09_a_code_that_is_late_used_or_not_theirs_gets_one_answer(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let refused = async |code: &str, verifier: &str| -> laravel::Result<()> {
        exchange(&app, code, verifier)
            .await?
            .assert_status(422)
            .assert_json_path("errors.code", ["code_invalid"]);
        Ok(())
    };

    refused("unknown", VERIFIER).await?;

    // A wrong verifier spends the code, so it cannot be tried again.
    let code = approved(&user).await?;
    refused(&code, "another-verifier").await?;
    refused(&code, VERIFIER).await?;

    let code = approved(&user).await?;
    exchange(&app, &code, VERIFIER).await?.assert_ok();
    refused(&code, VERIFIER).await?;

    app.freeze_time();
    let code = approved(&user).await?;
    app.travel(59.seconds());
    exchange(&app, &code, VERIFIER).await?.assert_ok();
    let code = approved(&user).await?;
    app.travel(60.seconds());
    refused(&code, VERIFIER).await?;

    let code = approved(&user).await?;
    User::query()
        .filter(User::id.eq(user.id))
        .update()
        .is_active(false)
        .await?;
    refused(&code, VERIFIER).await?;

    assert_eq!(PersonalAccessToken::of(&user).await?.len(), 2);

    Ok(())
}

// A test has one database connection, so the race itself cannot run here: this proves the locks that settle it.
#[laravel::test]
async fn mobile_b09_an_exchange_and_the_end_of_access_wait_for_each_other(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let code = approved(&user).await?;
    let locks = Arc::new(AtomicUsize::new(0));
    let seen = locks.clone();
    db::listen(move |query| {
        let sql = query.sql.to_lowercase().replace('"', "");
        if sql.contains("from users") && sql.ends_with("for update") {
            seen.fetch_add(1, Ordering::Relaxed);
        }
    });

    mobile::exchange(&Password::from(code), &Password::from(VERIFIER), "iPhone")
        .await?
        .expect("a fresh code is exchanged");
    assert_eq!(locks.load(Ordering::Relaxed), 1);
    mobile::end_all(&user).await?;
    assert_eq!(locks.load(Ordering::Relaxed), 2);
    mobile::end_others(&user, 0).await?;
    assert_eq!(locks.load(Ordering::Relaxed), 3);

    Ok(())
}

#[laravel::test(app = with_google)]
async fn mobile_b07_every_way_of_signing_in_returns_to_the_question(app: Application) -> laravel::Result<()> {
    settings::write(None, "auth.sign_in_methods", &json!(["password", "code", "google"])).await?;
    let mail = mail::fake();
    let wanted = authorize(&[])?;

    for two_factor in [false, true] {
        let credentials = TwoFactorCredentials::generate()?;
        let user = match two_factor {
            true => create!(User::factory() { two_factor: &credentials }).await?,
            false => User::factory().create().await?,
        };
        let email = user.email.as_str();
        let google = format!("google-{two_factor}");
        let _social = social::fake().with(Provider::GOOGLE, social::User::fake(&google).verified_email(email));

        for (used, method) in ["password", "code", "google"].into_iter().enumerate() {
            let guest = app.get(&wanted).await;
            guest.assert_redirect_to(route!(sessions::create)?);

            let signed_in = match method {
                "password" => {
                    app.post(route!(sessions::store)?)
                        .form([("email", email), ("password", "password")])
                        .with_cookies_from(&guest)
                        .await
                }
                "code" => {
                    app.post(route!(login_codes::store)?).form([("email", email)]).await;
                    let code = mail.queued::<LoginCode>().last().unwrap().mailable().code.clone();
                    app.post(route!(code_logins::store)?)
                        .form([("email", email), ("code", code.as_str())])
                        .with_cookies_from(&guest)
                        .await
                }
                _ => app.get(route!(google_sign_ins::show)?).with_cookies_from(&guest).await,
            };
            let signed_in = if two_factor {
                signed_in.assert_redirect_to(route!(two_factor_challenges::create)?);
                app.post(route!(two_factor_challenges::store)?)
                    .with_cookies_from(&signed_in)
                    .form([("code", credentials.recovery_codes()[used].as_str())])
                    .await
            } else {
                signed_in
            };

            signed_in.assert_redirect_to(&wanted).assert_authenticated_as(&user);
        }
    }

    Ok(())
}

#[laravel::test]
async fn mobile_b10_a_browser_signed_in_only_for_the_app_is_signed_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let member = user.id.to_string();
    let sign_in = async |before: &TestResponse| -> laravel::Result<TestResponse> {
        Ok(app
            .post(route!(sessions::store)?)
            .form([("email", user.email.as_str()), ("password", "password")])
            .with_cookies_from(before)
            .await)
    };
    let answer_as = async |browser: &TestResponse, chosen: &str| -> laravel::Result<TestResponse> {
        Ok(app
            .post(route!(app_authorizations::store)?)
            .with_cookies_from(browser)
            .form(decision(&member, chosen))
            .await)
    };

    for chosen in ["continue", "cancel"] {
        let browser = sign_in(&app.get(authorize(&[])?).await).await?;
        answer_as(&browser, chosen).await?.assert_guest();
    }

    // The member signs in, closes the page and starts again from the app, which asks with a new challenge.
    let browser = sign_in(&app.get(authorize(&[("code_challenge", OTHER_CHALLENGE)])?).await).await?;
    let browser = app.get(authorize(&[])?).with_cookies_from(&browser).await;
    answer_as(&browser, "continue").await?.assert_guest();

    // Already signed in before the app asked: it stays so.
    let browser = sign_in(&app.get(route!(home::show)?).await).await?;
    answer_as(&browser, "continue").await?.assert_authenticated_as(&user);

    // Another account: this one is signed out, and the question comes back.
    answer_as(&browser, "switch")
        .await?
        .assert_redirect_to(authorize(&[])?)
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn mobile_b11_signing_out_in_the_app_ends_only_that_phone(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (this, other) = (phone(&user, "iPhone").await?, phone(&user, "iPad").await?);

    app.delete(route!(app_tokens::destroy)?)
        .token(&this)
        .await
        .assert_no_content();

    assert!(!works(&app, &this).await?);
    assert!(works(&app, &other).await?);

    Ok(())
}

#[laravel::test]
async fn mobile_b11_a_new_password_or_signing_out_elsewhere_on_the_web_ends_every_phone(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let browser = app
        .post(route!(sessions::store)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    let iphone = phone(&user, "iPhone").await?;
    mobile::approve(&user, CHALLENGE).await?;
    let browser = app
        .delete(route!(account_other_sessions::destroy)?)
        .from("/account")
        .with_cookies_from(&browser)
        .form([("current", "password")])
        .await;
    browser.assert_redirect_back_without_errors();
    assert!(!works(&app, &iphone).await?);
    assert_eq!(AppSignInCode::query().count().await?, 0);

    let iphone = phone(&user, "iPhone").await?;
    app.put(route!(account_passwords::update)?)
        .from("/account")
        .with_cookies_from(&browser)
        .form([("current", "password"), ("password", "a new password")])
        .await
        .assert_redirect_back_without_errors();
    assert!(!works(&app, &iphone).await?);

    Ok(())
}

#[laravel::test(app = with_stored_sessions)]
async fn mobile_b11_signing_out_elsewhere_from_a_phone_keeps_only_that_phone(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (this, other) = (phone(&user, "iPhone").await?, phone(&user, "iPad").await?);
    let browser = app
        .post(route!(sessions::store)?)
        .form([
            ("email", user.email.as_str()),
            ("password", "password"),
            ("remember", "true"),
        ])
        .await;
    let sign_out = async |current: &str| -> laravel::Result<TestResponse> {
        Ok(app
            .delete(route!(devices::destroy)?)
            .token(&this)
            .json(json!({ "current": current }))
            .await)
    };

    sign_out("wrong")
        .await?
        .assert_status(422)
        .assert_json_path("errors.current", ["current_wrong"]);
    assert!(works(&app, &other).await?);

    sign_out("password").await?.assert_no_content();
    assert!(works(&app, &this).await?);
    assert!(!works(&app, &other).await?);
    app.get(route!(home::show)?)
        .with_cookies_from(&browser)
        .await
        .assert_guest();
    assert_eq!(
        LoginSession::query()
            .filter(LoginSession::user_id.eq(user.id))
            .count()
            .await?,
        0
    );

    // The password itself is the same one.
    app.post(route!(sessions::store)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn mobile_b11_a_reset_or_a_deactivation_ends_every_phone(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    let iphone = phone(&member, "iPhone").await?;
    let code = approved(&member).await?;
    app.post(route!(user_password_resets::store, &member)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(!works(&app, &iphone).await?);
    exchange(&app, &code, VERIFIER).await?.assert_status(422);

    phone(&member, "iPhone").await?;
    users::update(
        &admin,
        &member,
        member.revision,
        &member.name,
        Role::Member,
        AccessScope::All,
        false,
    )
    .await?
    .expect("the member is deactivated");
    assert!(PersonalAccessToken::of(&member).await?.is_empty());

    Ok(())
}

// The request that says yes was let in before the password changed, and reaches the code after it.
#[laravel::test]
async fn mobile_b11_a_code_asked_for_before_a_new_password_is_not_given(_app: Application) -> laravel::Result<()> {
    let before = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    users::reset_password(&admin, &before).await?;

    assert!(mobile::approve(&before, CHALLENGE).await?.is_none());
    assert_eq!(AppSignInCode::query().count().await?, 0);

    Ok(())
}

// The member as the request loaded them, before an administrator's reset.
#[laravel::test]
async fn mobile_b11_a_reset_is_not_undone_by_a_request_let_in_before_it(app: Application) -> laravel::Result<()> {
    let before = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    users::reset_password(&admin, &before).await?;
    let reset = User::find_or_fail(before.id).await?.password;

    app.put(route!(account_passwords::update)?)
        .from("/account")
        .acting_as(&before)
        .form([("current", "password"), ("password", "a new password")])
        .await
        .assert_invalid(&["current"]);
    app.delete(route!(account_other_sessions::destroy)?)
        .from("/account")
        .acting_as(&before)
        .form([("current", "password")])
        .await
        .assert_invalid(&["current"]);
    app.delete(route!(devices::destroy)?)
        .acting_as(&before)
        .with_scopes([SCOPE])
        .json(json!({ "current": "password" }))
        .await
        .assert_status(422)
        .assert_json_path("errors.current", ["current_wrong"]);
    assert_eq!(User::find_or_fail(before.id).await?.password, reset);

    Ok(())
}

// Phones are not checked against the password, so a change that cannot end them must not be saved.
#[laravel::test]
async fn mobile_b11_a_password_is_not_changed_when_its_phones_cannot_be_ended(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let iphone = phone(&user, "iPhone").await?;
    db::default_connection()?
        .query("ALTER TABLE app_sign_in_codes RENAME TO codes_away")
        .statement()
        .await?;

    let answers = [
        app.put(route!(account_passwords::update)?)
            .from("/account")
            .acting_as(&user)
            .form([("current", "password"), ("password", "a new password")])
            .await,
        app.delete(route!(account_other_sessions::destroy)?)
            .from("/account")
            .acting_as(&user)
            .form([("current", "password")])
            .await,
        app.delete(route!(devices::destroy)?)
            .token(&iphone)
            .json(json!({ "current": "password" }))
            .await,
    ];

    for answer in answers {
        answer.assert_status(500);
    }
    assert_eq!(User::find_or_fail(user.id).await?.password, user.password);

    Ok(())
}

#[laravel::test]
async fn mobile_b12_the_audit_log_names_the_app(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let code = approved(&user).await?;
    let exchanged = exchange(&app, &code, VERIFIER).await?;
    let token = exchanged.json()["token"].as_str().expect("a token").to_owned();

    let signed_in = AuditEntry::query()
        .filter(AuditEntry::action.eq("session.signed_in"))
        .first_or_fail()
        .await?;
    assert_eq!(signed_in.actor_id, Some(user.id));
    assert_eq!(signed_in.details, Some(json!({ "method": "app" })));
    assert_eq!(signed_in.via.as_deref(), Some(APP));

    // Something a phone does later, here a wrong password, carries the name too.
    app.delete(route!(devices::destroy)?)
        .token(&token)
        .json(json!({ "current": "wrong" }))
        .await
        .assert_status(422);
    let later = AuditEntry::query()
        .filter(AuditEntry::action.eq("session.sign_in_failed"))
        .first_or_fail()
        .await?;
    assert_eq!(later.via.as_deref(), Some(APP));

    Ok(())
}

#[laravel::test]
async fn mobile_b13_a_member_signs_out_their_own_devices_and_no_one_elses(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    LoginSession::factory().named("mine").of(&user).create().await?;
    LoginSession::factory().named("theirs").of(&stranger).create().await?;
    let this = phone(&user, "iPhone").await?;
    phone(&user, "iPad").await?;
    phone(&user, "Old phone").await?;
    phone(&stranger, "Their phone").await?;
    let mine = PersonalAccessToken::of(&user).await?;
    let theirs = PersonalAccessToken::of(&stranger).await?[0].id;

    let listed = app.get(route!(devices::index)?).token(&this).await.assert_ok().json();
    assert_eq!(listed["phones"].as_array().map(Vec::len), Some(3));
    assert_eq!(listed["browsers"].as_array().map(Vec::len), Some(1));

    for address in [
        route!(device_phones::destroy, theirs)?,
        route!(device_browsers::destroy, "theirs")?,
    ] {
        app.delete(address).token(&this).await.assert_not_found();
    }
    app.delete(route!(account_phones::destroy, theirs)?)
        .acting_as(&user)
        .await
        .assert_not_found();

    app.delete(route!(device_phones::destroy, mine[1].id)?)
        .token(&this)
        .await
        .assert_no_content();
    app.delete(route!(device_browsers::destroy, "mine")?)
        .token(&this)
        .await
        .assert_no_content();
    app.delete(route!(account_phones::destroy, mine[2].id)?)
        .from("/account")
        .acting_as(&user)
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(PersonalAccessToken::of(&user).await?.len(), 1);
    assert_eq!(PersonalAccessToken::of(&stranger).await?.len(), 1);
    assert_eq!(LoginSession::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn mobile_b14_a_phone_unused_for_90_days_is_signed_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let used = phone(&user, "Used").await?;
    phone(&user, "Never used").await?;
    mobile::approve(&user, CHALLENGE).await?;

    app.travel((89 * 24).hours());
    assert!(works(&app, &used).await?);
    app.job(PurgeConnections).await.assert_succeeded();
    assert_eq!(PersonalAccessToken::of(&user).await?.len(), 2);
    assert_eq!(AppSignInCode::query().count().await?, 0);

    app.travel((2 * 24).hours());
    app.job(PurgeConnections).await.assert_succeeded();
    let left = PersonalAccessToken::of(&user).await?;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "Used");

    app.travel((89 * 24).hours());
    app.job(PurgeConnections).await.assert_succeeded();
    assert!(PersonalAccessToken::of(&user).await?.is_empty());

    Ok(())
}
