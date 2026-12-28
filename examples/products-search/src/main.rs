//! Binary entrypoint for the `products-search` NestRS + ParadeDB example app.
//!
//! # Environment
//!
//! - `NESTRS_SEAORM__URL` (or `DATABASE_URL`): PostgreSQL 18 / ParadeDB
//!   connection string, e.g. `postgres://postgres:postgres@127.0.0.1:5432/postgres`.
//! - `NESTRS_HTTP__PORT`: HTTP listen port (defaults to NestRS's HTTP config).
//! - `RUN_MIGRATIONS`: set to `1` / `true` to run the ParadeDB schema & index
//!   migrations on startup.
//! - `SEED_DEMO_DATA`: set to `1` / `true` to insert idempotent two-tenant
//!   demo products on startup.

use nest_rs::core::App;
use nest_rs::seaorm::sea_orm::DatabaseConnection;
use products_search::migration::Migrator;
use products_search::module::ApiModule;
use products_search::seed::seed_products;
use sea_orm_migration::MigratorTrait;

fn env_flag(name: &str) -> bool {
    matches!(
        std::env::var(name).ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes" | "YES")
    )
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let app = App::builder().module::<ApiModule>().build().await?;

    if env_flag("RUN_MIGRATIONS") || env_flag("SEED_DEMO_DATA") {
        let db = app
            .container()
            .get::<DatabaseConnection>()
            .ok_or_else(|| anyhow::anyhow!("DatabaseConnection not registered in ApiModule"))?;
        if env_flag("RUN_MIGRATIONS") {
            Migrator::up(db.as_ref(), None).await?;
        }
        if env_flag("SEED_DEMO_DATA") {
            seed_products(db.as_ref()).await?;
        }
    }

    app.run().await?;
    Ok(())
}
