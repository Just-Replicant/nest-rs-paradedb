//! Non-transactional concurrent rebuild migration for `products_search_idx`.
//!
//! Drops any leftover `INVALID` `products_search_idx_v2` index left behind by a
//! previously cancelled concurrent build, creates `products_search_idx_v2`
//! concurrently with the same tenant-partitioned partial vector schema, and
//! drops the superseded `products_search_idx` concurrently.

use sea_orm_migration::prelude::*;
use sea_orm_paradedb::migration::{ParadeDbSchemaManagerExt, drop_invalid_paradedb_indexes};

use crate::migration::build_products_index;
use crate::products::{PRODUCTS_SEARCH_INDEX, PRODUCTS_SEARCH_INDEX_V2};

/// Zero-downtime concurrent index rebuild migration.
pub struct ConcurrentRebuild;

impl MigrationName for ConcurrentRebuild {
    fn name(&self) -> &str {
        "m20261228_000002_concurrent_rebuild_products_search_index"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for ConcurrentRebuild {
    /// `CREATE INDEX CONCURRENTLY` and `DROP INDEX CONCURRENTLY` cannot run
    /// inside a PostgreSQL transaction block.
    fn use_transaction(&self) -> Option<bool> {
        Some(false)
    }

    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Clean up any leftover INVALID index from an earlier cancelled rebuild.
        drop_invalid_paradedb_indexes(manager.get_connection(), PRODUCTS_SEARCH_INDEX_V2).await?;

        manager
            .create_paradedb_index_concurrently(
                build_products_index(PRODUCTS_SEARCH_INDEX_V2).concurrently(),
            )
            .await?;

        manager
            .drop_paradedb_index_concurrently(PRODUCTS_SEARCH_INDEX, true)
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_paradedb_index_concurrently(PRODUCTS_SEARCH_INDEX_V2, true)
            .await
    }
}
