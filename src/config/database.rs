use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    // The framework falls back to a `postgres` connection when DB_CONNECTION is unset...
    database.default = env.get("DB_CONNECTION").unwrap_or_else(|| "sqlite".into());
    database
        .add_connection(
            "sqlite",
            ConnectionConfig::new("sqlite://storage/app/database.sqlite?mode=rwc&journal_mode=wal&synchronous=normal"),
        )
        .apply_env(env);

    database
}
