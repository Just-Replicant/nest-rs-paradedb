#![allow(missing_docs)] // #[operations] macro emits undocumented GraphQL registration structs
//! GraphQL resolver exposing the exact same search DTOs and security
//! boundaries as the HTTP controller.

use std::sync::Arc;

use nest_rs::authz::Read;
use nest_rs::graphql::{operations, resolver};
use nest_rs::seaorm::ServiceError;
use nest_rs_paradedb::dto::{HybridQuery, NearestQuery, SearchPage, SearchQuery, SimilarQuery};

use crate::authz::AuthzGuard;
use crate::products::entity::{self, Product};
use crate::products::search_service::ProductsSearchService;

/// GraphQL query resolver for product search operations.
#[resolver]
#[use_guards(AuthzGuard)]
pub struct ProductsSearchResolver {
    #[inject]
    search: Arc<ProductsSearchService>,
}

#[operations]
impl ProductsSearchResolver {
    /// Lexical search with snippets and optional terms facets.
    #[query]
    #[authorize(Read, entity::Entity)]
    pub async fn product_search(
        &self,
        query: SearchQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.search(query).await
    }

    /// Vector nearest-neighbor search over 8-dimensional embeddings.
    #[query]
    #[authorize(Read, entity::Entity)]
    pub async fn product_nearest(
        &self,
        query: NearestQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.nearest(query).await
    }

    /// Hybrid RRF search combining lexical BM25 and cosine vector similarity.
    #[query]
    #[authorize(Read, entity::Entity)]
    pub async fn product_hybrid(
        &self,
        query: HybridQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.hybrid(query).await
    }

    /// More Like This search gated by reference product visibility.
    #[query]
    #[authorize(Read, entity::Entity)]
    pub async fn product_similar(
        &self,
        query: SimilarQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.similar(query).await
    }
}
