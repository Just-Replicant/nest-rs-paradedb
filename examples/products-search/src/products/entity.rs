#![allow(missing_docs)] // #[expose] macro emits undocumented sibling wire/GraphQL items
//! Product SeaORM entity with `#[expose(..., graphql, soft_delete)]`,
//! 8-dimensional pgvector embedding, hidden internal fields, and
//! `nest-rs-paradedb` tenant/snippet/facet/vector traits.

use nest_rs::seaorm::expose;
use nest_rs_paradedb::{
    SearchError, SearchTenant, SearchVector, SearchableColumn, SearchableFacet,
};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Value;
use sea_orm_paradedb::indexing::VectorMetric;

/// Products table model.
///
/// `embedding`, `internal_cost`, and `deleted_at` omit `#[expose]`, so they
/// are never serialized on the HTTP or GraphQL wire (`Product`).
#[expose(name = "Product", graphql, soft_delete)]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "products")]
pub struct Model {
    /// Primary key (UUID v7 / v4).
    #[sea_orm(primary_key, auto_increment = false)]
    #[expose]
    pub id: Uuid,
    /// Tenant / organization partition key (`partition_by([OrgId])`).
    #[expose]
    pub org_id: Uuid,
    /// Product title (indexed with English simple tokenizer + pnorms).
    #[expose]
    pub title: String,
    /// Product description (indexed with English simple tokenizer + pnorms).
    #[expose]
    pub description: String,
    /// Product category (indexed with literal tokenizer for exact terms facets).
    #[expose]
    pub category: String,
    /// 8-dimensional semantic embedding (`vector(8)`), kept off the wire.
    #[sea_orm(column_type = "Vector(Some(8))")]
    pub embedding: PgVector,
    /// Internal cost in cents, kept strictly off the wire.
    pub internal_cost: i32,
    /// Soft-delete timestamp; partial BM25 index covers `deleted_at IS NULL`.
    pub deleted_at: Option<DateTimeWithTimeZone>,
}

/// SeaORM relations for `products` (none in this standalone example).
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl SearchableColumn<Entity> for Column {
    fn is_snippet_safe(self) -> bool {
        matches!(self, Column::Title | Column::Description)
    }
}

impl SearchableFacet<Entity> for Entity {
    fn is_facet_safe(field: &str) -> bool {
        matches!(field, "category")
    }
}

impl SearchTenant<Entity> for Entity {
    fn tenant_column() -> Column {
        Column::OrgId
    }

    fn tenant_id() -> Result<Value, SearchError> {
        crate::authn::current_org_id()
            .map(|id| Value::Uuid(Some(id)))
            .ok_or(SearchError::MissingTenant)
    }

    fn job_tenant() -> Result<Value, SearchError> {
        crate::jobs::current_job_org_id()
            .map(|id| Value::Uuid(Some(id)))
            .ok_or(SearchError::MissingJobTenant)
    }
}

impl SearchVector<Entity> for Entity {
    fn vector_column() -> Column {
        Column::Embedding
    }

    fn dimensions() -> usize {
        8
    }

    fn metric() -> VectorMetric {
        VectorMetric::Cosine
    }
}
