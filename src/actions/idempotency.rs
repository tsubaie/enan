use laravel::db::{self, Builder, values};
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
    let edit = Edit::of(request)?;

    db::transaction(async |_| {
        if edit.is_first(user, record).await? {
            return work().await;
        }

        edit.made(user).await.map(drop)
    })
    .await
}

/// MOBILE-B31: the same for a request that makes a record. The work gives the ID of what it made, and the same
/// request sent again gets that ID.
pub async fn once_created(
    user: &User,
    request: &Request,
    work: impl AsyncFnOnce() -> laravel::Result<Uuid>,
) -> laravel::Result<Uuid> {
    let edit = Edit::of(request)?;

    db::transaction(async |_| {
        // Nothing outside this transaction sees the key before it names the record.
        if !edit.is_first(user, Uuid::nil()).await? {
            return Ok(edit.made(user).await?.record_id);
        }

        let record = work().await?;
        edit.saved(user).update().record_id(record).await?;

        Ok(record)
    })
    .await
}

/// A request by the ID that the phone gave it, and what was in it.
struct Edit {
    key: Uuid,
    digest: String,
}

impl Edit {
    fn of(request: &Request) -> laravel::Result<Self> {
        let Some(key) = request.header(HEADER).and_then(|key| Uuid::parse_str(key).ok()) else {
            invalid!(idempotency_key => "required");
        };
        let mut sent = format!("{} {}\n", request.method(), request.uri()).into_bytes();
        sent.extend_from_slice(request.content().map_or(&[][..], |body| body));

        Ok(Self {
            key,
            digest: sha256(sent),
        })
    }

    /// Writes the key, unless it is there already.
    async fn is_first(&self, user: &User, record: Uuid) -> laravel::Result<bool> {
        let now = laravel::now().timestamp();
        let written = db::table("idempotency_keys")
            .insert_or_ignore([values! {
                id: str::uuid7(),
                user_id: user.id,
                key: self.key,
                digest: &self.digest,
                record_id: record,
                created_at: now,
                updated_at: now,
            }])
            .await?;

        Ok(written > 0)
    }

    /// What the key was first used for, which has to be this same request.
    async fn made(&self, user: &User) -> laravel::Result<IdempotencyKey> {
        let made = self.saved(user).first_or_fail().await?;
        if made.digest != self.digest {
            invalid!(idempotency_key => "reused");
        }

        Ok(made)
    }

    fn saved(&self, user: &User) -> Builder<IdempotencyKey> {
        IdempotencyKey::query().filter(IdempotencyKey::user_id.eq(user.id) & IdempotencyKey::key.eq(self.key))
    }
}

/// MOBILE-B20: the nightly clean-up.
pub async fn prune() -> laravel::Result<()> {
    IdempotencyKey::query()
        .filter(IdempotencyKey::created_at.lt(laravel::now().timestamp() - (KEPT_DAYS * 24).hours()))
        .delete()
        .await?;

    Ok(())
}
