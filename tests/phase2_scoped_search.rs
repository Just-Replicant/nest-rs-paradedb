//! Comprehensive Phase 2 tests covering Path A, Path B (`ScopedSearch`),
//! tenant/job isolation, soft-delete partial-index predicates, snippet security,
//! terms facets, vector nearest neighbors, hybrid RRF with outer re-filter,
//! More Like This visibility gating, score opt-in, and Top-K pagination.

use std::sync::Arc;

use nest_rs_authz::{__private::install_ability, AbilityBuilder, Action};
use nest_rs_core::AmbientValue;
use nest_rs_paradedb::dto::SearchHit;
use nest_rs_paradedb::sea_orm_paradedb::indexing::VectorMetric;
use nest_rs_paradedb::sea_orm_paradedb::prelude::*;
use nest_rs_paradedb::sea_orm_paradedb::search::SnippetOptions;
use nest_rs_paradedb::{
    RepoParadeDbExt, ScopedSearch, SearchError, SearchTenant, SearchVector, SearchableColumn,
    SearchableFacet, TenantPrivateScores,
};
use nest_rs_seaorm::sea_orm::sea_query::{
    ArrayType, BinOper, Condition, Expr, ExprTrait, Func, Value,
};
use nest_rs_seaorm::sea_orm::{ColumnTrait, EntityTrait};
use nest_rs_seaorm::{Repo, ServiceError, expose, scope_for};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Test ambient claims & job tenant
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct TestClaims {
    org_id: Uuid,
}

impl AmbientValue for TestClaims {}

#[derive(Clone, Debug)]
struct TestJobTenant {
    org_id: Uuid,
}

impl AmbientValue for TestJobTenant {}

// ---------------------------------------------------------------------------
// Entity 1: Soft-deletable shared-index Product (no TenantPrivateScores)
// ---------------------------------------------------------------------------

mod product {
    use super::*;
    use nest_rs_seaorm::sea_orm;
    use sea_orm::entity::prelude::*;

    #[expose(name = "Product", soft_delete)]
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
            nest_rs_core::ambient::<TestClaims>()
                .map(|c| Value::from(c.org_id))
                .ok_or(SearchError::MissingTenant)
        }

        fn job_tenant() -> Result<Value, SearchError> {
            nest_rs_core::ambient::<TestJobTenant>()
                .map(|t| Value::from(t.org_id))
                .ok_or(SearchError::MissingTenant)
        }
    }

    impl SearchVector<Entity> for Entity {
        fn vector_column() -> Column {
            // Reuses Description column identifier for offline SQL-generation tests.
            Column::Description
        }

        fn dimensions() -> usize {
            4
        }

        fn metric() -> VectorMetric {
            VectorMetric::Cosine
        }
    }
}

// ---------------------------------------------------------------------------
// Entity 2: Non-soft-deletable tenant-private entity (with TenantPrivateScores)
// ---------------------------------------------------------------------------

mod private_doc {
    use super::*;
    use nest_rs_seaorm::sea_orm;
    use sea_orm::entity::prelude::*;

    #[expose(name = "PrivateDoc")]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "private_docs")]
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

    impl SearchableColumn<Entity> for Column {
        fn is_snippet_safe(self) -> bool {
            matches!(self, Column::Body)
        }
    }

    impl SearchTenant<Entity> for Entity {
        fn tenant_column() -> Column {
            Column::OrgId
        }

        fn tenant_id() -> Result<Value, SearchError> {
            nest_rs_core::ambient::<TestClaims>()
                .map(|c| Value::from(c.org_id))
                .ok_or(SearchError::MissingTenant)
        }

        fn job_tenant() -> Result<Value, SearchError> {
            nest_rs_core::ambient::<TestJobTenant>()
                .map(|t| Value::from(t.org_id))
                .ok_or(SearchError::MissingTenant)
        }
    }

    impl TenantPrivateScores<Entity> for Entity {}
}

fn ability_for_org(org_id: Uuid) -> Arc<nest_rs_authz::Ability> {
    let mut ab = AbilityBuilder::new();
    ab.can(Action::Read, product::Entity)
        .when(move |p| p.eq(product::Column::OrgId, org_id));
    ab.can(Action::Read, private_doc::Entity)
        .when(move |p| p.eq(private_doc::Column::OrgId, org_id));
    Arc::new(ab.build().expect("valid ability"))
}

// ---------------------------------------------------------------------------
// Lexical, snippet, facet, extra filter, and Top-K SQL tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn lexical_search_emits_scope_live_tenant_snippet_facet_and_topk_limit() {
    let org_id = Uuid::now_v7();
    let ability = ability_for_org(org_id);

    let stmt = install_ability(ability, async move {
        let scope = scope_for::<product::Entity>(Action::Read);
        ScopedSearch::<product::Entity>::read()
            .match_any(product::Column::Description, "running shoes")
            .filter(product::Column::Category.eq("footwear"))
            .expect("bound filter must pass")
            .with_snippet(
                product::Column::Description,
                SnippetOptions::default()
                    .start_tag("<mark>")
                    .end_tag("</mark>")
                    .max_num_chars(140),
            )
            .expect("allowlisted snippet column and tag must pass")
            .with_terms_facet("category", 10)
            .expect("allowlisted facet must pass")
            .order_by_score_desc()
            .tiebreak(product::Column::Id)
            .limit(10)
            .offset(20)
            .build_postgres_statement(scope, Value::from(org_id))
            .expect("statement build must succeed")
    })
    .await;

    let sql = stmt.sql;
    assert!(
        sql.contains("deleted_at\" IS NULL"),
        "soft-delete partial-index predicate missing: {sql}"
    );
    assert!(
        sql.contains("\"products\".\"org_id\" ="),
        "tenant equality missing: {sql}"
    );
    assert!(sql.contains("|||"), "match_any operator missing: {sql}");
    assert!(
        sql.contains("pdb.snippet("),
        "snippet projection missing: {sql}"
    );
    assert!(
        sql.contains("__nest_pdb_snippet"),
        "snippet alias missing: {sql}"
    );
    assert!(
        sql.contains("pdb.agg(") && sql.contains("OVER ()"),
        "window facet missing: {sql}"
    );
    assert!(
        sql.contains("ORDER BY pdb.score("),
        "internal Top-K score order missing: {sql}"
    );
    assert!(
        !sql.contains("__nest_pdb_score"),
        "shared-index query must not project score: {sql}"
    );
    assert!(
        sql.contains("LIMIT 31") || sql.contains("LIMIT $"),
        "Top-K LIMIT offset+limit+1 (31) missing: {sql}"
    );
    assert!(
        !sql.contains("OFFSET"),
        "Top-K pagination must skip offset in Rust without SQL OFFSET: {sql}"
    );
}

#[tokio::test]
async fn non_soft_deletable_tenant_private_entity_emits_no_deleted_at_and_projects_score() {
    let org_id = Uuid::now_v7();
    let ability = ability_for_org(org_id);

    let stmt = install_ability(ability, async move {
        let scope = scope_for::<private_doc::Entity>(Action::Read);
        ScopedSearch::<private_doc::Entity>::read()
            .match_all(private_doc::Column::Body, "rust paradedb")
            .with_score()
            .expect("TenantPrivateScores entity may opt into score")
            .order_by_score_desc()
            .limit(5)
            .build_postgres_statement(scope, Value::from(org_id))
            .expect("statement build must succeed")
    })
    .await;

    let sql = stmt.sql;
    assert!(
        !sql.contains("deleted_at"),
        "non-soft-deletable entity must not emit deleted_at: {sql}"
    );
    assert!(sql.contains("&&&"), "match_all operator missing: {sql}");
    assert!(
        sql.contains("__nest_pdb_score"),
        "opt-in score alias missing: {sql}"
    );
}

#[test]
fn snippet_allowlist_tag_allowlist_and_limit_enforcement() {
    // Hidden column rejected
    let err = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "shoes")
        .with_snippet(product::Column::InternalCost, SnippetOptions::default())
        .expect_err("hidden column must fail snippet allowlist");
    assert!(matches!(err, SearchError::ColumnNotSnippetSafe { .. }));

    // Disallowed tag rejected
    let err = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "shoes")
        .with_snippet(
            product::Column::Description,
            SnippetOptions::default()
                .start_tag("<script>")
                .end_tag("</script>"),
        )
        .expect_err("script tag must fail allowlist");
    assert!(matches!(err, SearchError::DisallowedSnippetTag { .. }));

    // Missing LIMIT rejected on snippet query
    let err = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "shoes")
        .with_snippet(product::Column::Description, SnippetOptions::default())
        .expect("allowlisted column")
        .build_postgres_statement(Condition::all(), Value::from(Uuid::nil()))
        .expect_err("snippet query without explicit LIMIT must fail");
    assert!(matches!(err, SearchError::SnippetRequiresLimit));
}

#[test]
fn facet_allowlist_and_size_bounds_enforced() {
    let err = ScopedSearch::<product::Entity>::read()
        .with_terms_facet("internal_cost", 10)
        .expect_err("unlisted facet field must fail");
    assert!(matches!(err, SearchError::FacetNotAllowed { .. }));

    let err = ScopedSearch::<product::Entity>::read()
        .with_terms_facet("category", 0)
        .expect_err("facet size 0 must fail");
    assert!(matches!(err, SearchError::InvalidFacetSize { size: 0 }));

    let err = ScopedSearch::<product::Entity>::read()
        .with_terms_facet("category", 51)
        .expect_err("facet size 51 must fail");
    assert!(matches!(err, SearchError::InvalidFacetSize { size: 51 }));
}

#[test]
fn custom_sql_fragments_and_uncontained_values_are_refused() {
    let err = ScopedSearch::<product::Entity>::read()
        .filter(Expr::cust("1 = 1"))
        .expect_err("custom SQL fragment must be refused");
    assert!(matches!(err, SearchError::CustomSqlFragment));
    assert!(matches!(
        ServiceError::from(err),
        ServiceError::Internal { .. }
    ));

    let bad_enum = Value::Array(
        ArrayType::Enum(Box::new(Arc::from(r#"bad"enum"#))),
        Some(Box::new(vec![])),
    );
    let err = ScopedSearch::<product::Entity>::read()
        .filter(product::Column::Category.eq(bad_enum))
        .expect_err("unsafe enum type name must fail containment");
    assert!(matches!(err, SearchError::UncontainedValue));
}

#[tokio::test]
async fn vector_nearest_validation_and_sql_generation() {
    // Empty vector
    assert!(matches!(
        ScopedSearch::<product::Entity>::read().nearest(vec![]),
        Err(SearchError::EmptyQueryVector)
    ));
    // Dimension mismatch
    assert!(matches!(
        ScopedSearch::<product::Entity>::read().nearest(vec![0.1, 0.2]),
        Err(SearchError::VectorDimensionMismatch {
            expected: 4,
            actual: 2
        })
    ));
    // Non-finite value
    assert!(matches!(
        ScopedSearch::<product::Entity>::read().nearest(vec![0.1, f32::NAN, 0.3, 0.4]),
        Err(SearchError::NonFiniteVectorValue)
    ));
    // Mixed score and vector order
    assert!(matches!(
        ScopedSearch::<product::Entity>::read()
            .order_by_score_desc()
            .nearest(vec![0.1, 0.2, 0.3, 0.4]),
        Err(SearchError::MixedScoreAndVectorOrder)
    ));

    let org_id = Uuid::now_v7();
    let ability = ability_for_org(org_id);
    let stmt = install_ability(ability, async move {
        let scope = scope_for::<product::Entity>(Action::Read);
        ScopedSearch::<product::Entity>::read()
            .nearest(vec![0.1, 0.2, 0.3, 0.4])
            .expect("valid 4-dim vector")
            .tiebreak(product::Column::Id)
            .limit(10)
            .build_postgres_statement(scope, Value::from(org_id))
            .expect("vector SQL build must succeed")
    })
    .await;

    let sql = stmt.sql;
    assert!(
        sql.contains("pdb.all()"),
        "vector nearest must AND pdb.all(): {sql}"
    );
    assert!(
        sql.contains("ASC NULLS LAST"),
        "vector nearest must order ASC NULLS LAST: {sql}"
    );
    assert!(
        sql.contains("deleted_at\" IS NULL"),
        "soft-delete missing on vector nearest: {sql}"
    );
    assert!(
        sql.contains("\"products\".\"org_id\" ="),
        "tenant equality missing on vector nearest: {sql}"
    );
}

#[tokio::test]
async fn hybrid_rrf_validation_and_outer_refilter_sql() {
    let lexical = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "trail shoes")
        .order_by_score_desc()
        .tiebreak(product::Column::Id)
        .limit(80);
    let vector = ScopedSearch::<product::Entity>::read()
        .nearest(vec![0.25, 0.5, 0.25, 0.0])
        .expect("valid vector")
        .tiebreak(product::Column::Id)
        .limit(90);

    // Invalid k and weights rejected
    let h_err = ScopedSearch::hybrid(lexical.clone(), vector.clone())
        .expect("valid hybrid")
        .hybrid_k(0)
        .expect_err("k = 0 must fail");
    assert!(matches!(h_err, SearchError::InvalidRrfK { k: 0 }));

    let w_err = ScopedSearch::hybrid(lexical.clone(), vector.clone())
        .expect("valid hybrid")
        .hybrid_weights(0.0, 1.0)
        .expect_err("weight <= 0 must fail");
    assert!(matches!(w_err, SearchError::InvalidRrfWeight { .. }));

    let org_id = Uuid::now_v7();
    let ability = ability_for_org(org_id);
    let stmt = install_ability(ability, async move {
        let scope = scope_for::<product::Entity>(Action::Read);
        ScopedSearch::hybrid(lexical, vector)
            .expect("valid hybrid")
            .hybrid_k(40)
            .expect("k = 40 valid")
            .hybrid_weights(2.5, 0.5)
            .expect("weights valid")
            .limit(15)
            .offset(5)
            .build_postgres_statement(scope, Value::from(org_id))
            .expect("hybrid SQL build must succeed")
    })
    .await;

    let sql = stmt.sql;
    assert!(
        sql.contains("WITH \"__nest_pdb_rrf\" AS (WITH \"text\" AS"),
        "outer RRF CTE missing: {sql}"
    );
    assert!(
        sql.contains("2.5 / (40 + \"rank\")"),
        "custom text weight and k missing: {sql}"
    );
    assert!(
        sql.contains("0.5 / (40 + \"rank\")"),
        "custom vector weight and k missing: {sql}"
    );
    assert!(
        sql.contains("INNER JOIN \"products\" ON \"__nest_pdb_rrf\".\"id\" = \"products\".\"id\""),
        "outer join on entity table missing: {sql}"
    );
    // Outer WHERE must reapply both Ability/live-row and tenant filters after the CTE join
    let outer_part = sql
        .rsplit("INNER JOIN \"products\"")
        .next()
        .expect("outer join section");
    assert!(
        outer_part.contains("WHERE"),
        "outer WHERE missing: {outer_part}"
    );
    assert!(
        outer_part.contains("deleted_at\" IS NULL"),
        "outer soft-delete re-filter missing: {outer_part}"
    );
    assert!(
        outer_part.contains("\"products\".\"org_id\" ="),
        "outer tenant re-filter missing: {outer_part}"
    );
}

#[tokio::test]
async fn more_like_this_id_emits_predicate_with_scope_and_tenant() {
    let org_id = Uuid::now_v7();
    let ref_id = Uuid::now_v7();
    let ability = ability_for_org(org_id);

    let stmt = install_ability(ability, async move {
        let scope = scope_for::<product::Entity>(Action::Read);
        ScopedSearch::<product::Entity>::read()
            .more_like_this_id(product::Column::Id, ref_id)
            .expect("valid MLT id")
            .order_by_score_desc()
            .tiebreak(product::Column::Id)
            .limit(10)
            .build_postgres_statement(scope, Value::from(org_id))
            .expect("MLT SQL build must succeed")
    })
    .await;

    let sql = stmt.sql;
    assert!(
        sql.contains("pdb.more_like_this("),
        "MLT predicate missing: {sql}"
    );
    assert!(
        sql.contains("deleted_at\" IS NULL"),
        "MLT soft-delete predicate missing: {sql}"
    );
    assert!(
        sql.contains("\"products\".\"org_id\" ="),
        "MLT tenant predicate missing: {sql}"
    );
}

#[tokio::test]
async fn execute_wire_fails_closed_without_ambient_executor() {
    let err = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "shoes")
        .limit(10)
        .execute_wire()
        .await
        .expect_err("must fail closed outside unit of work");
    assert!(matches!(err, ServiceError::Internal { .. }));
}

#[tokio::test]
async fn path_a_all_wire_and_filter_tenant_fail_closed_without_tenant() {
    // filter_tenant fails closed without ability/tenant
    let err = match Repo::<product::Entity>::scoped(Action::Read)
        .filter_live()
        .filter_tenant()
    {
        Err(err) => err,
        Ok(_) => panic!("filter_tenant must fail closed without tenant"),
    };
    assert!(matches!(err, SearchError::MissingTenant));

    // all_wire fails closed without tenant
    let err = Repo::<product::Entity>::scoped(Action::Read)
        .filter(product::Column::Description.pdb_match_any("shoes"))
        .limit(10)
        .all_wire()
        .await
        .expect_err("all_wire must fail closed without tenant");
    assert!(matches!(err, ServiceError::Internal { .. }));
}

#[test]
fn search_hit_omits_score_key_from_json_when_none_and_includes_when_some() {
    let hit_no_score = SearchHit {
        item: "wire-item",
        snippet: Some("<b>shoes</b>".into()),
        score: None,
    };
    let v = serde_json::to_value(&hit_no_score).expect("serialize hit");
    assert!(
        v.get("score").is_none(),
        "score key must be omitted when None: {v}"
    );

    let hit_with_score = SearchHit {
        item: "wire-item",
        snippet: None,
        score: Some(1.75),
    };
    let v2 = serde_json::to_value(&hit_with_score).expect("serialize hit");
    assert_eq!(v2.get("score").and_then(|s| s.as_f64()), Some(1.75));
}

#[test]
fn custom_sql_smuggling_via_case_custom_binop_and_custom_func_are_refused() {
    let case_expr = Expr::case(Expr::cust("1 = 1"), 1).finally(0);
    assert!(matches!(
        ScopedSearch::<product::Entity>::read().filter(Expr::Case(Box::new(case_expr))),
        Err(SearchError::CustomSqlFragment)
    ));

    let custom_op = Expr::col(product::Column::Category)
        .binary(BinOper::Custom("= 'footwear' OR 1 = 1 --"), Expr::val("x"));
    assert!(matches!(
        ScopedSearch::<product::Entity>::read().filter(custom_op),
        Err(SearchError::CustomSqlFragment)
    ));

    let custom_func = Func::cust("pg_sleep").arg(Expr::val(1));
    assert!(matches!(
        ScopedSearch::<product::Entity>::read().filter(Expr::from(custom_func)),
        Err(SearchError::CustomSqlFragment)
    ));
}

#[test]
fn hybrid_rejects_snippets_facets_and_scores() {
    let lexical = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "shoes")
        .limit(50);
    let vector = ScopedSearch::<product::Entity>::read()
        .nearest(vec![0.1, 0.2, 0.3, 0.4])
        .expect("valid vector")
        .limit(50);

    // Snippet on hybrid builder rejected
    let err = ScopedSearch::hybrid(lexical.clone(), vector.clone())
        .expect("valid hybrid")
        .with_snippet(product::Column::Description, SnippetOptions::default())
        .expect_err("snippets on hybrid must fail");
    assert!(matches!(err, SearchError::InvalidHybridConfig(_)));

    // Facet on hybrid builder rejected
    let err = ScopedSearch::hybrid(lexical.clone(), vector.clone())
        .expect("valid hybrid")
        .with_terms_facet("category", 10)
        .expect_err("facets on hybrid must fail");
    assert!(matches!(err, SearchError::InvalidHybridConfig(_)));

    // Snippet on lexical branch rejected by hybrid()
    let lexical_with_snip = lexical
        .with_snippet(product::Column::Description, SnippetOptions::default())
        .expect("valid snippet");
    let err = ScopedSearch::hybrid(lexical_with_snip, vector)
        .expect_err("hybrid must reject branches carrying snippets");
    assert!(matches!(err, SearchError::InvalidHybridConfig(_)));
}

#[cfg(feature = "graphql")]
#[tokio::test]
async fn search_page_and_search_hit_implement_async_graphql_output_type() {
    use async_graphql::{EmptyMutation, EmptySubscription, Object, Schema};
    use nest_rs_paradedb::dto::{FacetBucket, FacetResult, SearchPage};

    struct QueryRoot;

    #[Object]
    impl QueryRoot {
        async fn search(&self) -> SearchPage<FacetBucket> {
            SearchPage {
                hits: vec![SearchHit {
                    item: FacetBucket {
                        value: "boot".into(),
                        count: 1,
                    },
                    snippet: Some("<b>boot</b>".into()),
                    score: None,
                }],
                facets: vec![FacetResult {
                    field: "category".into(),
                    buckets: vec![FacetBucket {
                        value: "footwear".into(),
                        count: 1,
                    }],
                    sum_other_doc_count: 0,
                }],
                has_more: false,
                limit: 10,
                offset: 0,
            }
        }
    }

    let schema = Schema::build(QueryRoot, EmptyMutation, EmptySubscription).finish();
    let res = schema
        .execute("{ search { hits { item { value count } snippet score } facets { field sumOtherDocCount } hasMore limit offset } }")
        .await;
    assert!(
        res.errors.is_empty(),
        "GraphQL execution errors: {:?}",
        res.errors
    );
    let data = res.data.into_json().expect("JSON data");
    assert_eq!(data["search"]["hasMore"], false);
    assert_eq!(data["search"]["hits"][0]["snippet"], "<b>boot</b>");
    assert_eq!(data["search"]["hits"][0]["item"]["value"], "boot");
}

#[test]
fn hybrid_rejects_late_match_any_or_match_all_on_outer_builder() {
    let lexical = ScopedSearch::<product::Entity>::read()
        .match_any(product::Column::Description, "shoes")
        .limit(50);
    let vector = ScopedSearch::<product::Entity>::read()
        .nearest(vec![0.1, 0.2, 0.3, 0.4])
        .expect("valid vector")
        .limit(50);

    let err = ScopedSearch::hybrid(lexical, vector)
        .expect("valid hybrid")
        .match_any(product::Column::Title, "extra")
        .limit(10)
        .build_postgres_statement(Condition::all(), Value::from(Uuid::nil()))
        .expect_err("match_any on hybrid outer builder must error instead of silently dropping");
    assert!(matches!(err, SearchError::InvalidHybridConfig(_)));
}

#[tokio::test]
async fn path_a_filter_tenant_succeeds_with_ability_and_claims_and_fails_without_claims() {
    let org_id = Uuid::now_v7();
    let ability = ability_for_org(org_id);

    // With ability AND claims -> filter_tenant succeeds
    let ok = install_ability(Arc::clone(&ability), async move {
        nest_rs_core::with_ambient(Arc::new(TestClaims { org_id }), async move {
            Repo::<product::Entity>::scoped(Action::Read)
                .filter_live()
                .filter_tenant()
                .is_ok()
        })
        .await
    })
    .await;
    assert!(
        ok,
        "filter_tenant must succeed when ability and tenant claims are installed"
    );

    // With ability but WITHOUT claims -> fails closed with MissingTenant
    let err = install_ability(ability, async move {
        match Repo::<product::Entity>::scoped(Action::Read).filter_tenant() {
            Err(e) => e,
            Ok(_) => panic!("filter_tenant must fail closed when claims are absent"),
        }
    })
    .await;
    assert!(matches!(err, SearchError::MissingTenant));
}
