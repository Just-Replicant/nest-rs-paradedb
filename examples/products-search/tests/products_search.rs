//! Unit and live ParadeDB integration tests for the `products-search`
//! standalone NestRS 7.0.16 example application.

use std::collections::HashSet;
use std::sync::Arc;

use nest_rs::authn::AuthnConfig;
use nest_rs::http::StatusCode;
use nest_rs_paradedb::dto::{HybridQuery, NearestQuery, SearchQuery, SimilarQuery};
use nest_rs_paradedb::{
    SearchTenant, SearchVector, SearchableColumn, SearchableFacet, verify_index_report,
};
use nest_rs_testing::{EphemeralDatabase, TestApp};
use products_search::authn::Claims;
use products_search::jobs::JobTenant;
use products_search::migration::{ConcurrentRebuildMigrator, Migrator, build_products_index};
use products_search::module::ApiModule;
use products_search::products::search_service::ProductsSearchService;
use products_search::products::{PRODUCTS_SEARCH_INDEX, PRODUCTS_SEARCH_INDEX_V2, entity};
use products_search::seed::{
    ORG_A, ORG_B, PROD_A_RUNNER, PROD_A_TOMBSTONED, PROD_B_RUNNER, demo_products, seed_products,
};
use sea_orm::prelude::PgVector;
use sea_orm_migration::MigratorTrait;
use sea_orm_paradedb::indexing::VectorMetric;

#[test]
fn entity_traits_and_seed_invariants_match_plan() {
    assert!(entity::Column::Title.is_snippet_safe());
    assert!(entity::Column::Description.is_snippet_safe());
    assert!(!entity::Column::InternalCost.is_snippet_safe());
    assert!(!entity::Column::Embedding.is_snippet_safe());

    assert!(entity::Entity::is_facet_safe("category"));
    assert!(!entity::Entity::is_facet_safe("internal_cost"));
    assert!(!entity::Entity::is_facet_safe("org_id"));

    assert!(matches!(
        entity::Entity::tenant_column(),
        entity::Column::OrgId
    ));
    assert!(matches!(
        entity::Entity::vector_column(),
        entity::Column::Embedding
    ));
    assert_eq!(entity::Entity::dimensions(), 8);
    assert_eq!(entity::Entity::metric(), VectorMetric::Cosine);

    // Without ambient Claims or JobTenant, tenant resolution fails closed.
    assert!(entity::Entity::tenant_id().is_err());
    assert!(entity::Entity::job_tenant().is_err());
}

#[test]
fn seed_data_ids_are_unique_and_cover_both_tenants_and_categories() {
    let rows = demo_products();
    let unique_ids: HashSet<_> = rows.iter().map(|r| r.id).collect();
    assert_eq!(
        unique_ids.len(),
        rows.len(),
        "seed product ids must be unique"
    );

    assert!(rows.iter().any(|r| r.org_id == ORG_A && !r.soft_deleted));
    assert!(rows.iter().any(|r| r.org_id == ORG_A && r.soft_deleted));
    assert!(rows.iter().any(|r| r.org_id == ORG_B && !r.soft_deleted));
    assert!(
        rows.iter()
            .any(|r| r.org_id == ORG_A && r.description.contains("running shoes"))
    );
    assert!(
        rows.iter()
            .any(|r| r.org_id == ORG_B && r.description.contains("running shoes"))
    );
    assert!(
        rows.iter()
            .any(|r| r.org_id == ORG_A && r.description.contains("<script"))
    );
    assert!(rows.iter().any(|r| r.category == "footwear"));
    assert!(rows.iter().any(|r| r.category == "apparel"));
    assert!(
        rows.iter()
            .all(|r| r.embedding.len() == 8 && r.embedding.iter().all(|v| v.is_finite()))
    );
}

#[test]
fn product_wire_projection_exposes_only_safe_fields_and_fails_closed_without_ability() {
    let model = entity::Model {
        id: PROD_A_RUNNER,
        org_id: ORG_A,
        title: "Aero Running Shoes".into(),
        description: "Lightweight running shoes".into(),
        category: "footwear".into(),
        embedding: PgVector::from(vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        internal_cost: 4200,
        deleted_at: None,
    };

    // Accessing the five #[expose] fields proves internal_cost, embedding,
    // and deleted_at are omitted from the Product wire struct.
    let wire = entity::Product::from(&model);
    assert_eq!(wire.id, PROD_A_RUNNER.into());
    assert_eq!(wire.org_id, ORG_A.into());
    assert_eq!(wire.title, "Aero Running Shoes");
    assert_eq!(wire.description, "Lightweight running shoes");
    assert_eq!(wire.category, "footwear");

    // Without an ambient NestRS Ability, #[expose] refuses to serialize on the wire.
    assert!(serde_json::to_value(&wire).is_err());
}

#[tokio::test]
async fn search_service_fails_closed_outside_unit_of_work_and_rejects_bad_vector_len() {
    let svc = ProductsSearchService;

    assert!(
        svc.search(SearchQuery {
            q: "running shoes".into(),
            limit: Some(10),
            offset: None,
            facet: Some("category".into()),
            category: None,
        })
        .await
        .is_err()
    );

    // Wrong embedding length (4 != 8) must be rejected immediately.
    assert!(
        svc.nearest(NearestQuery {
            embedding: vec![1.0, 0.0, 0.0, 0.0],
            limit: Some(10),
            offset: None,
        })
        .await
        .is_err()
    );

    // Valid embedding length still fails closed outside a unit of work.
    assert!(
        svc.nearest(NearestQuery {
            embedding: vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            limit: Some(10),
            offset: None,
        })
        .await
        .is_err()
    );

    assert!(
        svc.hybrid(HybridQuery {
            q: "running shoes".into(),
            embedding: vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            limit: Some(10),
            offset: None,
        })
        .await
        .is_err()
    );

    assert!(
        svc.similar(SimilarQuery {
            id: PROD_A_RUNNER,
            limit: Some(10),
            offset: None,
        })
        .await
        .is_err()
    );
}

#[test]
fn shared_index_spec_renders_partitioned_partial_vector_bm25_ddl() {
    let initial_idx = build_products_index(PRODUCTS_SEARCH_INDEX).if_not_exists();
    assert!(initial_idx.requires_vector_scalar_partition_guc());
    let initial_sql = initial_idx.build_sql().expect("render initial index SQL");
    assert!(initial_sql.contains("USING paradedb"), "sql: {initial_sql}");
    assert!(
        initial_sql.contains("vector_cosine_ops"),
        "sql: {initial_sql}"
    );
    assert!(initial_sql.contains("pdb.literal"), "sql: {initial_sql}");
    assert!(initial_sql.contains("partition_by"), "sql: {initial_sql}");
    assert!(initial_sql.contains("deleted_at"), "sql: {initial_sql}");
    assert!(initial_sql.contains("embedding"), "sql: {initial_sql}");
    assert!(
        initial_sql.contains("target_segment_count"),
        "sql: {initial_sql}"
    );

    let concurrent_sql = build_products_index(PRODUCTS_SEARCH_INDEX_V2)
        .concurrently()
        .build_sql()
        .expect("render concurrent index SQL");
    assert!(
        concurrent_sql.contains("CONCURRENTLY"),
        "sql: {concurrent_sql}"
    );
    assert!(
        concurrent_sql.contains(PRODUCTS_SEARCH_INDEX_V2),
        "sql: {concurrent_sql}"
    );
}

#[test]
fn concurrent_rebuild_migration_disables_transactions() {
    let migrations = ConcurrentRebuildMigrator::migrations();
    assert_eq!(migrations.len(), 2);
    assert_eq!(migrations[1].use_transaction(), Some(false));
    assert_ne!(migrations[0].name(), migrations[1].name());
    assert_eq!(Migrator::migrations().len(), 1);
}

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

#[tokio::test]
#[ignore = "requires live ParadeDB (paradedb/paradedb:0.28.3-pg18) via DATABASE_URL"]
async fn example_app_end_to_end_http_graphql_health_and_concurrent_rebuild() {
    let eph = EphemeralDatabase::create_with::<Migrator>(&live_admin_url())
        .await
        .expect("create ephemeral database");
    seed_products(eph.connection().as_ref())
        .await
        .expect("seed demo products");

    let authn = AuthnConfig {
        issuer: Some("https://auth.example.test".into()),
        audience: Some("nest-rs-paradedb".into()),
        ..AuthnConfig::default()
    };

    let app = TestApp::builder()
        .module::<ApiModule>()
        .provide(authn)
        .provide_arc(eph.connection())
        .ephemeral_signing_key()
        .build()
        .await
        .expect("build example ApiModule");

    let auth_a = app.bearer(&Claims {
        sub: "alice".into(),
        org_id: ORG_A,
        is_admin: true,
    });
    let auth_b = app.bearer(&Claims {
        sub: "bob".into(),
        org_id: ORG_B,
        is_admin: false,
    });

    // 1. HTTP lexical search: tenant-scoped, soft-delete excluded, XSS escaped, facets scoped, no score.
    let res = app
        .http()
        .get("/products/search")
        .query("q", &"running shoes")
        .query("facet", &"category")
        .header("authorization", &auth_a)
        .send()
        .await;
    res.assert_status(StatusCode::OK);
    let body = res.json().await;
    let hits = body.value().object().get("hits").array();
    assert_eq!(hits.len(), 2);
    for hit_val in hits.iter() {
        let hit = hit_val.object();
        let item = hit.get("item").object();
        item.get("org_id").assert_string(&ORG_A.to_string());
        assert!(item.get_opt("internal_cost").is_none());
        assert!(item.get_opt("deleted_at").is_none());
        assert!(hit.get_opt("score").is_none());
        if let Some(snippet) = hit.get_opt("snippet") {
            let s = snippet.string();
            assert!(!s.contains("<script"));
        }
    }

    // 2. Unauthorized caller gets 401.
    app.http()
        .get("/products/search")
        .query("q", &"running")
        .send()
        .await
        .assert_status(StatusCode::UNAUTHORIZED);

    // 3. Path A filter endpoint returns only org-a live rows.
    let filter_res = app
        .http()
        .get("/products/filter")
        .query("q", &"running shoes")
        .header("authorization", &auth_a)
        .send()
        .await;
    filter_res.assert_status(StatusCode::OK);
    assert_eq!(filter_res.json().await.value().array().len(), 2);

    // 4. Vector nearest & Hybrid RRF endpoints.
    let nearest_res = app
        .http()
        .post("/products/nearest")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({
            "embedding": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            "limit": 10
        }))
        .send()
        .await;
    nearest_res.assert_status(StatusCode::OK);
    assert!(
        !nearest_res
            .json()
            .await
            .value()
            .object()
            .get("hits")
            .array()
            .is_empty()
    );

    let hybrid_res = app
        .http()
        .post("/products/hybrid")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({
            "q": "running shoes",
            "embedding": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            "limit": 10
        }))
        .send()
        .await;
    hybrid_res.assert_status(StatusCode::OK);
    assert!(
        !hybrid_res
            .json()
            .await
            .value()
            .object()
            .get("hits")
            .array()
            .is_empty()
    );

    // 5. More Like This: foreign tenant id and tombstoned id both return empty pages.
    let foreign_mlt = app
        .http()
        .get(format!("/products/{PROD_B_RUNNER}/similar"))
        .header("authorization", &auth_a)
        .send()
        .await;
    foreign_mlt.assert_status(StatusCode::OK);
    assert!(
        foreign_mlt
            .json()
            .await
            .value()
            .object()
            .get("hits")
            .array()
            .is_empty()
    );

    let deleted_mlt = app
        .http()
        .get(format!("/products/{PROD_A_TOMBSTONED}/similar"))
        .header("authorization", &auth_a)
        .send()
        .await;
    deleted_mlt.assert_status(StatusCode::OK);
    assert!(
        deleted_mlt
            .json()
            .await
            .value()
            .object()
            .get("hits")
            .array()
            .is_empty()
    );

    let valid_mlt = app
        .http()
        .get(format!("/products/{PROD_A_RUNNER}/similar"))
        .header("authorization", &auth_a)
        .send()
        .await;
    valid_mlt.assert_status(StatusCode::OK);

    // 6. Operator verify_index requires Manage (admin passes, non-admin forbidden).
    let admin_verify = app
        .http()
        .get("/admin/search-index/verify")
        .header("authorization", &auth_a)
        .send()
        .await;
    admin_verify.assert_status(StatusCode::OK);
    admin_verify
        .json()
        .await
        .value()
        .object()
        .get("index")
        .assert_string("products_search_idx");

    let non_admin_verify = app
        .http()
        .get("/admin/search-index/verify")
        .header("authorization", &auth_b)
        .send()
        .await;
    non_admin_verify.assert_status(StatusCode::FORBIDDEN);

    // 7. Health readiness probe succeeds against ParadeDB 0.28.3.
    let ready = app.http().get("/health/ready").send().await;
    ready.assert_status(StatusCode::OK);

    // 8. GraphQL parity check.
    let gql = app
        .http()
        .post("/graphql")
        .header("authorization", &auth_a)
        .body_json(&serde_json::json!({
            "query": "query { productSearch(query: { q: \"running shoes\", facet: \"category\" }) { hits { item { id orgId title } snippet } facets { field buckets { value count } } hasMore } }"
        }))
        .send()
        .await;
    gql.assert_status(StatusCode::OK);
    assert!(
        gql.json()
            .await
            .value()
            .object()
            .get_opt("errors")
            .is_none()
    );

    // 9. Background Job system_unit fails closed without JobTenant and succeeds with it.
    let svc = app
        .container()
        .get::<ProductsSearchService>()
        .expect("resolve ProductsSearchService");
    let no_tenant_res = app
        .system_unit(|| {
            let svc = svc.clone();
            async move {
                svc.search(SearchQuery {
                    q: "running shoes".into(),
                    limit: Some(10),
                    offset: None,
                    facet: None,
                    category: None,
                })
                .await
            }
        })
        .await;
    assert!(no_tenant_res.is_err());

    let with_tenant_res = app
        .system_unit(|| {
            let svc = svc.clone();
            async move {
                nest_rs::core::with_ambient(Arc::new(JobTenant { org_id: ORG_A }), async move {
                    svc.search(SearchQuery {
                        q: "running shoes".into(),
                        limit: Some(10),
                        offset: None,
                        facet: None,
                        category: None,
                    })
                    .await
                })
                .await
            }
        })
        .await;
    assert_eq!(with_tenant_res.expect("job search").hits.len(), 2);

    // 10. Concurrent rebuild migration runs cleanly outside a transaction,
    //     the replacement index passes verify_index, and search still succeeds.
    ConcurrentRebuildMigrator::up(eph.connection().as_ref(), None)
        .await
        .expect("run concurrent rebuild migration");
    let v2_report = verify_index_report(
        eph.connection().as_ref(),
        PRODUCTS_SEARCH_INDEX_V2,
        Default::default(),
    )
    .await
    .expect("verify rebuilt v2 index");
    assert!(v2_report.all_passed());

    let post_rebuild = app
        .http()
        .get("/products/search")
        .query("q", &"running shoes")
        .header("authorization", &auth_a)
        .send()
        .await;
    post_rebuild.assert_status(StatusCode::OK);
    assert_eq!(
        post_rebuild
            .json()
            .await
            .value()
            .object()
            .get("hits")
            .array()
            .len(),
        2
    );
}
