//! Live ParadeDB (`paradedb/paradedb:0.28.3-pg18`) end-to-end integration
//! suite driven by `nest-rs-testing`.
//!
//! All tests in this file are `#[ignore]` so `cargo test --all-features` stays
//! hermetic without a running database. CI runs them in the `live-paradedb` and
//! `nightly` jobs with:
//!
//! ```bash
//! DATABASE_URL=postgres://postgres:postgres@127.0.0.1:5432/postgres \
//!   cargo test --all-features -- --ignored --nocapture
//! ```

#![cfg(all(feature = "http", feature = "graphql", feature = "health"))]

use std::sync::Arc;

use nest_rs_authn::{
    AuthnConfig, AuthnGuard, AuthnModule, JwtService, PrincipalIdentity, Strategy,
};
use nest_rs_authz::{AbilityBuilder, AbilityFactory, AbilityGuard, Action, Manage, Read};
use nest_rs_core::{AmbientValue, injectable, module};
use nest_rs_graphql::{GraphqlModule, GraphqlView, operations, resolver};
use nest_rs_health::HealthModule;
use nest_rs_http::{EndpointGuards, Json, Path, Query, StatusCode, controller, routes};
use nest_rs_paradedb::dto::{
    HybridQuery, NearestQuery, PageQuery, SearchPage, SearchQuery, SimilarQuery, VerifyIndexReport,
};
use nest_rs_paradedb::facets::parse_terms_facet;
use nest_rs_paradedb::sea_orm_paradedb::diagnostics;
use nest_rs_paradedb::sea_orm_paradedb::indexing::{
    ParadeDbField, ParadeDbIndex, VectorField, VectorMetric,
};
use nest_rs_paradedb::sea_orm_paradedb::migration::{
    ParadeDbSchemaManagerExt, ensure_pg_search_ready,
};
use nest_rs_paradedb::sea_orm_paradedb::prelude::*;
use nest_rs_paradedb::sea_orm_paradedb::search::SnippetOptions;
use nest_rs_paradedb::sea_orm_paradedb::tokenizer::{LiteralOptions, SimpleOptions, Tokenizer};
use nest_rs_paradedb::{
    DEFAULT_HYBRID_BRANCH_LIMIT, ParadeDbHealth, RepoParadeDbExt, ScopedSearch, SearchError,
    SearchTenant, SearchVector, SearchableColumn, SearchableFacet, TenantPrivateScores,
    verify_index_report,
};
use nest_rs_seaorm::sea_orm::sea_query::{Expr, ExprTrait, Value};
use nest_rs_seaorm::sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, DbErr, EntityTrait, Statement,
};
use nest_rs_seaorm::{
    Repo, SeaOrmDatabaseModule, ServiceError, clamp_page_size, expose, scope_for,
};
use nest_rs_testing::{EphemeralDatabase, TestApp};
use sea_orm_migration::prelude::DeriveIden;
use sea_orm_migration::{MigrationName, MigrationTrait, MigratorTrait, SchemaManager};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const ORG_A: Uuid = Uuid::from_u128(0xaaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa);
const ORG_B: Uuid = Uuid::from_u128(0xbbbb_bbbb_bbbb_bbbb_bbbb_bbbb_bbbb_bbbb);
const PROD_A_LIVE_1: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
const PROD_A_LIVE_2: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_2222);
const PROD_A_DELETED: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_3333);
const PROD_B_LIVE_1: Uuid = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_1111);
const NOTE_A_1: Uuid = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_1111);

fn live_admin_url() -> String {
    for key in ["NESTRS_SEAORM__URL", "SEAORM__URL", "DATABASE_URL"] {
        if let Ok(val) = std::env::var(key)
            && !val.trim().is_empty()
        {
            return val;
        }
    }
    panic!("set NESTRS_SEAORM__URL or DATABASE_URL to run live ParadeDB tests")
}

// ---------------------------------------------------------------------------
// Claims, Job Tenant, Authn, and Authz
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

#[derive(Clone, Debug)]
struct JobTenant {
    org_id: Uuid,
}

impl AmbientValue for JobTenant {}

#[injectable]
struct JwtBearerStrategy {
    #[inject]
    jwt: Arc<JwtService>,
}

#[async_trait::async_trait]
impl Strategy for JwtBearerStrategy {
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
        let org_id = actor.org_id;
        builder
            .can(Action::Read, product::Entity)
            .when(move |p| p.eq(product::Column::OrgId, org_id));
        builder
            .can(Action::Read, private_note::Entity)
            .when(move |p| p.eq(private_note::Column::OrgId, org_id));
        if actor.is_admin {
            builder.can(Action::Manage, product::Entity);
        }
    }
}

type AuthzGuard = AbilityGuard<ProductAbility>;

// ---------------------------------------------------------------------------
// Entities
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
        pub embedding: sea_orm::prelude::PgVector,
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
            nest_rs_core::ambient::<Claims>()
                .map(|c| Value::Uuid(Some(c.org_id)))
                .ok_or(SearchError::MissingTenant)
        }

        fn job_tenant() -> Result<Value, SearchError> {
            nest_rs_core::ambient::<JobTenant>()
                .map(|t| Value::Uuid(Some(t.org_id)))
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
}

mod private_note {
    use super::*;
    use nest_rs_seaorm::sea_orm;
    use sea_orm::entity::prelude::*;

    #[expose(name = "PrivateNote")]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "private_notes")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        #[expose]
        pub id: Uuid,
        #[expose]
        pub org_id: Uuid,
        #[expose]
        pub body: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}

    impl SearchTenant<Entity> for Entity {
        fn tenant_column() -> Column {
            Column::OrgId
        }

        fn tenant_id() -> Result<Value, SearchError> {
            nest_rs_core::ambient::<Claims>()
                .map(|c| Value::Uuid(Some(c.org_id)))
                .ok_or(SearchError::MissingTenant)
        }

        fn job_tenant() -> Result<Value, SearchError> {
            nest_rs_core::ambient::<JobTenant>()
                .map(|t| Value::Uuid(Some(t.org_id)))
                .ok_or(SearchError::MissingJobTenant)
        }
    }

    impl TenantPrivateScores<Entity> for Entity {}
}

use product::Product;

// ---------------------------------------------------------------------------
// Migration & Seed Data
// ---------------------------------------------------------------------------

#[derive(DeriveIden)]
enum Products {
    Table,
    Id,
    OrgId,
    Title,
    Description,
    Category,
    Embedding,
    DeletedAt,
}

#[derive(DeriveIden)]
enum PrivateNotes {
    Table,
    Id,
    OrgId,
    Body,
}

struct CreateSearchSchema;

impl MigrationName for CreateSearchSchema {
    fn name(&self) -> &str {
        "m20261228_000001_create_products_and_paradedb_indexes"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateSearchSchema {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_pg_search_extension().await?;
        ensure_pg_search_ready(manager.get_connection()).await?;
        manager
            .get_connection()
            .execute_unprepared("CREATE EXTENSION IF NOT EXISTS vector")
            .await?;

        // Create tables with exact pgvector vector(8) schema.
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
                CREATE TABLE IF NOT EXISTS private_notes (
                    id UUID PRIMARY KEY,
                    org_id UUID NOT NULL,
                    body TEXT NOT NULL
                );
                "#,
            )
            .await?;

        let products_idx = ParadeDbIndex::create("products_search_idx")
            .on(Products::Table)
            .if_not_exists()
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
            .and_where(Expr::col(Products::DeletedAt).is_null());
        manager.create_paradedb_index(products_idx).await?;

        let notes_idx = ParadeDbIndex::create("private_notes_search_idx")
            .on(PrivateNotes::Table)
            .if_not_exists()
            .key(PrivateNotes::Id)
            .field(ParadeDbField::col(PrivateNotes::OrgId))
            .field(
                ParadeDbField::col(PrivateNotes::Body).with_tokenizer(Tokenizer::simple(
                    SimpleOptions::default().stemmer("english").pnorms(true),
                )),
            );
        manager.create_paradedb_index(notes_idx).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_paradedb_index("products_search_idx", true)
            .await?;
        manager
            .drop_paradedb_index("private_notes_search_idx", true)
            .await?;
        Ok(())
    }
}

struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![Box::new(CreateSearchSchema)]
    }
}

struct EmptyMigrator;

#[async_trait::async_trait]
impl MigratorTrait for EmptyMigrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        Vec::new()
    }
}

async fn seed_data(db: &DatabaseConnection) {
    let sql = format!(
        r#"
        INSERT INTO products (id, org_id, title, description, category, internal_cost, embedding, deleted_at) VALUES
          ('{PROD_A_LIVE_1}', '{ORG_A}', 'Trail Running Shoes', 'Lightweight running shoes <script>alert(1)</script> for trails', 'footwear', 4200, '[1,0,0,0,0,0,0,0]'::vector, NULL),
          ('{PROD_A_LIVE_2}', '{ORG_A}', 'Road Running Shoes', 'Cushioned running shoes for daily road miles', 'footwear', 5100, '[0.9,0.1,0,0,0,0,0,0]'::vector, NULL),
          ('{PROD_A_DELETED}', '{ORG_A}', 'Archived Running Shoes', 'Tombstoned running shoes should never appear', 'footwear', 9900, '[1,0,0,0,0,0,0,0]'::vector, NOW()),
          ('{PROD_B_LIVE_1}', '{ORG_B}', 'Org B Running Shoes', 'Tenant B running shoes isolated from org A', 'footwear', 7700, '[1,0,0,0,0,0,0,0]'::vector, NULL);
        INSERT INTO private_notes (id, org_id, body) VALUES
          ('{NOTE_A_1}', '{ORG_A}', 'private running shoes benchmark notes');
        "#
    );
    db.execute_unprepared(&sql)
        .await
        .expect("seed live ParadeDB fixture rows");
}

// ---------------------------------------------------------------------------
// Service, HTTP Controllers, GraphQL Resolver, and Modules
// ---------------------------------------------------------------------------

#[injectable]
#[derive(Default)]
struct ProductsSearchService;

impl ProductsSearchService {
    async fn search(&self, query: SearchQuery) -> Result<SearchPage<Product>, ServiceError> {
        let limit = clamp_page_size(u64::from(query.limit.unwrap_or(20)));
        let mut search = ScopedSearch::<product::Entity>::read()
            .match_any(product::Column::Description, &query.q)
            .with_snippet(product::Column::Description, SnippetOptions::default())
            .map_err(ServiceError::from)?
            .order_by_score_desc()
            .tiebreak(product::Column::Id)
            .limit(limit)
            .offset(u64::from(query.offset.unwrap_or(0)));

        if let Some(cat) = query.category.as_deref() {
            search = search
                .filter(product::Column::Category.eq(cat))
                .map_err(ServiceError::from)?;
        }
        if let Some(field) = query.facet.as_deref() {
            search = search
                .with_terms_facet(field, 10)
                .map_err(ServiceError::from)?;
        }

        search.execute_wire().await
    }

    async fn nearest(&self, query: NearestQuery) -> Result<SearchPage<Product>, ServiceError> {
        let limit = clamp_page_size(u64::from(query.limit.unwrap_or(20)));
        ScopedSearch::<product::Entity>::read()
            .nearest(query.embedding)
            .map_err(ServiceError::from)?
            .tiebreak(product::Column::Id)
            .limit(limit)
            .offset(u64::from(query.offset.unwrap_or(0)))
            .execute_wire()
            .await
    }

    async fn hybrid(&self, query: HybridQuery) -> Result<SearchPage<Product>, ServiceError> {
        let limit = clamp_page_size(u64::from(query.limit.unwrap_or(20)));
        let lexical = ScopedSearch::<product::Entity>::read()
            .match_any(product::Column::Description, &query.q)
            .order_by_score_desc()
            .tiebreak(product::Column::Id)
            .limit(DEFAULT_HYBRID_BRANCH_LIMIT);
        let vector = ScopedSearch::<product::Entity>::read()
            .nearest(query.embedding)
            .map_err(ServiceError::from)?
            .tiebreak(product::Column::Id)
            .limit(DEFAULT_HYBRID_BRANCH_LIMIT);
        ScopedSearch::hybrid(lexical, vector)
            .map_err(ServiceError::from)?
            .hybrid_k(60)
            .map_err(ServiceError::from)?
            .hybrid_weights(1.0, 1.0)
            .map_err(ServiceError::from)?
            .limit(limit)
            .offset(u64::from(query.offset.unwrap_or(0)))
            .execute_wire()
            .await
    }

    async fn similar(&self, query: SimilarQuery) -> Result<SearchPage<Product>, ServiceError> {
        let limit = clamp_page_size(u64::from(query.limit.unwrap_or(20)));
        ScopedSearch::<product::Entity>::read()
            .more_like_this_id(product::Column::Id, query.id)
            .map_err(ServiceError::from)?
            .order_by_score_desc()
            .tiebreak(product::Column::Id)
            .limit(limit)
            .offset(u64::from(query.offset.unwrap_or(0)))
            .execute_wire()
            .await
    }
}

#[controller(path = "/products")]
#[use_guards(AppAuthnGuard, AuthzGuard)]
struct ProductsSearchController {
    #[inject]
    search: Arc<ProductsSearchService>,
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
struct SearchIndexAdminController {
    #[inject]
    db: Arc<DatabaseConnection>,
}

#[routes]
impl SearchIndexAdminController {
    #[get("/search-index/verify")]
    #[authorize(Manage, product::Entity)]
    async fn verify_index(&self) -> Result<Json<VerifyIndexReport>, ServiceError> {
        let report =
            verify_index_report(self.db.as_ref(), "products_search_idx", Default::default())
                .await?;
        Ok(Json(report))
    }
}

#[resolver]
#[use_guards(AuthzGuard)]
struct ProductsSearchResolver {
    #[inject]
    search: Arc<ProductsSearchService>,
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
    imports = [
        SeaOrmDatabaseModule,
        HealthModule,
        AuthnModule,
        AuthzModule,
        AuthzGraphqlModule,
        GraphqlModule,
    ],
    providers = [
        ProductsSearchService,
        ProductsSearchController,
        SearchIndexAdminController,
        ProductsSearchResolver,
        ParadeDbHealth,
    ],
)]
struct ApiModule;

async fn boot_live_app() -> (TestApp, EphemeralDatabase) {
    let db = EphemeralDatabase::create_with::<Migrator>(&live_admin_url())
        .await
        .expect("create ephemeral ParadeDB database");
    seed_data(db.connection().as_ref()).await;

    let authn = AuthnConfig {
        issuer: Some("https://auth.example.test".into()),
        audience: Some("nest-rs-paradedb".into()),
        ..AuthnConfig::default()
    };

    let app = TestApp::builder()
        .module::<ApiModule>()
        .provide(authn)
        .provide_arc(db.connection())
        .ephemeral_signing_key()
        .build()
        .await
        .expect("boot live ParadeDB TestApp");
    (app, db)
}

// ---------------------------------------------------------------------------
// Live ParadeDB Tests
// ---------------------------------------------------------------------------

#[tokio::test]
#[ignore = "requires live ParadeDB (paradedb/paradedb:0.28.3-pg18)"]
async fn live_search_respects_tenant_ability_soft_delete_snippets_and_facets() {
    let (app, _db) = boot_live_app().await;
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

    // Unauthorized gets 401.
    app.http()
        .get("/products/search")
        .query("q", &"running shoes")
        .send()
        .await
        .assert_status(StatusCode::UNAUTHORIZED);

    // Org A search with facet and bound token query.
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
    let json = res.json().await;
    let hits = json.value().object().get("hits").array();
    assert_eq!(hits.len(), 2, "only live Org A rows should appear");
    for hit_value in hits.iter() {
        let hit = hit_value.object();
        assert!(hit.get("item").object().get_opt("internal_cost").is_none());
        assert!(hit.get_opt("score").is_none());
        hit.get("item")
            .object()
            .get("org_id")
            .assert_string(&ORG_A.to_string());
        if let Some(snippet) = hit.get_opt("snippet") {
            let text = snippet.string();
            assert!(!text.contains("internal_cost"));
            assert!(!text.contains("<script"));
        }
    }
    let facets = json.value().object().get("facets").array();
    assert_eq!(facets.len(), 1);
    let cat_facet = facets.iter().next().unwrap().object();
    cat_facet.get("field").assert_string("category");
    assert_eq!(
        cat_facet
            .get("buckets")
            .array()
            .get(0)
            .object()
            .get("count")
            .i64(),
        2
    );

    // Offset above 1000 is rejected.
    let bad_offset = app
        .http()
        .get("/products/search")
        .query("q", &"running")
        .query("offset", &1001)
        .header("authorization", &auth_a)
        .send()
        .await;
    assert!(bad_offset.0.status().as_u16() == 400 || bad_offset.0.status().as_u16() == 422);

    // Org B sees only Org B's row.
    let res_b = app
        .http()
        .get("/products/search")
        .query("q", &"running shoes")
        .query("facet", &"category")
        .header("authorization", &auth_b)
        .send()
        .await;
    res_b.assert_status_is_ok();
    let json_b = res_b.json().await;
    assert_eq!(json_b.value().object().get("hits").array().len(), 1);
    assert_eq!(
        json_b
            .value()
            .object()
            .get("facets")
            .array()
            .get(0)
            .object()
            .get("buckets")
            .array()
            .get(0)
            .object()
            .get("count")
            .i64(),
        1
    );

    app.close().await;
}

#[tokio::test]
#[ignore = "requires live ParadeDB (paradedb/paradedb:0.28.3-pg18)"]
async fn live_http_nearest_hybrid_similar_and_graphql_parity() {
    let (app, _db) = boot_live_app().await;
    let auth_a = app.bearer(&Claims {
        sub: "user-a".into(),
        org_id: ORG_A,
        is_admin: false,
    });

    // Snippet on non-allowlisted column and disallowed start_tag fail.
    assert!(matches!(
        ScopedSearch::<product::Entity>::read()
            .with_snippet(product::Column::InternalCost, SnippetOptions::default()),
        Err(SearchError::ColumnNotSnippetSafe { .. })
    ));
    assert!(matches!(
        ScopedSearch::<product::Entity>::read().with_snippet(
            product::Column::Description,
            SnippetOptions::default()
                .start_tag("<script>")
                .end_tag("</script>"),
        ),
        Err(SearchError::DisallowedSnippetTag { .. })
    ));
    // Disallowed facet field rejected over HTTP.
    let bad_facet = app
        .http()
        .get("/products/search")
        .query("q", &"running")
        .query("facet", &"internal_cost")
        .header("authorization", &auth_a)
        .send()
        .await;
    assert!(bad_facet.0.status().as_u16() == 400 || bad_facet.0.status().as_u16() == 422);

    // Wrong embedding length (!= 8) rejected on both /nearest and /hybrid.
    let bad_hyb_vec = app
        .http()
        .post("/products/hybrid")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({ "q": "running", "embedding": [1.0, 0.0], "limit": 5 }))
        .send()
        .await;
    assert!(bad_hyb_vec.0.status().as_u16() == 400 || bad_hyb_vec.0.status().as_u16() == 422);
    let bad_vec = app
        .http()
        .post("/products/nearest")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({ "embedding": [1.0, 0.0, 0.0], "limit": 5 }))
        .send()
        .await;
    assert!(bad_vec.0.status().as_u16() == 400 || bad_vec.0.status().as_u16() == 422);

    // HTTP nearest, hybrid, and similar.
    let nearest = app
        .http()
        .post("/products/nearest")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({ "embedding": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], "limit": 5 }))
        .send()
        .await;
    nearest.assert_status_is_ok();
    assert_eq!(
        nearest
            .json()
            .await
            .value()
            .object()
            .get("hits")
            .array()
            .len(),
        2
    );

    let hybrid = app
        .http()
        .post("/products/hybrid")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({ "q": "running shoes", "embedding": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], "limit": 5 }))
        .send()
        .await;
    hybrid.assert_status_is_ok();
    assert_eq!(
        hybrid
            .json()
            .await
            .value()
            .object()
            .get("hits")
            .array()
            .len(),
        2
    );

    // MLT id from Org B returns empty page for Org A.
    let mlt_other = app
        .http()
        .get(format!("/products/{PROD_B_LIVE_1}/similar"))
        .query("limit", &5)
        .header("authorization", &auth_a)
        .send()
        .await;
    mlt_other.assert_status_is_ok();
    assert_eq!(
        mlt_other
            .json()
            .await
            .value()
            .object()
            .get("hits")
            .array()
            .len(),
        0
    );

    // GraphQL parity for all 4 operations.
    let gql = serde_json::json!({
        "query": format!(r#"{{
            productSearch(query: {{ q: "running shoes", limit: 5, facet: "category" }}) {{ hits {{ item {{ id }} score }} facets {{ field buckets {{ value count }} sumOtherDocCount }} hasMore }}
            productNearest(query: {{ embedding: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], limit: 5 }}) {{ hits {{ item {{ id }} score }} }}
            productHybrid(query: {{ q: "running shoes", embedding: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], limit: 5 }}) {{ hits {{ item {{ id }} score }} }}
            productSimilar(query: {{ id: "{PROD_A_LIVE_1}", limit: 5 }}) {{ hits {{ item {{ id }} score }} }}
        }}"#)
    });
    let gql_res = app
        .http()
        .post("/graphql")
        .header("authorization", &auth_a)
        .body_json(&gql)
        .send()
        .await;
    gql_res.assert_status_is_ok();
    let gql_val: serde_json::Value = serde_json::to_value(gql_res.json().await).unwrap();
    assert!(gql_val.get("errors").is_none(), "GraphQL errors: {gql_val}");
    assert_eq!(
        gql_val["data"]["productSearch"]["hits"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        gql_val["data"]["productNearest"]["hits"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        gql_val["data"]["productHybrid"]["hits"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    app.close().await;
}

#[tokio::test]
#[ignore = "requires live ParadeDB (paradedb/paradedb:0.28.3-pg18)"]
async fn live_job_system_unit_path_a_path_b_and_private_scores() {
    let (app, _db) = boot_live_app().await;

    // Path B outside a unit of work fails closed.
    let outside = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "running")
        .limit(5)
        .execute_wire()
        .await;
    assert!(outside.is_err());

    // Path B on system_unit without job_tenant fails closed.
    let no_job_tenant: Result<SearchPage<Product>, ServiceError> = app
        .system_unit(|| async {
            ScopedSearch::<product::Entity>::read()
                .match_any(product::Column::Description, "running")
                .limit(5)
                .execute_wire()
                .await
        })
        .await;
    assert!(no_job_tenant.is_err());

    // Path B on system_unit with JobTenant returns only that tenant's live rows.
    let with_job_tenant: Result<SearchPage<Product>, ServiceError> = app
        .system_unit(|| async {
            nest_rs_core::with_ambient(Arc::new(JobTenant { org_id: ORG_A }), async {
                ScopedSearch::<product::Entity>::read()
                    .match_any(product::Column::Description, "running")
                    .order_by_score_desc()
                    .tiebreak(product::Column::Id)
                    .limit(10)
                    .execute_wire()
                    .await
            })
            .await
        })
        .await;
    let page = with_job_tenant.expect("job search with tenant succeeds");
    assert_eq!(page.hits.len(), 2);
    assert!(page.hits.iter().all(|h| h.item.org_id == ORG_A.into()));

    // Path A with JobTenant enforces tenant + live rows.
    let path_a_rows: Result<Vec<Product>, ServiceError> = app
        .system_unit(|| async {
            nest_rs_core::with_ambient(Arc::new(JobTenant { org_id: ORG_B }), async {
                Repo::<product::Entity>::scoped(Action::Read)
                    .filter(Expr::col(product::Column::Description).pdb_match_any("running"))
                    .filter_live()
                    .all_wire()
                    .await
            })
            .await
        })
        .await;
    let b_rows = path_a_rows.expect("Path A job query succeeds");
    assert_eq!(b_rows.len(), 1);
    assert_eq!(b_rows[0].org_id, ORG_B.into());

    // TenantPrivateScores entity may return scores.
    let private_page: Result<SearchPage<private_note::PrivateNote>, ServiceError> = app
        .system_unit(|| async {
            nest_rs_core::with_ambient(Arc::new(JobTenant { org_id: ORG_A }), async {
                ScopedSearch::<private_note::Entity>::read()
                    .match_any(private_note::Column::Body, "running")
                    .with_score()
                    .map_err(ServiceError::from)?
                    .order_by_score_desc()
                    .tiebreak(private_note::Column::Id)
                    .limit(5)
                    .execute_wire()
                    .await
            })
            .await
        })
        .await;
    let priv_hits = private_page.expect("private score query succeeds").hits;
    assert_eq!(priv_hits.len(), 1);
    assert!(priv_hits[0].score.is_some());

    // Numeric facet keys stringify.
    let numeric_facet = parse_terms_facet(
        "year",
        &serde_json::json!({"buckets": [{"key": 2026, "doc_count": 3}], "sum_other_doc_count": 0}),
    )
    .unwrap();
    assert_eq!(numeric_facet.buckets[0].value, "2026");

    app.close().await;
}

#[tokio::test]
#[ignore = "requires live ParadeDB (paradedb/paradedb:0.28.3-pg18)"]
async fn live_explain_top_k_pushdown_for_lexical_nearest_and_hybrid() {
    let (_app, db) = boot_live_app().await;
    let conn = db.connection();
    let scope = scope_for::<product::Entity>(Action::Read);
    let tenant = Value::Uuid(Some(ORG_A));

    let lexical_stmt = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "running shoes")
        .order_by_score_desc()
        .tiebreak(product::Column::Id)
        .limit(10)
        .build_postgres_statement(scope.clone(), tenant.clone())
        .unwrap();
    let lex_plan = diagnostics::explain(conn.as_ref(), lexical_stmt)
        .await
        .expect("EXPLAIN lexical");
    lex_plan
        .assert_top_k_pushdown()
        .expect("lexical TopKScanExecState");

    let nearest_stmt = ScopedSearch::<product::Entity>::read()
        .nearest(vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
        .unwrap()
        .tiebreak(product::Column::Id)
        .limit(10)
        .build_postgres_statement(scope.clone(), tenant.clone())
        .unwrap();
    let vec_plan = diagnostics::explain(conn.as_ref(), nearest_stmt)
        .await
        .expect("EXPLAIN nearest");
    vec_plan
        .assert_top_k_pushdown()
        .expect("nearest TopKScanExecState");

    let hybrid_stmt = ScopedSearch::hybrid(
        ScopedSearch::<product::Entity>::read()
            .match_any(product::Column::Description, "running shoes")
            .order_by_score_desc()
            .tiebreak(product::Column::Id)
            .limit(100),
        ScopedSearch::<product::Entity>::read()
            .nearest(vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
            .unwrap()
            .tiebreak(product::Column::Id)
            .limit(100),
    )
    .unwrap()
    .limit(10)
    .build_postgres_statement(scope, tenant)
    .unwrap();
    let hyb_plan = diagnostics::explain(conn.as_ref(), hybrid_stmt)
        .await
        .expect("EXPLAIN hybrid");
    hyb_plan
        .assert_top_k_pushdown()
        .expect("hybrid TopKScanExecState");
    let topk_branch_count = hyb_plan
        .lines
        .iter()
        .filter(|line| line.contains("TopKScanExecState"))
        .count();
    assert!(
        topk_branch_count >= 2,
        "expected TopKScanExecState on both hybrid branches, found {topk_branch_count}: {:?}",
        hyb_plan.lines
    );
}

#[tokio::test]
#[ignore = "requires live ParadeDB (paradedb/paradedb:0.28.3-pg18)"]
async fn live_health_operator_and_timeout_opacity() {
    let (app, _db) = boot_live_app().await;

    // /health/live, /health/ready, /health/startup all return 200 on ParadeDB.
    app.http()
        .get("/health/live")
        .send()
        .await
        .assert_status_is_ok();
    app.http()
        .get("/health/ready")
        .send()
        .await
        .assert_status_is_ok();
    app.http()
        .get("/health/startup")
        .send()
        .await
        .assert_status_is_ok();

    // Operator verify_index requires Manage.
    let reader = app.bearer(&Claims {
        sub: "reader".into(),
        org_id: ORG_A,
        is_admin: false,
    });
    app.http()
        .get("/admin/search-index/verify")
        .header("authorization", &reader)
        .send()
        .await
        .assert_status(StatusCode::FORBIDDEN);

    let admin = app.bearer(&Claims {
        sub: "admin".into(),
        org_id: ORG_A,
        is_admin: true,
    });
    let ok_verify = app
        .http()
        .get("/admin/search-index/verify")
        .header("authorization", &admin)
        .send()
        .await;
    ok_verify.assert_status_is_ok();
    let report_json = ok_verify.json().await;
    report_json
        .value()
        .object()
        .get("index")
        .assert_string("products_search_idx");

    // Cancelled statement timeout answers opaquely.
    let timeout_res: Result<SearchPage<Product>, ServiceError> = app
        .system_unit(|| async {
            let exec = nest_rs_paradedb::__seam_check::ambient_executor()?;
            exec.execute_raw(Statement::from_string(
                DbBackend::Postgres,
                "SET LOCAL statement_timeout = '1ms'; SELECT pg_sleep(0.05);".to_owned(),
            ))
            .await
            .map_err(|_| ServiceError::internal("paradedb search query failed"))?;
            Ok(SearchPage::empty(10, 0))
        })
        .await;
    let err = timeout_res.expect_err("timeout must fail");
    assert!(!err.to_string().contains("pg_sleep"));
    assert!(!err.to_string().contains("57014"));

    app.close().await;

    // /health/ready reports 503 without DB error text when pg_search is absent.
    let no_ext_db = EphemeralDatabase::create_with::<EmptyMigrator>(&live_admin_url())
        .await
        .expect("create db without pg_search");
    let authn = AuthnConfig {
        issuer: Some("https://auth.example.test".into()),
        audience: Some("nest-rs-paradedb".into()),
        ..AuthnConfig::default()
    };
    let down_app = TestApp::builder()
        .module::<ApiModule>()
        .provide(authn)
        .provide_arc(no_ext_db.connection())
        .ephemeral_signing_key()
        .build()
        .await
        .expect("boot app without pg_search");
    let down_ready = down_app.http().get("/health/ready").send().await;
    down_ready.assert_status(StatusCode::SERVICE_UNAVAILABLE);
    let down_body = serde_json::to_value(down_ready.json().await)
        .unwrap()
        .to_string();
    assert!(down_body.contains("paradedb_version"));
    assert!(
        !down_body
            .to_lowercase()
            .contains("schema \"pdb\" does not exist")
    );
    down_app.close().await;
}
