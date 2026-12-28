//! Application search service demonstrating both Path A (`RepoParadeDbExt`)
//! and Path B (`ScopedSearch`) on the ambient NestRS SeaORM unit of work.

use nest_rs::authz::Action;
use nest_rs::core::injectable;
use nest_rs::seaorm::{Repo, ServiceError, clamp_page_size, live_condition};
use nest_rs_paradedb::dto::{HybridQuery, NearestQuery, SearchPage, SearchQuery, SimilarQuery};
use nest_rs_paradedb::{DEFAULT_HYBRID_BRANCH_LIMIT, RepoParadeDbExt, ScopedSearch, SearchTenant};
use sea_orm::ColumnTrait;
use sea_orm::sea_query::SimpleExpr;
use sea_orm_paradedb::prelude::*;
use sea_orm_paradedb::search::SnippetOptions;

use crate::products::entity::{self, Product};

/// Injectable service exposing Path A lexical filtering and Path B scoped
/// lexical, vector nearest-neighbor, hybrid RRF, and More Like This searches.
#[injectable]
#[derive(Default)]
pub struct ProductsSearchService;

impl ProductsSearchService {
    fn page_limit(limit: Option<u32>) -> u64 {
        clamp_page_size(u64::from(limit.unwrap_or(20)))
    }

    fn page_offset(offset: Option<u32>) -> u64 {
        u64::from(offset.unwrap_or(0)).min(1000)
    }

    fn tenant_eq() -> Result<SimpleExpr, ServiceError> {
        let tenant = entity::Entity::tenant_id().map_err(ServiceError::from)?;
        Ok(entity::Column::OrgId.eq(tenant))
    }

    /// Path A: lexical filter on `RepoSelect`.
    ///
    /// `Repo::scoped(Action::Read)` applies Ability and SoftDeletable automatically.
    /// Repeating `live_condition` and `tenant_eq` keeps the partial, tenant-partitioned
    /// ParadeDB index eligible for partition pruning, and `all_wire()` maps models
    /// into `Product` before returning.
    pub async fn filter_by_text(&self, q: &str) -> Result<Vec<Product>, ServiceError> {
        Repo::<entity::Entity>::scoped(Action::Read)
            .filter(entity::Column::Description.pdb_match_any(q))
            .filter(Self::tenant_eq()?)
            .filter(live_condition::<entity::Entity>())
            .limit(20)
            .all_wire()
            .await
    }

    /// Path B: BM25 lexical search with HTML-escaped allowlisted snippets,
    /// optional category filter, and optional `pdb.agg` terms facets.
    ///
    /// Scores stay omitted on the tenant wire because `products_search_idx` is
    /// a shared multi-tenant index (`TenantPrivateScores` is intentionally not
    /// implemented for `entity::Entity`).
    pub async fn search(&self, input: SearchQuery) -> Result<SearchPage<Product>, ServiceError> {
        let limit = Self::page_limit(input.limit);
        let offset = Self::page_offset(input.offset);
        let mut search = ScopedSearch::<entity::Entity>::read()
            .match_any(entity::Column::Description, &input.q)
            .with_snippet(
                entity::Column::Description,
                SnippetOptions::default().max_num_chars(140),
            )?;
        if let Some(category) = input.category.as_deref() {
            search = search.filter(entity::Column::Category.eq(category))?;
        }
        if let Some(field) = input.facet.as_deref() {
            search = search.with_terms_facet(field, 10)?;
        }
        search
            .order_by_score_desc()
            .tiebreak(entity::Column::Id)
            .limit(limit)
            .offset(offset)
            .execute_wire()
            .await
    }

    /// Path B: vector nearest-neighbor search over `products.embedding`
    /// (`vector(8)`, cosine distance) with `pdb.all()` and `NULLS LAST`.
    pub async fn nearest(&self, input: NearestQuery) -> Result<SearchPage<Product>, ServiceError> {
        ScopedSearch::<entity::Entity>::read()
            .nearest(input.embedding)?
            .tiebreak(entity::Column::Id)
            .limit(Self::page_limit(input.limit))
            .offset(Self::page_offset(input.offset))
            .execute_wire()
            .await
    }

    /// Path B: hybrid Reciprocal Rank Fusion (RRF) combining BM25 lexical and
    /// pgvector cosine Top-K branches, with outer Ability / live-row / tenant
    /// re-filtering.
    pub async fn hybrid(&self, input: HybridQuery) -> Result<SearchPage<Product>, ServiceError> {
        let lexical = ScopedSearch::<entity::Entity>::read()
            .match_any(entity::Column::Description, &input.q)
            .order_by_score_desc()
            .tiebreak(entity::Column::Id)
            .limit(DEFAULT_HYBRID_BRANCH_LIMIT);
        let vector = ScopedSearch::<entity::Entity>::read()
            .nearest(input.embedding)?
            .tiebreak(entity::Column::Id)
            .limit(DEFAULT_HYBRID_BRANCH_LIMIT);
        ScopedSearch::hybrid(lexical, vector)?
            .hybrid_k(60)?
            .hybrid_weights(1.0, 1.0)?
            .limit(Self::page_limit(input.limit))
            .offset(Self::page_offset(input.offset))
            .execute_wire()
            .await
    }

    /// Path B: More Like This by product id, gated so a soft-deleted or
    /// foreign-tenant reference id returns an empty page.
    pub async fn similar(&self, input: SimilarQuery) -> Result<SearchPage<Product>, ServiceError> {
        ScopedSearch::<entity::Entity>::read()
            .more_like_this_id(entity::Column::Id, input.id)?
            .order_by_score_desc()
            .tiebreak(entity::Column::Id)
            .limit(Self::page_limit(input.limit))
            .offset(Self::page_offset(input.offset))
            .execute_wire()
            .await
    }
}
