//! Initial migration creating `pg_search`, `vector`, the `products` table
//! with `embedding vector(8)` and `deleted_at`, and the tenant-partitioned,
//! partial ParadeDB index `products_search_idx`.

use sea_orm_migration::prelude::*;
use sea_orm_paradedb::migration::{ParadeDbSchemaManagerExt, ensure_pg_search_ready};

use crate::migration::build_products_index;
use crate::products::PRODUCTS_SEARCH_INDEX;

/// Creates the `products` schema and `products_search_idx`.
pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261228_000001_create_products_and_search_index"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_pg_search_extension().await?;
        ensure_pg_search_ready(manager.get_connection()).await?;
        manager
            .get_connection()
            .execute_unprepared("CREATE EXTENSION IF NOT EXISTS vector")
            .await?;

        manager
            .get_connection()
            .execute_unprepared(
                r#"
                CREATE TABLE IF NOT EXISTS products (
                    id UUID PRIMARY KEY,
                    org_id UUID NOT NULL,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL,
                    category TEXT NOT NULL,
                    internal_cost INTEGER NOT NULL,
                    embedding vector(8) NOT NULL,
                    deleted_at TIMESTAMPTZ NULL
                );
                "#,
            )
            .await?;

        // Because this index pairs a vector field with `partition_by([OrgId])`,
        // `create_paradedb_index` enables `paradedb.vector_allow_scalar_partition`
        // for the index build and resets it afterwards.
        let idx = build_products_index(PRODUCTS_SEARCH_INDEX).if_not_exists();
        manager.create_paradedb_index(idx).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_paradedb_index(PRODUCTS_SEARCH_INDEX, true)
            .await?;
        manager
            .get_connection()
            .execute_unprepared("DROP TABLE IF EXISTS products")
            .await?;
        Ok(())
    }
}
