//! Phase 3 end-to-end HTTP, GraphQL, Authz, Health, and Operator integration
//! tests running in-process via `nest-rs-testing` without requiring an external
//! PostgreSQL container.

#![cfg(all(feature = "http", feature = "graphql", feature = "health"))]

use std::sync::Arc;

use nest_rs_authn::{AuthnGuard, AuthnModule, PrincipalIdentity};
use nest_rs_authz::{AbilityBuilder, AbilityFactory, AbilityGuard, Action, Manage, Read};
use nest_rs_core::{injectable, module};
use nest_rs_graphql::{GraphqlModule, GraphqlView, operations, resolver};
use nest_rs_health::HealthModule;
use nest_rs_http::{EndpointGuards, Json, Path, Query, StatusCode, controller, routes};
use nest_rs_paradedb::dto::{
    FacetBucket, FacetResult, HybridQuery, NearestQuery, PageQuery, SearchHit, SearchPage,
    SearchQuery, SimilarQuery, VerifyIndexReport,
};
use nest_rs_paradedb::sea_orm_paradedb::diagnostics::VerifyCheckResult;
use nest_rs_paradedb::sea_orm_paradedb::indexing::VectorMetric;
use nest_rs_paradedb::sea_orm_paradedb::search::SnippetOptions;
use nest_rs_paradedb::snippet::{sanitize_snippet, validate_snippet_options};
use nest_rs_paradedb::{
    ParadeDbHealth, SearchError, SearchTenant, SearchVector, SearchableColumn, SearchableFacet,
};
use nest_rs_seaorm::sea_orm::sea_query::Value;
use nest_rs_seaorm::sea_orm::{DatabaseConnection, EntityTrait};
use nest_rs_seaorm::{ServiceError, clamp_page_size, expose};
use nest_rs_testing::TestApp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const ORG_A: Uuid = Uuid::from_u128(0xaaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa);
const ORG_B: Uuid = Uuid::from_u128(0xbbbb_bbbb_bbbb_bbbb_bbbb_bbbb_bbbb_bbbb);
const PROD_A1: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
const PROD_A2: Uuid = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
const PROD_B1: Uuid = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);

// ---------------------------------------------------------------------------
// Claims, Authn strategy, and Authz ability
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PrincipalIdentity)]
struct Claims {
    #[principal(actor)]
    sub: String,
    #[principal(tenant)]
    org_id: Uuid,
    #[serde(default)]
    is_admin: bool,
}

#[injectable]
struct JwtBearerStrategy {
    #[inject]
    jwt: Arc<nest_rs_authn::JwtService>,
}

#[async_trait::async_trait]
impl nest_rs_authn::Strategy for JwtBearerStrategy {
    type Principal = Claims;

    async fn authenticate(
        &self,
        req: &mut nest_rs_http::Request,
    ) -> Result<Self::Principal, nest_rs_authn::AuthError> {
        let token = nest_rs_authn::bearer_token(req.headers())
            .ok_or(nest_rs_authn::AuthError::MissingCredentials)?;
        self.jwt
            .verify::<Claims>(token)
            .await
            .map_err(|_| nest_rs_authn::AuthError::InvalidToken)
    }
}

type AppAuthnGuard = AuthnGuard<JwtBearerStrategy>;

#[injectable]
#[derive(Default)]
struct ProductAbility;

impl AbilityFactory for ProductAbility {
    type Actor = Claims;

    fn define(&self, actor: &Claims, builder: &mut AbilityBuilder) {
        builder.can(Action::Read, product::Entity);
        if actor.is_admin {
            builder.can(Action::Manage, product::Entity);
        }
    }
}

type AuthzGuard = AbilityGuard<ProductAbility>;

// ---------------------------------------------------------------------------
// Product Entity (with #[expose(..., graphql, soft_delete)])
// ---------------------------------------------------------------------------

mod product {
    use super::*;
    use nest_rs_seaorm::sea_orm;
    use sea_orm::entity::prelude::*;

    #[expose(name = "Product", graphql, soft_delete)]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "products")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        #[expose]
        pub id: Uuid,
        #[expose]
        pub org_id: Uuid,
        #[expose]
        pub title: String,
        #[expose]
        pub description: String,
        #[expose]
        pub category: String,
        pub internal_cost: i32,
        pub deleted_at: Option<DateTimeWithTimeZone>,
    }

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
            let claims = nest_rs_core::ambient::<Claims>().ok_or(SearchError::MissingTenant)?;
            Ok(Value::Uuid(Some(claims.org_id)))
        }

        fn job_tenant() -> Result<Value, SearchError> {
            Err(SearchError::MissingJobTenant)
        }
    }

    impl SearchVector<Entity> for Entity {
        fn vector_column() -> Column {
            Column::Description
        }

        fn dimensions() -> usize {
            8
        }

        fn metric() -> VectorMetric {
            VectorMetric::Cosine
        }
    }
}

use product::Product;

// ---------------------------------------------------------------------------
// In-process Search Service exercising Path B rules & DTO validation
// ---------------------------------------------------------------------------

#[injectable]
#[derive(Default)]
struct InMemoryProductsSearchService;

impl InMemoryProductsSearchService {
    fn fixture_rows() -> Vec<product::Model> {
        vec![
            product::Model {
                id: PROD_A1,
                org_id: ORG_A,
                title: "Trail Runner".into(),
                description: "<b>running</b> shoes <script>alert(1)</script>".into(),
                category: "footwear".into(),
                internal_cost: 4200,
                deleted_at: None,
            },
            product::Model {
                id: PROD_A2,
                org_id: ORG_A,
                title: "Deleted Runner".into(),
                description: "running shoes tombstoned".into(),
                category: "footwear".into(),
                internal_cost: 9999,
                deleted_at: Some(
                    nest_rs_seaorm::sea_orm::prelude::DateTimeWithTimeZone::parse_from_rfc3339(
                        "2026-01-01T00:00:00Z",
                    )
                    .unwrap(),
                ),
            },
            product::Model {
                id: PROD_B1,
                org_id: ORG_B,
                title: "Org B Runner".into(),
                description: "running shoes for org b".into(),
                category: "footwear".into(),
                internal_cost: 7777,
                deleted_at: None,
            },
        ]
    }

    fn current_org() -> Result<Uuid, ServiceError> {
        match product::Entity::tenant_id().map_err(ServiceError::from)? {
            Value::Uuid(Some(id)) => Ok(id),
            _ => Err(ServiceError::internal("missing tenant")),
        }
    }

    fn check_embedding(embedding: &[f32]) -> Result<(), ServiceError> {
        let expected = product::Entity::dimensions();
        if embedding.len() != expected {
            return Err(ServiceError::from(SearchError::VectorDimensionMismatch {
                expected,
                actual: embedding.len(),
            }));
        }
        if embedding.iter().any(|v| !v.is_finite()) {
            return Err(ServiceError::from(SearchError::NonFiniteVectorValue));
        }
        Ok(())
    }

    async fn search(&self, query: SearchQuery) -> Result<SearchPage<Product>, ServiceError> {
        let org = Self::current_org()?;
        if let Some(ref field) = query.facet
            && !product::Entity::is_facet_safe(field)
        {
            return Err(ServiceError::from(SearchError::FacetNotAllowed {
                field: field.clone(),
            }));
        }
        let (start_tag, end_tag) =
            validate_snippet_options(&SnippetOptions::default()).map_err(ServiceError::from)?;
        let limit =
            u32::try_from(clamp_page_size(u64::from(query.limit.unwrap_or(20)))).unwrap_or(20);
        let offset = query.offset.unwrap_or(0);

        let matched: Vec<product::Model> = Self::fixture_rows()
            .into_iter()
            .filter(|m| m.org_id == org && m.deleted_at.is_none())
            .filter(|m| {
                query
                    .category
                    .as_deref()
                    .is_none_or(|cat| m.category == cat)
            })
            .filter(|m| {
                // Bound token search: split whitespace, never parse boolean syntax.
                query.q.split_whitespace().any(|tok| {
                    m.description.to_lowercase().contains(&tok.to_lowercase())
                        || m.title.to_lowercase().contains(&tok.to_lowercase())
                })
            })
            .collect();

        let facets = if let Some(field) = query.facet {
            vec![FacetResult {
                field,
                buckets: vec![FacetBucket {
                    value: "footwear".into(),
                    count: u64::try_from(matched.len()).unwrap_or(0),
                }],
                sum_other_doc_count: 0,
            }]
        } else {
            Vec::new()
        };

        let hits = matched
            .iter()
            .skip(offset as usize)
            .take(limit as usize)
            .map(|m| SearchHit {
                item: Product::from(m),
                snippet: Some(
                    sanitize_snippet(&m.description, &start_tag, &end_tag)
                        .expect("allowlisted tags"),
                ),
                score: None,
            })
            .collect();

        Ok(SearchPage {
            hits,
            facets,
            has_more: matched.len() > (offset as usize + limit as usize),
            limit,
            offset,
        })
    }

    async fn nearest(&self, query: NearestQuery) -> Result<SearchPage<Product>, ServiceError> {
        let org = Self::current_org()?;
        Self::check_embedding(&query.embedding)?;
        let limit =
            u32::try_from(clamp_page_size(u64::from(query.limit.unwrap_or(20)))).unwrap_or(20);
        let offset = query.offset.unwrap_or(0);
        let hits = Self::fixture_rows()
            .into_iter()
            .filter(|m| m.org_id == org && m.deleted_at.is_none())
            .map(|m| SearchHit {
                item: Product::from(&m),
                snippet: None,
                score: None,
            })
            .collect();
        Ok(SearchPage {
            hits,
            facets: Vec::new(),
            has_more: false,
            limit,
            offset,
        })
    }

    async fn hybrid(&self, query: HybridQuery) -> Result<SearchPage<Product>, ServiceError> {
        Self::check_embedding(&query.embedding)?;
        self.nearest(NearestQuery {
            embedding: query.embedding,
            limit: query.limit,
            offset: query.offset,
        })
        .await
    }

    async fn similar(&self, query: SimilarQuery) -> Result<SearchPage<Product>, ServiceError> {
        let org = Self::current_org()?;
        let limit =
            u32::try_from(clamp_page_size(u64::from(query.limit.unwrap_or(20)))).unwrap_or(20);
        let offset = query.offset.unwrap_or(0);
        let visible = Self::fixture_rows()
            .into_iter()
            .any(|m| m.id == query.id && m.org_id == org && m.deleted_at.is_none());
        if !visible {
            return Ok(SearchPage::empty(limit, offset));
        }
        let hits = Self::fixture_rows()
            .into_iter()
            .filter(|m| m.org_id == org && m.deleted_at.is_none())
            .map(|m| SearchHit {
                item: Product::from(&m),
                snippet: None,
                score: None,
            })
            .collect();
        Ok(SearchPage {
            hits,
            facets: Vec::new(),
            has_more: false,
            limit,
            offset,
        })
    }
}

// ---------------------------------------------------------------------------
// HTTP Controllers (Search + Operator Integrity Route) & GraphQL Resolver
// ---------------------------------------------------------------------------

#[controller(path = "/products")]
#[use_guards(AppAuthnGuard, AuthzGuard)]
struct ProductsSearchController {
    #[inject]
    search: Arc<InMemoryProductsSearchService>,
}

#[routes]
impl ProductsSearchController {
    #[get("/search")]
    #[authorize(Read, product::Entity)]
    async fn search(
        &self,
        Query(query): Query<SearchQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.search(query).await?))
    }

    #[post("/nearest")]
    #[authorize(Read, product::Entity)]
    async fn nearest(
        &self,
        Json(query): Json<NearestQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.nearest(query).await?))
    }

    #[post("/hybrid")]
    #[authorize(Read, product::Entity)]
    async fn hybrid(
        &self,
        Json(query): Json<HybridQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.hybrid(query).await?))
    }

    #[get("/{id}/similar")]
    #[authorize(Read, product::Entity)]
    async fn similar(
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

#[controller(path = "/admin")]
#[use_guards(AppAuthnGuard, AuthzGuard)]
struct SearchIndexAdminController;

#[routes]
impl SearchIndexAdminController {
    #[get("/search-index/verify")]
    #[authorize(Manage, product::Entity)]
    async fn verify_index(&self) -> Result<Json<VerifyIndexReport>, ServiceError> {
        Ok(Json(VerifyIndexReport::from_results(
            "products_search_idx",
            vec![VerifyCheckResult {
                check_name: "segment_integrity".into(),
                passed: true,
                details: None,
            }],
        )))
    }
}

#[resolver]
#[use_guards(AuthzGuard)]
struct ProductsSearchResolver {
    #[inject]
    search: Arc<InMemoryProductsSearchService>,
}

#[operations]
impl ProductsSearchResolver {
    #[query]
    #[authorize(Read, product::Entity)]
    async fn product_search(
        &self,
        query: SearchQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.search(query).await
    }

    #[query]
    #[authorize(Read, product::Entity)]
    async fn product_nearest(
        &self,
        query: NearestQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.nearest(query).await
    }

    #[query]
    #[authorize(Read, product::Entity)]
    async fn product_hybrid(
        &self,
        query: HybridQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.hybrid(query).await
    }

    #[query]
    #[authorize(Read, product::Entity)]
    async fn product_similar(
        &self,
        query: SimilarQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.similar(query).await
    }
}

#[module(providers = [JwtBearerStrategy, AppAuthnGuard, ProductAbility, AuthzGuard])]
struct AuthzModule;

#[module(
    imports = [AuthzModule],
    providers = [EndpointGuards<GraphqlView, (AppAuthnGuard, AuthzGuard)>],
)]
struct AuthzGraphqlModule;

#[module(
    imports = [AuthnModule, HealthModule, AuthzModule, AuthzGraphqlModule, GraphqlModule],
    providers = [
        InMemoryProductsSearchService,
        ProductsSearchController,
        SearchIndexAdminController,
        ProductsSearchResolver,
        ParadeDbHealth,
    ],
)]
struct ApiModule;

async fn boot_app() -> TestApp {
    let authn = nest_rs_authn::AuthnConfig {
        issuer: Some("https://auth.example.test".into()),
        audience: Some("nest-rs-paradedb".into()),
        ..nest_rs_authn::AuthnConfig::default()
    };
    TestApp::builder()
        .module::<ApiModule>()
        .provide(authn)
        .provide(DatabaseConnection::default())
        .ephemeral_signing_key()
        .build()
        .await
        .expect("boot Phase 3 test app")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn http_routes_require_authentication_and_operator_requires_manage() {
    let app = boot_app().await;

    // Unauthorized callers get 401 across all search and operator routes.
    let unauth_search = app
        .http()
        .get("/products/search")
        .query("q", &"running")
        .send()
        .await;
    unauth_search.assert_status(StatusCode::UNAUTHORIZED);

    app.http()
        .post("/products/nearest")
        .body_json(&serde_json::json!({ "embedding": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] }))
        .send()
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    app.http()
        .post("/products/hybrid")
        .body_json(&serde_json::json!({ "q": "running", "embedding": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] }))
        .send()
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    app.http()
        .get(format!("/products/{PROD_A1}/similar"))
        .send()
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    let unauth_admin = app.http().get("/admin/search-index/verify").send().await;
    unauth_admin.assert_status(StatusCode::UNAUTHORIZED);

    // Read-only caller gets 403 on operator verify_index.
    let reader_auth = app.bearer(&Claims {
        sub: "reader-a".into(),
        org_id: ORG_A,
        is_admin: false,
    });
    let forbidden_admin = app
        .http()
        .get("/admin/search-index/verify")
        .header("authorization", &reader_auth)
        .send()
        .await;
    forbidden_admin.assert_status(StatusCode::FORBIDDEN);

    // Operator with Manage gets 200 and VerifyIndexReport JSON.
    let admin_auth = app.bearer(&Claims {
        sub: "admin-a".into(),
        org_id: ORG_A,
        is_admin: true,
    });
    let ok_admin = app
        .http()
        .get("/admin/search-index/verify")
        .header("authorization", &admin_auth)
        .send()
        .await;
    ok_admin.assert_status_is_ok();
    let report = ok_admin.json().await;
    report
        .value()
        .object()
        .get("index")
        .assert_string("products_search_idx");
    let checks = report.value().object().get("checks").array();
    assert_eq!(checks.len(), 1);

    app.close().await;
}

#[tokio::test]
async fn http_search_nearest_hybrid_similar_enforce_tenant_validation_and_sanitization() {
    let app = boot_app().await;
    let auth_a = app.bearer(&Claims {
        sub: "user-a".into(),
        org_id: ORG_A,
        is_admin: false,
    });
    let auth_b = app.bearer(&Claims {
        sub: "user-b".into(),
        org_id: ORG_B,
        is_admin: false,
    });

    // GET /products/search with facet + bound token query (no parser flag).
    let res = app
        .http()
        .get("/products/search")
        .query("q", &"running shoes OR boots")
        .query("limit", &10)
        .query("facet", &"category")
        .header("authorization", &auth_a)
        .send()
        .await;
    res.assert_status_is_ok();
    let body = res.json().await;
    let hits = body.value().object().get("hits").array();
    assert_eq!(hits.len(), 1);
    let hit = hits.iter().next().unwrap().object();
    assert!(hit.get("item").object().get_opt("internal_cost").is_none());
    assert!(hit.get_opt("score").is_none());
    let snippet = hit.get("snippet").string();
    assert!(snippet.contains("<b>running</b>"));
    assert!(!snippet.contains("<script"));
    assert!(snippet.contains("&lt;script&gt;"));
    let facets = body.value().object().get("facets").array();
    assert_eq!(facets.len(), 1);

    // Validation rejects offset > 1000 and disallowed facet field.
    let bad_offset = app
        .http()
        .get("/products/search")
        .query("q", &"running")
        .query("offset", &1001)
        .header("authorization", &auth_a)
        .send()
        .await;
    assert!(bad_offset.0.status().as_u16() == 400 || bad_offset.0.status().as_u16() == 422);

    let bad_facet = app
        .http()
        .get("/products/search")
        .query("q", &"running")
        .query("facet", &"internal_cost")
        .header("authorization", &auth_a)
        .send()
        .await;
    assert!(bad_facet.0.status().as_u16() == 400 || bad_facet.0.status().as_u16() == 422);

    // POST /products/nearest rejects wrong embedding dimension (!= 8).
    let bad_nearest = app
        .http()
        .post("/products/nearest")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({ "embedding": [0.1, 0.2, 0.3], "limit": 5 }))
        .send()
        .await;
    assert!(bad_nearest.0.status().as_u16() == 400 || bad_nearest.0.status().as_u16() == 422);

    // POST /products/hybrid also rejects wrong embedding dimension (!= 8).
    let bad_hybrid = app
        .http()
        .post("/products/hybrid")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({ "q": "running", "embedding": [0.1, 0.2], "limit": 5 }))
        .send()
        .await;
    assert!(bad_hybrid.0.status().as_u16() == 400 || bad_hybrid.0.status().as_u16() == 422);

    // POST /products/nearest & /products/hybrid succeed with 8-dim vector.
    let ok_nearest = app
        .http()
        .post("/products/nearest")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({ "embedding": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], "limit": 5 }))
        .send()
        .await;
    ok_nearest.assert_status_is_ok();

    let ok_hybrid = app
        .http()
        .post("/products/hybrid")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({ "q": "running", "embedding": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], "limit": 5 }))
        .send()
        .await;
    ok_hybrid.assert_status_is_ok();

    // GET /products/{id}/similar for another tenant's id returns an empty page.
    let cross_tenant_similar = app
        .http()
        .get(format!("/products/{PROD_B1}/similar"))
        .query("limit", &5)
        .header("authorization", &auth_a)
        .send()
        .await;
    cross_tenant_similar.assert_status_is_ok();
    let sim_json = cross_tenant_similar.json().await;
    assert_eq!(sim_json.value().object().get("hits").array().len(), 0);

    // Org B sees only Org B's rows.
    let org_b_res = app
        .http()
        .get("/products/search")
        .query("q", &"running")
        .header("authorization", &auth_b)
        .send()
        .await;
    org_b_res.assert_status_is_ok();
    let org_b_json = org_b_res.json().await;
    let org_b_hits = org_b_json.value().object().get("hits").array();
    assert_eq!(org_b_hits.len(), 1);
    org_b_hits
        .iter()
        .next()
        .unwrap()
        .object()
        .get("item")
        .object()
        .get("id")
        .assert_string(&PROD_B1.to_string());

    app.close().await;
}

#[tokio::test]
async fn graphql_resolver_parity_for_search_nearest_hybrid_and_similar() {
    let app = boot_app().await;
    let auth_a = app.bearer(&Claims {
        sub: "user-a".into(),
        org_id: ORG_A,
        is_admin: false,
    });

    let gql_query = serde_json::json!({
        "query": format!(r#"{{
            productSearch(query: {{ q: "running shoes", limit: 10, facet: "category" }}) {{
                hits {{ item {{ id title }} snippet score }}
                facets {{ field buckets {{ value count }} sumOtherDocCount }}
                hasMore limit offset
            }}
            productNearest(query: {{ embedding: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], limit: 5 }}) {{
                hits {{ item {{ id }} score }}
            }}
            productHybrid(query: {{ q: "running", embedding: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], limit: 5 }}) {{
                hits {{ item {{ id }} score }}
            }}
            productSimilar(query: {{ id: "{PROD_A1}", limit: 5 }}) {{
                hits {{ item {{ id }} score }}
            }}
        }}"#)
    });

    // Unauthenticated GraphQL call is refused by AuthzGraphqlModule.
    let unauth = app
        .http()
        .post("/graphql")
        .body_json(&gql_query)
        .send()
        .await;
    let unauth_val: serde_json::Value = serde_json::to_value(unauth.json().await).unwrap();
    assert!(
        unauth_val["errors"]
            .as_array()
            .is_some_and(|e| !e.is_empty())
    );

    // Authenticated GraphQL call returns tenant-safe pages with omitted/null scores.
    let authed = app
        .http()
        .post("/graphql")
        .header("authorization", &auth_a)
        .body_json(&gql_query)
        .send()
        .await;
    authed.assert_status_is_ok();
    let val: serde_json::Value = serde_json::to_value(authed.json().await).unwrap();
    assert!(
        val.get("errors").is_none(),
        "unexpected GraphQL errors: {val}"
    );
    assert_eq!(
        val["data"]["productSearch"]["hits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        val["data"]["productSearch"]["hits"][0]["score"],
        serde_json::Value::Null
    );
    assert_eq!(
        val["data"]["productNearest"]["hits"][0]["item"]["id"],
        PROD_A1.to_string()
    );
    assert_eq!(
        val["data"]["productHybrid"]["hits"][0]["item"]["id"],
        PROD_A1.to_string()
    );
    assert_eq!(
        val["data"]["productSimilar"]["hits"][0]["item"]["id"],
        PROD_A1.to_string()
    );

    // Strict HTTP vs GraphQL parity on lexical search.
    let http_res = app
        .http()
        .get("/products/search")
        .query("q", &"running shoes")
        .query("limit", &10)
        .query("facet", &"category")
        .header("authorization", &auth_a)
        .send()
        .await;
    http_res.assert_status_is_ok();
    let http_val: serde_json::Value = serde_json::to_value(http_res.json().await).unwrap();
    assert_eq!(
        val["data"]["productSearch"]["hits"][0]["item"]["id"],
        http_val["hits"][0]["item"]["id"]
    );
    assert_eq!(
        val["data"]["productSearch"]["hits"][0]["snippet"],
        http_val["hits"][0]["snippet"]
    );
    assert_eq!(
        val["data"]["productSearch"]["hasMore"],
        http_val["has_more"]
    );
    assert_eq!(
        val["data"]["productSearch"]["facets"][0]["buckets"][0]["count"],
        http_val["facets"][0]["buckets"][0]["count"]
    );

    app.close().await;
}

#[tokio::test]
async fn health_live_stays_up_and_ready_reports_down_without_leaking_db_error_text() {
    let app = boot_app().await;

    // /health/live stays independent of ParadeDB.
    let live = app.http().get("/health/live").send().await;
    live.assert_status_is_ok();

    // /health/ready fails against the disconnected default pool with 503 and opaque body.
    let ready = app.http().get("/health/ready").send().await;
    ready.assert_status(StatusCode::SERVICE_UNAVAILABLE);
    let body = serde_json::to_value(ready.json().await)
        .unwrap()
        .to_string();
    assert!(
        body.contains("paradedb_version"),
        "expected indicator name in body: {body}"
    );
    assert!(
        !body.to_lowercase().contains("sql"),
        "must not leak SQL/DB error: {body}"
    );
    assert!(
        !body.to_lowercase().contains("disconnected"),
        "must not leak DB error: {body}"
    );

    // /health/startup also reports 503 with paradedb_startup down.
    let startup = app.http().get("/health/startup").send().await;
    startup.assert_status(StatusCode::SERVICE_UNAVAILABLE);
    let startup_body = serde_json::to_value(startup.json().await)
        .unwrap()
        .to_string();
    assert!(
        startup_body.contains("paradedb_startup"),
        "expected indicator name: {startup_body}"
    );

    app.close().await;
}
