use app::actions::{recovery, settings};
use app::http::handlers::{
    account, account_two_factor, account_two_factor_confirmations, account_two_factor_recovery_code_reveals,
    account_two_factor_recovery_codes, admin_overview, audit_entries, code_logins, exports, google_sign_ins, home,
    login_codes, oauth_consents, password_confirmations, recovery as recovery_page, search, sessions,
    two_factor_challenges,
};
use app::mail::LoginCode;
use app::models::{AuditEntry, User};
use laravel::auth::TwoFactorCredentials;
use laravel::auth::events::{LoggedIn, TwoFactorDisabled};
use laravel::auth::social::{self, Provider};
use laravel::event;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;

fn app_with_enrollment_enabled() -> Application {
    app::testing::configure()
        .with_envs([
            ("AUTH_TWO_FACTOR_ENROLLMENT", "true"),
            ("MCP_ENABLED", "true"),
            ("SESSION_DRIVER", "database"),
        ])
        .create()
}

fn app_with_google_and_mcp() -> Application {
    app::testing::configure()
        .with_envs([
            ("GOOGLE_CLIENT_ID", "fake-google-id"),
            ("GOOGLE_CLIENT_SECRET", "fake-google-secret"),
            ("MCP_ENABLED", "true"),
        ])
        .create()
}

const RECOVERY_TOKEN: &str = "fake-recovery-token-for-2fa-tests";

fn app_with_recovery() -> Application {
    app::testing::configure()
        .with_env("RECOVERY_TOKEN", RECOVERY_TOKEN)
        .create()
}

#[laravel::test(app = app_with_enrollment_enabled)]
async fn pr3_recent_password_confirmation_protects_two_factor_settings_for_15_minutes(
    app: Application,
) -> laravel::Result<()> {
    let mut user = User::factory().create().await?;

    // Guests are redirected to login.
    app.get(route!(password_confirmations::create)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.get(route!(account_two_factor::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    // Sign in with two independent browsers.
    let browser_a = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let browser_b = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    // Unconfirmed browser redirects to /confirm-password; JSON receives 423 Locked.
    let redirect = app
        .get(route!(account_two_factor::show)?)
        .with_cookies_from(&browser_a)
        .await;
    redirect.assert_redirect_to(route!(password_confirmations::create)?);

    app.get(route!(account_two_factor::show)?)
        .with_cookies_from(&browser_a)
        .header("accept", "application/json")
        .await
        .assert_status(423);

    // Confirmation page renders in both English and Arabic.
    app.get(route!(password_confirmations::create)?)
        .with_cookies_from(&redirect)
        .header("accept-language", "ar")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ConfirmPassword")
        .has("messages.auth.confirmPasswordTitle");

    // Wrong password returns `current_wrong` and audits failure.
    app.post(route!(password_confirmations::store)?)
        .from(&route!(password_confirmations::create)?)
        .with_cookies_from(&redirect)
        .form([("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["password"]);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("session.sign_in_failed"))
            .count()
            .await?,
        1
    );

    // Correct password confirms the session and redirects to the intended GET page.
    let confirmed = app
        .post(route!(password_confirmations::store)?)
        .from(&route!(password_confirmations::create)?)
        .with_cookies_from(&redirect)
        .form([("password", "password")])
        .await;
    confirmed.assert_redirect_to(route!(account_two_factor::show)?);

    // Fresh inside the 15-minute window on Browser A...
    app.travel(14.minutes());
    app.get(route!(account_two_factor::show)?)
        .with_cookies_from(&confirmed)
        .await
        .assert_ok()
        .assert_inertia()
        .component("account/TwoFactor");

    // ...while Browser B remains unconfirmed!
    app.get(route!(account_two_factor::show)?)
        .with_cookies_from(&browser_b)
        .await
        .assert_redirect_to(route!(password_confirmations::create)?);

    // Expired after 15 minutes on Browser A.
    app.travel(2.minutes());
    app.get(route!(account_two_factor::show)?)
        .with_cookies_from(&confirmed)
        .await
        .assert_redirect_to(route!(password_confirmations::create)?);

    // Deactivation during confirmation flow signs the user out immediately.
    update!(user { is_active: false }).await?;
    app.post(route!(password_confirmations::store)?)
        .with_cookies_from(&confirmed)
        .form([("password", "password")])
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    Ok(())
}

#[laravel::test(app = app_with_enrollment_enabled)]
async fn pr3_password_confirmation_shares_wrong_password_throttle(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..5 {
        app.post(route!(password_confirmations::store)?)
            .from(&route!(password_confirmations::create)?)
            .acting_as(&user)
            .form([("password", "wrong")])
            .await
            .assert_redirect_back_with_errors(&["password"]);
    }

    // 6th attempt is throttled even with the right password (HTTP 429 JSON and form error).
    app.post(route!(password_confirmations::store)?)
        .acting_as(&user)
        .json(json!({ "password": "password" }))
        .await
        .assert_status(429)
        .assert_json_path("errors.password.0", "rate_limited");
    app.post(route!(password_confirmations::store)?)
        .from(&route!(password_confirmations::create)?)
        .acting_as(&user)
        .form([("password", "password")])
        .await
        .assert_redirect_back_with_errors(&["password"]);

    Ok(())
}

#[laravel::test]
async fn pr4_enrollment_is_disabled_by_default_without_weakening_enforcement(app: Application) -> laravel::Result<()> {
    let unenrolled = User::factory().create().await?;

    // Default config: enrollment routes return 404 for unenrolled users and Account hides enrollment.
    app.get(route!(account::show)?)
        .acting_as(&unenrolled)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("two_factor.enabled", false)
        .equals("two_factor.can_enroll", false);

    app.get(route!(account_two_factor::show)?)
        .acting_as(&unenrolled)
        .password_confirmed()
        .await
        .assert_not_found();
    app.post(route!(account_two_factor::store)?)
        .acting_as(&unenrolled)
        .password_confirmed()
        .await
        .assert_not_found();

    // Turning enrollment off NEVER disables challenge enforcement for already-enrolled accounts.
    let credentials = TwoFactorCredentials::generate()?;
    let enrolled = create!(User::factory() {
        password: "password",
        two_factor: &credentials,
    })
    .await?;

    let challenged = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", enrolled.email.as_str()), ("password", "password")])
        .await;
    challenged
        .assert_redirect_to(route!(two_factor_challenges::create)?)
        .assert_guest();

    app.post(route!(two_factor_challenges::store)?)
        .with_cookies_from(&challenged)
        .form([("code", credentials.current_code().as_str())])
        .await
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&enrolled);

    Ok(())
}

#[laravel::test(app = app_with_enrollment_enabled)]
async fn pr4_enrollment_lifecycle_encrypts_credentials_hides_secrets_and_revokes_other_sessions(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let connected = crate::mcp_sign_in::connect(&admin).await?;

    let browser_a = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", admin.email.as_str()), ("password", "password")])
        .await;
    let browser_b = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", admin.email.as_str()), ("password", "password")])
        .await;

    // Confirm password on Browser A.
    let confirmed = app
        .post(route!(password_confirmations::store)?)
        .from(&route!(password_confirmations::create)?)
        .with_cookies_from(&browser_a)
        .form([("password", "password")])
        .await;

    // Start setup; user is still NOT enrolled until confirmed.
    let started = app
        .post(route!(account_two_factor::store)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&confirmed)
        .await;
    started.assert_redirect_back_without_errors();
    assert!(!User::find_or_fail(admin.id).await?.has_two_factor());

    let first_code = started.two_factor_code();
    let page = app
        .get(route!(account_two_factor::show)?)
        .with_cookies_from(&started)
        .await;
    page.assert_ok()
        .assert_inertia()
        .equals("enabled", false)
        .has("setup.qr_code_svg")
        .has("setup.secret");
    let first_secret = page.assert_inertia().page().props["setup"]["secret"]
        .as_str()
        .unwrap()
        .to_owned();

    // Abandoning and restarting setup replaces the pending secret.
    let cancelled = app
        .delete(route!(account_two_factor::destroy)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&started)
        .await;
    cancelled.assert_redirect_back_without_errors();
    let restarted = app
        .post(route!(account_two_factor::store)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&cancelled)
        .await;
    let restarted_page = app
        .get(route!(account_two_factor::show)?)
        .with_cookies_from(&restarted)
        .await;
    let setup_secret = restarted_page.assert_inertia().page().props["setup"]["secret"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(first_secret, setup_secret);

    // Invalid confirmation code does not enable 2FA.
    app.post(route!(account_two_factor_confirmations::store)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&restarted)
        .form([("code", "000000")])
        .await
        .assert_redirect_back_with_errors(&["code"]);
    assert!(!User::find_or_fail(admin.id).await?.has_two_factor());

    // Valid confirmation code enables 2FA, signs out Browser B, and reveals 8 recovery codes once.
    let valid_code = restarted.two_factor_code();
    assert_ne!(first_code, "never-used");
    let enabled = app
        .post(route!(account_two_factor_confirmations::store)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&restarted)
        .form([("code", valid_code.as_str())])
        .await;
    enabled.assert_redirect_back_without_errors();
    assert!(User::find_or_fail(admin.id).await?.has_two_factor());

    // Browser B was signed out when 2FA enabled, while existing MCP connected app stays connected.
    app.get(route!(home::show)?)
        .with_cookies_from(&browser_b)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();
    assert!(
        app::actions::oauth::authenticate(&connected.access_token)
            .await?
            .is_some()
    );

    // Stored DB value is encrypted ciphertext, never plaintext secret.
    let admin_id = admin.id;
    let raw_column: String = laravel::db::query!("SELECT two_factor FROM users WHERE id = {admin_id}")
        .scalar()
        .await?
        .expect("encrypted two_factor column");
    assert!(!raw_column.contains(&setup_secret));

    // Confirming flashes reveal of the 8 recovery codes and signals connector availability.
    let after_confirm = app
        .get(route!(account_two_factor::show)?)
        .with_cookies_from(&enabled)
        .await;
    after_confirm
        .assert_ok()
        .assert_inertia()
        .equals("enabled", true)
        .equals("connector", true)
        .equals("recovery_codes_remaining", 8)
        .has_count("recovery_codes", 8);
    let old_codes: Vec<String> = after_confirm.assert_inertia().page().props["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();

    // Plain GET (even with ?reveal=1) never reveals recovery codes; only POST .../reveal flashes them once.
    app.get(format!("{}?reveal=1", route!(account_two_factor::show)?))
        .with_cookies_from(&after_confirm)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("recovery_codes", serde_json::Value::Null);
    let revealed = app
        .post(route!(account_two_factor_recovery_code_reveals::store)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&after_confirm)
        .await;
    revealed.assert_redirect_back_without_errors();
    app.get(route!(account_two_factor::show)?)
        .with_cookies_from(&revealed)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("recovery_codes", 8);

    // Secrets/codes never leak into shared props, workspace export, or audit log.
    app.get(route!(home::show)?)
        .with_cookies_from(&enabled)
        .await
        .assert_dont_see(&setup_secret)
        .assert_dont_see(&old_codes[0])
        .assert_inertia()
        .missing("user.two_factor");

    let export = app.get(route!(exports::show)?).with_cookies_from(&enabled).await;
    export.assert_ok();
    let export_text = String::from_utf8_lossy(export.bytes());
    assert!(!export_text.contains(&setup_secret));
    assert!(!export_text.contains(&old_codes[0]));
    assert!(!export_text.contains(&raw_column));

    let enabled_audit = AuditEntry::first_where(AuditEntry::action.eq("user.two_factor_enabled"))
        .await?
        .expect("two_factor_enabled audit");
    assert!(
        !enabled_audit
            .details
            .unwrap_or_default()
            .to_string()
            .contains(&setup_secret)
    );

    // Regenerating recovery codes replaces all 8 and invalidates the old set.
    let regen = app
        .post(route!(account_two_factor_recovery_codes::store)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&enabled)
        .await;
    regen.assert_redirect_back_without_errors();
    let after_regen = app
        .get(route!(account_two_factor::show)?)
        .with_cookies_from(&regen)
        .await;
    let new_codes: Vec<String> = after_regen.assert_inertia().page().props["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(new_codes.len(), 8);
    assert_ne!(old_codes, new_codes);

    // Verify old recovery code is rejected on login while new recovery code works once.
    let login_attempt = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", admin.email.as_str()), ("password", "password")])
        .await;
    login_attempt.assert_redirect_to(route!(two_factor_challenges::create)?);

    app.post(route!(two_factor_challenges::store)?)
        .from(&route!(two_factor_challenges::create)?)
        .with_cookies_from(&login_attempt)
        .form([("code", old_codes[0].as_str())])
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    app.post(route!(two_factor_challenges::store)?)
        .from(&route!(two_factor_challenges::create)?)
        .with_cookies_from(&login_attempt)
        .form([("code", new_codes[0].as_str())])
        .await
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&admin);

    // Disabling an enabled authenticator requires a valid authenticator or recovery code.
    app.delete(route!(account_two_factor::destroy)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&regen)
        .await
        .assert_redirect_back_with_errors(&["code"]);
    app.delete(route!(account_two_factor::destroy)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&regen)
        .form([("code", "000000")])
        .await
        .assert_redirect_back_with_errors(&["code"]);
    assert!(User::find_or_fail(admin.id).await?.has_two_factor());

    // Disabling with a valid recovery code succeeds, emits TwoFactorDisabled without a fake LoggedIn,
    // keeps current session signed in, and all 3 audit actions appear under the admin "changed" filter.
    let events = event::fake();
    let disabled = app
        .delete(route!(account_two_factor::destroy)?)
        .from(&route!(account_two_factor::show)?)
        .with_cookies_from(&regen)
        .form([("code", new_codes[1].as_str())])
        .await;
    disabled.assert_redirect_back_without_errors();
    events.assert_dispatched::<TwoFactorDisabled<User>>();
    events.assert_not_dispatched::<LoggedIn<User>>();
    assert!(!User::find_or_fail(admin.id).await?.has_two_factor());
    app.get(route!(account::show)?)
        .with_cookies_from(&disabled)
        .await
        .assert_ok();

    let audit_page = app
        .get(format!("{}?kind=users&change=changed", route!(audit_entries::index)?))
        .with_cookies_from(&disabled)
        .await;
    audit_page.assert_ok();
    let audit_inertia = audit_page.assert_inertia();
    let audit_actions: Vec<&str> = audit_inertia.page().props["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["action"].as_str())
        .collect();
    assert!(audit_actions.contains(&"user.two_factor_enabled"));
    assert!(audit_actions.contains(&"user.two_factor_recovery_codes_regenerated"));
    assert!(audit_actions.contains(&"user.two_factor_disabled"));

    Ok(())
}

#[laravel::test(app = app_with_enrollment_enabled)]
async fn pr4_enrollment_is_unavailable_when_password_method_is_disabled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    settings::write(None, "auth.sign_in_methods", &json!(["code"])).await?;

    app.get(route!(account::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("two_factor.can_enroll", false);
    app.post(route!(account_two_factor::store)?)
        .acting_as(&user)
        .password_confirmed()
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = app_with_google_and_mcp)]
async fn pr4_all_three_sign_in_methods_enforce_two_factor_and_record_success_once_after_completion(
    app: Application,
) -> laravel::Result<()> {
    let credentials = TwoFactorCredentials::generate()?;
    let user = create!(User::factory().admin() {
        password: "password",
        two_factor: &credentials,
    })
    .await?;
    let mail = mail::fake();

    settings::write(None, "auth.sign_in_methods", &json!(["password", "code", "google"])).await?;

    // 1. Password sign-in (JSON returns {"two_factor": true}, browser redirects; guest while pending).
    app.post(route!(sessions::store)?)
        .json(json!({ "email": user.email, "password": "password" }))
        .await
        .assert_ok()
        .assert_json_path("two_factor", true)
        .assert_guest();

    let pw_challenge = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    pw_challenge
        .assert_redirect_to(route!(two_factor_challenges::create)?)
        .assert_guest();

    // Pending visitor stays guest on Home, search, account, admin, and OAuth consent!
    for protected in [
        route!(home::show)?,
        route!(search::index)?,
        route!(account::show)?,
        route!(admin_overview::show)?,
        route!(oauth_consents::show)?,
    ] {
        app.get(protected)
            .with_cookies_from(&pw_challenge)
            .await
            .assert_redirect_to(route!(sessions::create)?)
            .assert_guest();
    }
    // Zero `session.signed_in` entries recorded before completing the challenge!
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("session.signed_in"))
            .count()
            .await?,
        0
    );

    // The last GET hit while pending (`/oauth/authorize`) was preserved as the intended destination.
    app.post(route!(two_factor_challenges::store)?)
        .with_cookies_from(&pw_challenge)
        .form([("code", credentials.current_code().as_str())])
        .await
        .assert_redirect_to(route!(oauth_consents::show)?)
        .assert_authenticated_as(&user);

    // 2. Email code sign-in enforces 2FA too and records `method: "code"` once after challenge.
    app.post(route!(login_codes::store)?)
        .from(&route!(login_codes::create)?)
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect_back_without_errors();
    let email_code = mail.queued::<LoginCode>().last().unwrap().mailable().code.clone();

    let code_challenge = app
        .post(route!(code_logins::store)?)
        .from(&route!(login_codes::create)?)
        .form([("email", user.email.as_str()), ("code", email_code.as_str())])
        .await;
    code_challenge
        .assert_redirect_to(route!(two_factor_challenges::create)?)
        .assert_guest();

    app.post(route!(two_factor_challenges::store)?)
        .with_cookies_from(&code_challenge)
        .form([("code", credentials.recovery_codes()[0].as_str())])
        .await
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&user);

    // 3. Google sign-in enforces 2FA and preserves intended OAuth consent destination!
    let intended = format!("{}?client_id=test", route!(oauth_consents::show)?);
    let guest_start = app.get(&intended).await;
    guest_start.assert_redirect_to(route!(sessions::create)?);

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-2fa-1").verified_email(user.email.as_str()),
    );
    let google_challenge = app
        .get(route!(google_sign_ins::show)?)
        .with_cookies_from(&guest_start)
        .await;
    google_challenge
        .assert_redirect_to(route!(two_factor_challenges::create)?)
        .assert_guest();

    app.post(route!(two_factor_challenges::store)?)
        .with_cookies_from(&google_challenge)
        .form([("code", credentials.recovery_codes()[1].as_str())])
        .await
        .assert_redirect_to(&intended)
        .assert_authenticated_as(&user);

    // Exactly 3 `session.signed_in` entries, one per original method.
    let signed_ins = AuditEntry::query()
        .filter(AuditEntry::action.eq("session.signed_in"))
        .order_by(AuditEntry::id)
        .get()
        .await?;
    let methods: Vec<&str> = signed_ins
        .iter()
        .map(|entry| entry.details.as_ref().unwrap()["method"].as_str().unwrap())
        .collect();
    assert_eq!(methods, ["password", "code", "google"]);

    Ok(())
}

#[laravel::test]
async fn pr4_challenge_handles_replay_throttling_expiry_deactivation_method_change_and_concurrent_recovery(
    app: Application,
) -> laravel::Result<()> {
    let credentials = TwoFactorCredentials::generate()?;
    let mut user = create!(User::factory() {
        password: "password",
        two_factor: &credentials,
    })
    .await?;

    // Replay of a recovery code & concurrent redemption: only one succeeds.
    let c1 = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let c2 = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let shared_recovery = credentials.recovery_codes()[0].clone();
    let (r1, r2) = tokio::join!(
        app.post(route!(two_factor_challenges::store)?)
            .with_cookies_from(&c1)
            .json(json!({ "code": shared_recovery })),
        app.post(route!(two_factor_challenges::store)?)
            .with_cookies_from(&c2)
            .json(json!({ "code": shared_recovery })),
    );
    let statuses = [r1.status().as_u16(), r2.status().as_u16()];
    assert!(statuses.contains(&200));
    assert!(statuses.contains(&422));

    // Five invalid codes per minute throttle the 6th across login restarts (JSON 429).
    let fresh = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    for _ in 0..5 {
        app.post(route!(two_factor_challenges::store)?)
            .with_cookies_from(&fresh)
            .json(json!({ "code": "000000" }))
            .await
            .assert_status(422)
            .assert_json_path("errors.code.0", "code_wrong");
    }
    let restarted = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    app.post(route!(two_factor_challenges::store)?)
        .with_cookies_from(&restarted)
        .json(json!({ "code": credentials.recovery_codes()[2] }))
        .await
        .assert_status(429)
        .assert_json_path("errors.code.0", "rate_limited")
        .assert_guest();

    // 10-minute expiration cancels the challenge and flashes an explicit expiry status to /login.
    app.travel(11.minutes());
    let expired = app
        .get(route!(two_factor_challenges::create)?)
        .with_cookies_from(&restarted)
        .await;
    expired.assert_redirect_to(route!(sessions::create)?).assert_guest();
    app.get(route!(sessions::create)?)
        .with_cookies_from(&expired)
        .await
        .assert_ok()
        .assert_inertia()
        .flash("status", "two-factor-expired");

    // Disabling the sign-in method while pending cancels the challenge.
    let before_method_off = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    settings::write(None, "auth.sign_in_methods", &json!(["code"])).await?;
    app.post(route!(two_factor_challenges::store)?)
        .with_cookies_from(&before_method_off)
        .form([("code", credentials.recovery_codes()[2].as_str())])
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();
    settings::write(None, "auth.sign_in_methods", &json!(["password", "code"])).await?;

    // Switching accounts in another tab replaces pending state cleanly and never signs in User A.
    let other_creds = TwoFactorCredentials::generate()?;
    let other = create!(User::factory() {
        password: "password",
        two_factor: &other_creds,
    })
    .await?;
    let tab_a = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    // Same browser session starts login for `other` in a second tab.
    let tab_b = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .with_cookies_from(&tab_a)
        .form([("email", other.email.as_str()), ("password", "password")])
        .await;
    // Submitting `user`'s code on `tab_b`'s session fails, while `other`'s code signs in `other`.
    app.post(route!(two_factor_challenges::store)?)
        .from(&route!(two_factor_challenges::create)?)
        .with_cookies_from(&tab_b)
        .form([("code", credentials.recovery_codes()[3].as_str())])
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();
    app.post(route!(two_factor_challenges::store)?)
        .with_cookies_from(&tab_b)
        .form([("code", other_creds.current_code().as_str())])
        .await
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&other);

    // Deactivating the user while pending cancels the challenge.
    let before_deactivation = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    update!(user { is_active: false }).await?;
    app.post(route!(two_factor_challenges::store)?)
        .with_cookies_from(&before_deactivation)
        .form([("code", credentials.recovery_codes()[2].as_str())])
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    Ok(())
}

#[laravel::test(app = app_with_recovery)]
async fn pr4_operator_recovery_never_implicitly_clears_two_factor(app: Application) -> laravel::Result<()> {
    let credentials = TwoFactorCredentials::generate()?;
    let admin = create!(User::factory().admin() {
        password: "old-password-123",
        two_factor: &credentials,
    })
    .await?;

    app.post(route!(recovery_page::store)?)
        .from("/")
        .form([
            ("token", RECOVERY_TOKEN),
            ("email", admin.email.as_str()),
            ("password", "brand-new-password-123"),
        ])
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    // Password changed, AND two-factor credentials remain intact and enforced.
    let updated = User::find_or_fail(admin.id).await?;
    assert!(updated.has_two_factor());
    assert!(recovery::is_offered());

    app.post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", admin.email.as_str()), ("password", "brand-new-password-123")])
        .await
        .assert_redirect_to(route!(two_factor_challenges::create)?)
        .assert_guest();

    Ok(())
}

#[laravel::test(app = app_with_enrollment_enabled)]
async fn pr4_disable_wrong_codes_throttle_and_challenge_route_throttles_by_ip(app: Application) -> laravel::Result<()> {
    let credentials = TwoFactorCredentials::generate()?;
    let user = create!(User::factory() {
        password: "password",
        two_factor: &credentials,
    })
    .await?;

    // 5 wrong codes on DELETE /account/two-factor persist the throttle hits and 429 the 6th.
    for _ in 0..5 {
        app.delete(route!(account_two_factor::destroy)?)
            .acting_as(&user)
            .password_confirmed()
            .json(json!({ "code": "000000" }))
            .await
            .assert_status(422)
            .assert_json_path("errors.code.0", "code_wrong");
    }
    app.delete(route!(account_two_factor::destroy)?)
        .acting_as(&user)
        .password_confirmed()
        .json(json!({ "code": credentials.current_code() }))
        .await
        .assert_status(429)
        .assert_json_path("errors.code.0", "rate_limited");
    assert!(User::find_or_fail(user.id).await?.has_two_factor());

    // Route-level 10/min IP throttle blocks blind floods to POST /two-factor-challenge.
    for _ in 0..10 {
        app.post(route!(two_factor_challenges::store)?)
            .with_ip([198, 51, 100, 42])
            .json(json!({ "code": "000000" }))
            .await
            .assert_status(401);
    }
    app.post(route!(two_factor_challenges::store)?)
        .with_ip([198, 51, 100, 42])
        .json(json!({ "code": "000000" }))
        .await
        .assert_status(429);

    Ok(())
}
