//! SeaORM migrations for the `products-search` example application.
//!
//! - [`Migrator`] runs the initial table + tenant-partitioned, partial,
//!   vector-enabled ParadeDB index migration.
//! - [`ConcurrentRebuildMigrator`] additionally runs the zero-downtime
//!   non-transactional concurrent rebuild migration (`products_search_idx` ->
//!   `products_search_idx_v2`), including `INVALID` leftover cleanup.

pub mod m20261228_000001_create_products_and_search_index;
pub mod m20261228_000002_concurrent_rebuild_products_search_index;

use sea_orm_migration::prelude::*;
use sea_orm_paradedb::indexing::{
    ParadeDbField, ParadeDbIndex, ParadeDbIndexCreateStatement, VectorField, VectorMetric,
};
use sea_orm_paradedb::tokenizer::{LiteralOptions, SimpleOptions, Tokenizer};

/// Table and column identifiers shared by the ParadeDB index migrations.
#[derive(DeriveIden)]
pub enum Products {
    /// `products` table.
    Table,
    /// Primary key `id`.
    Id,
    /// Tenant partition key `org_id`.
    OrgId,
    /// Product `title`.
    Title,
    /// Product `description`.
    Description,
    /// Product `category`.
    Category,
    /// 8-dimensional pgvector `embedding`.
    Embedding,
    /// Soft-delete timestamp `deleted_at`.
    DeletedAt,
}

/// Builds the shared tenant-partitioned, partial, vector-enabled ParadeDB
/// index specification used by both the initial migration and the concurrent
/// rebuild migration so tokenizers, partitioning, and predicates never drift.
pub fn build_products_index(name: &str) -> ParadeDbIndexCreateStatement {
    ParadeDbIndex::create(name)
        .on(Products::Table)
        .key(Products::Id)
        .field(ParadeDbField::col(Products::OrgId))
        .field(
            ParadeDbField::col(Products::Title).with_tokenizer(Tokenizer::simple(
                SimpleOptions::default().stemmer("english").pnorms(true),
            )),
        )
        .field(
            ParadeDbField::col(Products::Category)
                .with_tokenizer(Tokenizer::literal(LiteralOptions::default())),
        )
        .field(
            ParadeDbField::col(Products::Description).with_tokenizer(Tokenizer::simple(
                SimpleOptions::default().stemmer("english").pnorms(true),
            )),
        )
        .vector(VectorField::pgvector_col(
            Products::Embedding,
            VectorMetric::Cosine,
        ))
        .partition_by([Products::OrgId])
        .allow_scalar_partition()
        .target_segment_count(16)
        .and_where(Expr::col(Products::DeletedAt).is_null())
}

/// Primary migrator creating the `products` table and `products_search_idx`.
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![Box::new(
            m20261228_000001_create_products_and_search_index::Migration,
        )]
    }
}

/// Full migrator including the non-transactional concurrent index rebuild
/// (`products_search_idx` -> `products_search_idx_v2`).
pub struct ConcurrentRebuildMigrator;

#[async_trait::async_trait]
impl MigratorTrait for ConcurrentRebuildMigrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261228_000001_create_products_and_search_index::Migration),
            Box::new(m20261228_000002_concurrent_rebuild_products_search_index::ConcurrentRebuild),
        ]
    }
}
