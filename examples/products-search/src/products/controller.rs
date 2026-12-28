//! HTTP controller exposing Path A filter and Path B lexical, vector, hybrid,
//! and More Like This search endpoints.

use std::sync::Arc;

use nest_rs::authz::Read;
use nest_rs::http::{Json, Path, Query, controller, routes};
use nest_rs::seaorm::ServiceError;
use nest_rs_paradedb::dto::{
    HybridQuery, NearestQuery, PageQuery, SearchPage, SearchQuery, SimilarQuery,
};
use uuid::Uuid;

use crate::authn::AppAuthnGuard;
use crate::authz::AuthzGuard;
use crate::products::entity::{self, Product};
use crate::products::search_service::ProductsSearchService;

/// HTTP controller mounted at `/products`.
#[controller(path = "/products")]
#[use_guards(AppAuthnGuard, AuthzGuard)]
pub struct ProductsSearchController {
    #[inject]
    search: Arc<ProductsSearchService>,
}

#[routes]
impl ProductsSearchController {
    /// Path B lexical search with snippets and optional terms facet.
    #[get("/search")]
    #[authorize(Read, entity::Entity)]
    pub async fn search(
        &self,
        Query(query): Query<SearchQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.search(query).await?))
    }

    /// Path A `RepoSelect` lexical filter returning `Vec<Product>`.
    #[get("/filter")]
    #[authorize(Read, entity::Entity)]
    pub async fn filter(
        &self,
        Query(query): Query<SearchQuery>,
    ) -> Result<Json<Vec<Product>>, ServiceError> {
        Ok(Json(self.search.filter_by_text(&query.q).await?))
    }

    /// Path B vector nearest-neighbor search.
    #[post("/nearest")]
    #[authorize(Read, entity::Entity)]
    pub async fn nearest(
        &self,
        Json(query): Json<NearestQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.nearest(query).await?))
    }

    /// Path B hybrid RRF search combining lexical and vector branches.
    #[post("/hybrid")]
    #[authorize(Read, entity::Entity)]
    pub async fn hybrid(
        &self,
        Json(query): Json<HybridQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.hybrid(query).await?))
    }

    /// Path B More Like This search by reference product id.
    #[get("/{id}/similar")]
    #[authorize(Read, entity::Entity)]
    pub async fn similar(
        &self,
        Path(id): Path<Uuid>,
        Query(page): Query<PageQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(
            self.search
                .similar(SimilarQuery::from_path_and_page(id, page))
                .await?,
        ))
    }
}
