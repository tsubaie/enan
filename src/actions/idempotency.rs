use laravel::db::{self, values};
use laravel::http::Request;
use laravel::str::{self, Uuid};
use laravel::time::ToSpan;
use laravel::validation::invalid;

use crate::models::{IdempotencyKey, User};
use crate::support::digest::sha256;

/// MOBILE-B20: the header with the ID that the phone gave its edit.
pub const HEADER: &str = "idempotency-key";

/// As long as a phone that nobody uses stays signed in (MOBILE-B14).
const KEPT_DAYS: i64 = 90;

/// MOBILE-B20: does the work of a request the first time it arrives, and nothing when it arrives again.
///
/// The key is written first and in the same transaction, so a second send at the same moment waits for the
/// first, and an edit that is refused leaves no key behind. The work checks its own input: what was right the
/// first time need not be right any more when it is sent again.
pub async fn once(
    user: &User,
    request: &Request,
    record: Uuid,
    work: impl AsyncFnOnce() -> laravel::Result<()>,
) -> laravel::Result<()> {
    let Some(key) = request.header(HEADER).and_then(|key| Uuid::parse_str(key).ok()) else {
        invalid!(idempotency_key => "required");
    };
    let mut sent = format!("{} {}\n", request.method(), request.uri()).into_bytes();
    sent.extend_from_slice(request.content().map_or(&[][..], |body| body));
    let digest = sha256(sent);

    db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let fresh = db::table("idempotency_keys")
            .insert_or_ignore([values! {
                id: str::uuid7(),
                user_id: user.id,
                key: key,
                digest: &digest,
                record_id: record,
                created_at: now,
                updated_at: now,
            }])
            .await?;

        if fresh > 0 {
            return work().await;
        }

        let made = IdempotencyKey::query()
            .filter(IdempotencyKey::user_id.eq(user.id) & IdempotencyKey::key.eq(key))
            .first_or_fail()
            .await?;
        if made.digest != digest {
            invalid!(idempotency_key => "reused");
        }

        Ok(())
    })
    .await
}

/// MOBILE-B20: the nightly clean-up.
pub async fn prune() -> laravel::Result<()> {
    IdempotencyKey::query()
        .filter(IdempotencyKey::created_at.lt(laravel::now().timestamp() - (KEPT_DAYS * 24).hours()))
        .delete()
        .await?;

    Ok(())
}
