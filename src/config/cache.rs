use laravel::config::cache::{Cache, StoreConfig};
use laravel::config::{self, Env};

/// `CACHE_STORE=redis_failover` reads and writes Redis, and falls back to the database while Redis
/// is down so sign-in keeps working. Locks never fail over.
#[config::section]
fn cache(env: &Env) -> Cache {
    let mut cache = Cache::from_env(env);

    cache.add_store("redis_failover", StoreConfig::failover(["redis", "database"]));

    cache
}
