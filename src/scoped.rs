//! Path B: [`ScopedSearch`] builder and executor on the ambient NestRS SeaORM unit of work.
//!
//! `ScopedSearch<E>::read()` supports BM25 lexical search with snippets and terms
//! facets, More Like This by unique key, vector nearest neighbors (`nearest`), and
//! hybrid Reciprocal Rank Fusion (`ScopedSearch::hybrid`). Every query runs on the
//! ambient unit-of-work executor, enforces `scope_for::<E>(Action::Read)` (Ability
//! plus soft-delete live rows), enforces the tenant partition equality from
//! [`SearchTenant`], validates every predicate and bound value for containment,
//! refuses custom SQL fragments, applies Top-K `LIMIT offset + page_size + 1`
//! pagination, and maps every row through `<E as Exposed>::Wire`.

use std::marker::PhantomData;

use nest_rs_authz::Action;
use nest_rs_seaorm::sea_orm::sea_query::{
    Alias, CommonTableExpression, Condition, Expr, ExprTrait, IntoCondition, Order,
    PostgresQueryBuilder, Query, SelectStatement, Value, WithClause,
};
use nest_rs_seaorm::sea_orm::{
    ConnectionTrait, DbBackend, EntityTrait, FromQueryResult, IdenStatic, Iterable,
    PrimaryKeyToColumn, QueryFilter, QuerySelect, QueryTrait, Select, Statement,
};
use nest_rs_seaorm::{DEFAULT_PAGE_SIZE, Exposed, ServiceError, clamp_page_size, scope_for};
use sea_orm_paradedb::agg::{Agg, AggregateVisibility};
use sea_orm_paradedb::hybrid::{DEFAULT_RRF_K, RrfBranch};
use sea_orm_paradedb::indexing::VectorMetric;
use sea_orm_paradedb::prelude::*;
use sea_orm_paradedb::search::{self, MoreLikeThisOptions, SnippetOptions};
use serde_json::Value as JsonValue;

use crate::ambient::{
    ambient_executor, assert_contained_value_search, validate_internal_expr,
    validate_user_condition,
};
use crate::dto::{MAX_SEARCH_OFFSET, SearchHit, SearchPage};
use crate::error::SearchError;
use crate::facets::{parse_terms_facet, validate_facet_size};
use crate::snippet::{sanitize_snippet, validate_snippet_options};
use crate::tenant::{
    SearchTenant, SearchVector, SearchableColumn, SearchableFacet, TenantPrivateScores,
    resolve_tenant_value,
};

/// Default candidate limit per branch in [`ScopedSearch::hybrid`].
pub const DEFAULT_HYBRID_BRANCH_LIMIT: u64 = 100;

/// Internal projection alias for BM25 score.
const SCORE_ALIAS: &str = "__nest_pdb_score";
/// Internal projection alias for snippet text.
const SNIPPET_ALIAS: &str = "__nest_pdb_snippet";
/// Internal projection alias prefix for window terms facets.
const FACET_ALIAS_PREFIX: &str = "__nest_pdb_facet_";
/// Internal CTE name wrapping the RRF `WithQuery` so the outer query can reapply
/// Ability, live-row, and tenant filters directly on the joined entity table.
const RRF_OUTER_CTE: &str = "__nest_pdb_rrf";
/// Internal score column alias inside the RRF CTE (never emitted on the wire).
const RRF_SCORE_ALIAS: &str = "__nest_pdb_rrf_score";

#[derive(Debug, Clone)]
struct SnippetSpec<C> {
    col: C,
    opts: SnippetOptions,
    start_tag: String,
    end_tag: String,
}

#[derive(Debug, Clone)]
struct FacetSpec {
    field: String,
    size: u32,
}

#[derive(Debug, Clone)]
struct MltSpec<C> {
    key: C,
    id: Value,
}

#[derive(Debug, Clone)]
struct VectorSpec<C> {
    col: C,
    metric: VectorMetric,
    vector: Vec<f32>,
}

#[derive(Debug, Clone)]
struct HybridSpec<E: EntityTrait> {
    lexical: Box<ScopedSearch<E>>,
    vector: Box<ScopedSearch<E>>,
    k: u32,
    text_weight: f64,
    vector_weight: f64,
}

/// Scoped Path B ParadeDB search builder executing on NestRS's ambient unit of work.
#[derive(Debug, Clone)]
pub struct ScopedSearch<E: EntityTrait> {
    lexical_predicates: Vec<Expr>,
    mlt: Option<MltSpec<E::Column>>,
    vector: Option<VectorSpec<E::Column>>,
    hybrid: Option<HybridSpec<E>>,
    extra_filters: Vec<Expr>,
    snippet: Option<SnippetSpec<E::Column>>,
    facets: Vec<FacetSpec>,
    include_score: bool,
    order_by_score: bool,
    tiebreakers: Vec<E::Column>,
    limit: Option<u64>,
    offset: u64,
    deferred_error: Option<SearchError>,
    _marker: PhantomData<fn() -> E>,
}

impl<E> ScopedSearch<E>
where
    E: EntityTrait + Exposed + SearchTenant<E>,
{
    /// Starts a new read-scoped ParadeDB search builder for entity `E`.
    #[must_use]
    pub fn read() -> Self {
        Self {
            lexical_predicates: Vec::new(),
            mlt: None,
            vector: None,
            hybrid: None,
            extra_filters: Vec::new(),
            snippet: None,
            facets: Vec::new(),
            include_score: false,
            order_by_score: false,
            tiebreakers: Vec::new(),
            limit: None,
            offset: 0,
            deferred_error: None,
            _marker: PhantomData,
        }
    }

    /// Adds a bound disjunctive token-match predicate (`col ||| $q`).
    ///
    /// Wire search boxes use `match_any` rather than `pdb.parse` so user input
    /// stays a bound token match.
    #[must_use]
    pub fn match_any(mut self, col: E::Column, q: &str) -> Self {
        if self.hybrid.is_some() {
            self.record_error(SearchError::InvalidHybridConfig(
                "add lexical predicates to the lexical branch before calling ScopedSearch::hybrid(...)"
                    .into(),
            ));
            return self;
        }
        let expr = col.pdb_match_any(q);
        if let Err(err) = validate_internal_expr(&expr) {
            self.record_error(err);
        } else {
            self.lexical_predicates.push(expr);
        }
        self
    }

    /// Adds a bound conjunctive token-match predicate (`col &&& $q`).
    #[must_use]
    pub fn match_all(mut self, col: E::Column, q: &str) -> Self {
        if self.hybrid.is_some() {
            self.record_error(SearchError::InvalidHybridConfig(
                "add lexical predicates to the lexical branch before calling ScopedSearch::hybrid(...)"
                    .into(),
            ));
            return self;
        }
        let expr = col.pdb_match_all(q);
        if let Err(err) = validate_internal_expr(&expr) {
            self.record_error(err);
        } else {
            self.lexical_predicates.push(expr);
        }
        self
    }

    /// Configures a ParadeDB More Like This search referencing `id` on unique key column `key`.
    ///
    /// Before running `pdb.more_like_this`, [`execute_wire`](Self::execute_wire) verifies
    /// that the reference row itself passes Ability, live-row, and tenant filters. A hidden
    /// or foreign-tenant `id` returns an empty page.
    pub fn more_like_this_id(
        mut self,
        key: E::Column,
        id: impl Into<Value>,
    ) -> Result<Self, SearchError> {
        self.check_deferred()?;
        if self.vector.is_some() || self.hybrid.is_some() {
            return Err(SearchError::MixedScoreAndVectorOrder);
        }
        let val = id.into();
        assert_contained_value_search(&val)?;
        let pred = key.pdb_more_like_this_id(val.clone(), MoreLikeThisOptions::default())?;
        validate_internal_expr(&pred)?;
        self.mlt = Some(MltSpec { key, id: val });
        self.lexical_predicates.push(pred);
        Ok(self)
    }

    /// Adds a validated extra eligibility filter to the search.
    ///
    /// Refuses custom SQL fragments (`Expr::cust` / `Expr::cust_with_expr`), verifies
    /// every bound value with `contained_value`, and checks syntactic containment with
    /// `contained_text`.
    pub fn filter(mut self, condition: impl IntoCondition) -> Result<Self, SearchError> {
        self.check_deferred()?;
        let cond = condition.into_condition();
        let expr = validate_user_condition(&cond)?;
        self.extra_filters.push(expr);
        Ok(self)
    }

    /// Requests an HTML-escaped snippet on an allowlisted column.
    ///
    /// Rejects columns failing [`SearchableColumn::is_snippet_safe`] and tags outside
    /// the wire allowlist (`<b>`, `<mark>`, `<em>`, `<i>`). Snippet queries also require
    /// an explicit positive [`limit`](Self::limit).
    pub fn with_snippet(mut self, col: E::Column, opts: SnippetOptions) -> Result<Self, SearchError>
    where
        E::Column: SearchableColumn<E>,
    {
        self.check_deferred()?;
        if self.hybrid.is_some() {
            return Err(SearchError::InvalidHybridConfig(
                "snippets are not supported on hybrid RRF queries".into(),
            ));
        }
        if !col.is_snippet_safe() {
            return Err(SearchError::ColumnNotSnippetSafe {
                column: col.as_str().to_owned(),
            });
        }
        let (start_tag, end_tag) = validate_snippet_options(&opts)?;
        self.snippet = Some(SnippetSpec {
            col,
            opts,
            start_tag,
            end_tag,
        });
        Ok(self)
    }

    /// Requests a window terms facet (`pdb.agg(...) OVER ()`) on an allowlisted field.
    ///
    /// Rejects fields failing [`SearchableFacet::is_facet_safe`] and sizes outside `1..=50`.
    pub fn with_terms_facet(mut self, field: &str, size: u32) -> Result<Self, SearchError>
    where
        E: SearchableFacet<E>,
    {
        self.check_deferred()?;
        if self.hybrid.is_some() {
            return Err(SearchError::InvalidHybridConfig(
                "terms facets are not supported on hybrid RRF queries".into(),
            ));
        }
        if !E::is_facet_safe(field) {
            return Err(SearchError::FacetNotAllowed {
                field: field.to_owned(),
            });
        }
        validate_facet_size(size)?;
        self.facets.push(FacetSpec {
            field: field.to_owned(),
            size,
        });
        Ok(self)
    }

    /// Configures a vector nearest-neighbor search using [`SearchVector`] metadata.
    ///
    /// Rejects empty vectors, dimension mismatches, non-finite values, and mixing
    /// vector ordering with BM25 score ordering.
    pub fn nearest(mut self, vector: Vec<f32>) -> Result<Self, SearchError>
    where
        E: SearchVector<E>,
    {
        self.check_deferred()?;
        if self.order_by_score || self.include_score || self.hybrid.is_some() || self.mlt.is_some()
        {
            return Err(SearchError::MixedScoreAndVectorOrder);
        }
        if vector.is_empty() {
            return Err(SearchError::EmptyQueryVector);
        }
        let expected = E::dimensions();
        if vector.len() != expected {
            return Err(SearchError::VectorDimensionMismatch {
                expected,
                actual: vector.len(),
            });
        }
        if !vector.iter().all(|v| v.is_finite()) {
            return Err(SearchError::NonFiniteVectorValue);
        }
        self.vector = Some(VectorSpec {
            col: E::vector_column(),
            metric: E::metric(),
            vector,
        });
        Ok(self)
    }

    /// Combines a lexical BM25 branch and a vector ANN branch with Reciprocal Rank Fusion.
    ///
    /// Both branches inherit shared Ability, live-row, and tenant filters, and the fused
    /// outer query reapplies those filters on the joined table. Default `k` is `60`,
    /// default weights are `1.0` / `1.0`, and default branch candidate limit is `100`.
    pub fn hybrid(lexical: Self, vector: Self) -> Result<Self, SearchError> {
        lexical.check_deferred()?;
        vector.check_deferred()?;

        if lexical.hybrid.is_some() || lexical.vector.is_some() {
            return Err(SearchError::InvalidHybridConfig(
                "lexical branch must be a BM25 lexical query".into(),
            ));
        }
        if lexical.lexical_predicates.is_empty() {
            return Err(SearchError::InvalidHybridConfig(
                "lexical branch requires at least one lexical ParadeDB predicate".into(),
            ));
        }
        if vector.hybrid.is_some() || vector.vector.is_none() {
            return Err(SearchError::InvalidHybridConfig(
                "vector branch must be configured with .nearest(...)".into(),
            ));
        }
        if lexical.include_score || vector.include_score {
            return Err(SearchError::ScoreRequiresTenantPrivateIndex);
        }
        if lexical.snippet.is_some()
            || vector.snippet.is_some()
            || !lexical.facets.is_empty()
            || !vector.facets.is_empty()
        {
            return Err(SearchError::InvalidHybridConfig(
                "snippets and terms facets are not supported on hybrid RRF branches".into(),
            ));
        }
        if lexical.limit == Some(0) || vector.limit == Some(0) {
            return Err(SearchError::InvalidHybridConfig(
                "hybrid branch candidate LIMIT must be >= 1".into(),
            ));
        }

        let mut out = Self::read();
        out.hybrid = Some(HybridSpec {
            lexical: Box::new(lexical),
            vector: Box::new(vector),
            k: DEFAULT_RRF_K,
            text_weight: 1.0,
            vector_weight: 1.0,
        });
        Ok(out)
    }

    /// Sets the RRF rank constant `k` (must be `>= 1`, default `60`).
    pub fn hybrid_k(mut self, k: u32) -> Result<Self, SearchError> {
        self.check_deferred()?;
        if k == 0 {
            return Err(SearchError::InvalidRrfK { k });
        }
        let Some(hybrid) = self.hybrid.as_mut() else {
            return Err(SearchError::InvalidHybridConfig(
                "hybrid_k() may only be called on a ScopedSearch::hybrid(...) builder".into(),
            ));
        };
        hybrid.k = k;
        Ok(self)
    }

    /// Sets the RRF branch weights for the lexical (`text`) and `vector` branches.
    ///
    /// Both weights must be finite and strictly greater than `0.0`.
    pub fn hybrid_weights(mut self, text: f64, vector: f64) -> Result<Self, SearchError> {
        self.check_deferred()?;
        if !text.is_finite() || text <= 0.0 {
            return Err(SearchError::InvalidRrfWeight { weight: text });
        }
        if !vector.is_finite() || vector <= 0.0 {
            return Err(SearchError::InvalidRrfWeight { weight: vector });
        }
        let Some(hybrid) = self.hybrid.as_mut() else {
            return Err(SearchError::InvalidHybridConfig(
                "hybrid_weights() may only be called on a ScopedSearch::hybrid(...) builder".into(),
            ));
        };
        hybrid.text_weight = text;
        hybrid.vector_weight = vector;
        Ok(self)
    }

    /// Opts into returning BM25 scores on the wire for a tenant-private lexical index.
    ///
    /// Only compiles when `E: TenantPrivateScores<E>`, and rejects vector or hybrid
    /// queries.
    pub fn with_score(mut self) -> Result<Self, SearchError>
    where
        E: TenantPrivateScores<E>,
    {
        self.check_deferred()?;
        if self.vector.is_some() {
            return Err(SearchError::MixedScoreAndVectorOrder);
        }
        if self.hybrid.is_some() {
            return Err(SearchError::ScoreRequiresTenantPrivateIndex);
        }
        self.include_score = true;
        Ok(self)
    }

    /// Orders lexical results by `pdb.score(key) DESC` for Top-K pushdown.
    ///
    /// Scores remain omitted from the wire unless [`with_score`](Self::with_score) is
    /// also called on a `TenantPrivateScores` entity.
    #[must_use]
    pub fn order_by_score_desc(mut self) -> Self {
        if self.vector.is_some() || self.hybrid.is_some() {
            self.record_error(SearchError::MixedScoreAndVectorOrder);
        } else {
            self.order_by_score = true;
        }
        self
    }

    /// Adds an indexed ascending tiebreaker column after score or vector distance.
    #[must_use]
    pub fn tiebreak(mut self, col: E::Column) -> Self {
        self.tiebreakers.push(col);
        self
    }

    /// Sets the requested page size (clamped to `1..=100` via `clamp_page_size` at execution).
    #[must_use]
    pub fn limit(mut self, n: u64) -> Self {
        self.limit = Some(n);
        self
    }

    /// Sets the pagination offset (capped at `1000`).
    #[must_use]
    pub fn offset(mut self, n: u64) -> Self {
        self.offset = Ord::min(n, MAX_SEARCH_OFFSET);
        self
    }

    /// Executes the scoped search on NestRS's ambient unit-of-work executor and
    /// returns a [`SearchPage`] of `<E as Exposed>::Wire` DTOs.
    pub async fn execute_wire(self) -> Result<SearchPage<E::Wire>, ServiceError>
    where
        E::Model: Send + Sync,
    {
        self.check_deferred().map_err(ServiceError::from)?;
        let db = ambient_executor()?;
        let tenant = resolve_tenant_value::<E>().map_err(ServiceError::from)?;
        let scope = scope_for::<E>(Action::Read);
        self.execute_with(&db, scope, tenant).await
    }

    /// Internal execution helper taking explicit connection, scope, and tenant value.
    pub(crate) async fn execute_with<C: ConnectionTrait>(
        self,
        db: &C,
        scope: Condition,
        tenant: Value,
    ) -> Result<SearchPage<E::Wire>, ServiceError>
    where
        E::Model: Send + Sync,
    {
        self.check_deferred().map_err(ServiceError::from)?;
        let (page_limit, page_offset, fetch_limit) =
            self.resolve_pagination().map_err(ServiceError::from)?;

        let (scope_expr, tenant_expr) =
            Self::validated_security_predicates(&scope, &tenant).map_err(ServiceError::from)?;

        let mlt_ref = self
            .mlt
            .as_ref()
            .or_else(|| self.hybrid.as_ref().and_then(|h| h.lexical.mlt.as_ref()));
        if let Some(mlt) = mlt_ref {
            let visible = Self::reference_row_visible(db, mlt, &scope_expr, &tenant_expr).await?;
            if !visible {
                return Ok(SearchPage {
                    hits: Vec::new(),
                    facets: Vec::new(),
                    has_more: false,
                    limit: u32::try_from(page_limit).unwrap_or(100),
                    offset: u32::try_from(page_offset).unwrap_or(1000),
                });
            }
        }

        if self.hybrid.is_some() {
            let stmt = self
                .build_hybrid_statement(&scope_expr, &tenant_expr, fetch_limit)
                .map_err(ServiceError::from)?;
            let rows = db
                .query_all_raw(stmt)
                .await
                .map_err(|err| ServiceError::from(SearchError::Database(err.to_string())))?;
            return Self::decode_hybrid_page(rows, page_limit, page_offset)
                .map_err(ServiceError::from);
        }

        let snippet_tags = self
            .snippet
            .as_ref()
            .map(|s| (s.start_tag.clone(), s.end_tag.clone()));
        let facet_fields: Vec<String> = self.facets.iter().map(|f| f.field.clone()).collect();
        let include_score = self.include_score;

        let select = self
            .build_single_select(&scope_expr, &tenant_expr, fetch_limit)
            .map_err(ServiceError::from)?;
        let stmt = select.build(DbBackend::Postgres);
        let rows = db
            .query_all_raw(stmt)
            .await
            .map_err(|err| ServiceError::from(SearchError::Database(err.to_string())))?;

        Self::decode_single_page(
            rows,
            page_limit,
            page_offset,
            include_score,
            snippet_tags.as_ref(),
            &facet_fields,
        )
        .map_err(ServiceError::from)
    }

    /// Builds the PostgreSQL [`Statement`] for this search given an explicit scope
    /// and tenant value. Useful for deterministic SQL inspection and `EXPLAIN` tests.
    #[doc(hidden)]
    pub fn build_postgres_statement(
        self,
        scope: Condition,
        tenant: Value,
    ) -> Result<Statement, SearchError> {
        self.check_deferred()?;
        let (_, _, fetch_limit) = self.resolve_pagination()?;
        let (scope_expr, tenant_expr) = Self::validated_security_predicates(&scope, &tenant)?;
        if self.hybrid.is_some() {
            self.build_hybrid_statement(&scope_expr, &tenant_expr, fetch_limit)
        } else {
            let select = self.build_single_select(&scope_expr, &tenant_expr, fetch_limit)?;
            Ok(select.build(DbBackend::Postgres))
        }
    }

    fn record_error(&mut self, err: SearchError) {
        if self.deferred_error.is_none() {
            self.deferred_error = Some(err);
        }
    }

    fn check_deferred(&self) -> Result<(), SearchError> {
        if let Some(ref err) = self.deferred_error {
            return Err(err.clone());
        }
        Ok(())
    }

    fn primary_key_column() -> Result<E::Column, SearchError> {
        E::PrimaryKey::iter()
            .next()
            .map(PrimaryKeyToColumn::into_column)
            .ok_or_else(|| {
                SearchError::Validation("entity must declare a primary key column".into())
            })
    }

    fn resolve_pagination(&self) -> Result<(u64, u64, u64), SearchError> {
        if self.snippet.is_some() {
            match self.limit {
                Some(n) if n > 0 => {}
                _ => return Err(SearchError::SnippetRequiresLimit),
            }
        }
        let page_limit = clamp_page_size(self.limit.unwrap_or(DEFAULT_PAGE_SIZE));
        let page_offset = Ord::min(self.offset, MAX_SEARCH_OFFSET);
        let fetch_limit = page_offset
            .checked_add(page_limit)
            .and_then(|v| v.checked_add(1))
            .ok_or_else(|| SearchError::Validation("pagination limit overflow".into()))?;
        Ok((page_limit, page_offset, fetch_limit))
    }

    fn validated_security_predicates(
        scope: &Condition,
        tenant: &Value,
    ) -> Result<(Expr, Expr), SearchError> {
        assert_contained_value_search(tenant)?;
        let scope_expr = Expr::from(scope.clone());
        validate_internal_expr(&scope_expr)?;
        let tenant_expr = Expr::col((E::default(), E::tenant_column())).eq(tenant.clone());
        validate_internal_expr(&tenant_expr)?;
        Ok((scope_expr, tenant_expr))
    }

    async fn reference_row_visible<C: ConnectionTrait>(
        db: &C,
        mlt: &MltSpec<E::Column>,
        scope_expr: &Expr,
        tenant_expr: &Expr,
    ) -> Result<bool, ServiceError> {
        let id_expr = Expr::col((E::default(), mlt.key)).eq(mlt.id.clone());
        validate_internal_expr(&id_expr).map_err(ServiceError::from)?;
        let stmt = E::find()
            .select_only()
            .column(mlt.key)
            .filter(scope_expr.clone())
            .filter(tenant_expr.clone())
            .filter(id_expr)
            .limit(1)
            .build(DbBackend::Postgres);
        let row = db
            .query_one_raw(stmt)
            .await
            .map_err(|err| ServiceError::from(SearchError::Database(err.to_string())))?;
        Ok(row.is_some())
    }

    fn build_single_select(
        self,
        scope_expr: &Expr,
        tenant_expr: &Expr,
        fetch_limit: u64,
    ) -> Result<Select<E>, SearchError> {
        let key = Self::primary_key_column()?;

        if let Some(vector_spec) = self.vector {
            if self.order_by_score || self.include_score {
                return Err(SearchError::MixedScoreAndVectorOrder);
            }
            let mut select = E::find()
                .filter(scope_expr.clone())
                .filter(tenant_expr.clone());

            if self.lexical_predicates.is_empty() {
                let all_pred = E::pdb_search(search::all());
                validate_internal_expr(&all_pred)?;
                select = select.filter(all_pred);
            } else {
                for pred in self.lexical_predicates {
                    validate_internal_expr(&pred)?;
                    select = select.filter(pred);
                }
            }

            for extra in self.extra_filters {
                validate_internal_expr(&extra)?;
                select = select.filter(extra);
            }

            let tiebreakers = if self.tiebreakers.is_empty() {
                vec![key]
            } else {
                self.tiebreakers
            };
            select = select.pdb_order_by_distance_with_tiebreaks(
                vector_spec.col,
                vector_spec.metric,
                vector_spec.vector,
                tiebreakers,
                fetch_limit,
            )?;

            if let Some(snippet) = self.snippet {
                select = select.pdb_snippet_as(snippet.col, SNIPPET_ALIAS, snippet.opts)?;
            }
            for (idx, facet) in self.facets.iter().enumerate() {
                let alias = format!("{FACET_ALIAS_PREFIX}{idx}");
                let agg = Agg::terms(&facet.field).size(facet.size);
                select = select.pdb_agg_over_as(agg, AggregateVisibility::Transaction, &alias)?;
            }

            return Ok(select);
        }

        if self.lexical_predicates.is_empty() {
            return Err(SearchError::MissingSearchPredicate);
        }

        let mut select = E::find()
            .filter(scope_expr.clone())
            .filter(tenant_expr.clone());

        for pred in self.lexical_predicates {
            validate_internal_expr(&pred)?;
            select = select.filter(pred);
        }
        for extra in self.extra_filters {
            validate_internal_expr(&extra)?;
            select = select.filter(extra);
        }

        let tiebreak_col = self.tiebreakers.first().copied().unwrap_or(key);
        select = select.pdb_order_by_score_desc_with_tiebreak(key, tiebreak_col)?;
        for extra_tb in self.tiebreakers.iter().skip(1).copied() {
            select = nest_rs_seaorm::sea_orm::QueryOrder::order_by_asc(select, extra_tb);
        }

        select = select.pdb_limit(fetch_limit)?;

        if self.include_score {
            select = select.pdb_select_score(key, SCORE_ALIAS)?;
        }
        if let Some(snippet) = self.snippet {
            select = select.pdb_snippet_as(snippet.col, SNIPPET_ALIAS, snippet.opts)?;
        }
        for (idx, facet) in self.facets.iter().enumerate() {
            let alias = format!("{FACET_ALIAS_PREFIX}{idx}");
            let agg = Agg::terms(&facet.field).size(facet.size);
            select = select.pdb_agg_over_as(agg, AggregateVisibility::Transaction, &alias)?;
        }

        Ok(select)
    }

    fn build_hybrid_statement(
        self,
        scope_expr: &Expr,
        tenant_expr: &Expr,
        fetch_limit: u64,
    ) -> Result<Statement, SearchError> {
        let key = Self::primary_key_column()?;
        let Some(hybrid) = self.hybrid else {
            return Err(SearchError::InvalidHybridConfig(
                "missing hybrid spec".into(),
            ));
        };
        if self.include_score {
            return Err(SearchError::ScoreRequiresTenantPrivateIndex);
        }

        let lexical = *hybrid.lexical;
        let vector = *hybrid.vector;
        let Some(vec_spec) = vector.vector else {
            return Err(SearchError::InvalidHybridConfig(
                "vector branch missing nearest(...) vector".into(),
            ));
        };

        let lexical_limit = lexical.limit.unwrap_or(DEFAULT_HYBRID_BRANCH_LIMIT);
        let vector_limit = vector.limit.unwrap_or(DEFAULT_HYBRID_BRANCH_LIMIT);
        if lexical_limit == 0 || vector_limit == 0 {
            return Err(SearchError::InvalidHybridConfig(
                "hybrid branch candidate LIMIT must be >= 1".into(),
            ));
        }

        let mut bm25_branch = RrfBranch::bm25()
            .score_key(key)
            .limit(lexical_limit)
            .weight(hybrid.text_weight);
        for pred in lexical.lexical_predicates {
            validate_internal_expr(&pred)?;
            bm25_branch = bm25_branch.filter(pred);
        }
        for extra in lexical.extra_filters {
            validate_internal_expr(&extra)?;
            bm25_branch = bm25_branch.filter(extra);
        }
        for tb in lexical.tiebreakers {
            bm25_branch = bm25_branch.tiebreak(tb);
        }

        let mut vec_branch = match vec_spec.metric {
            VectorMetric::Cosine => RrfBranch::cosine(vec_spec.col, vec_spec.vector),
            VectorMetric::L2 => RrfBranch::l2(vec_spec.col, vec_spec.vector),
            VectorMetric::InnerProduct => RrfBranch::inner_product(vec_spec.col, vec_spec.vector),
        }
        .limit(vector_limit)
        .weight(hybrid.vector_weight);
        for pred in vector.lexical_predicates {
            validate_internal_expr(&pred)?;
            vec_branch = vec_branch.filter(pred);
        }
        for extra in vector.extra_filters {
            validate_internal_expr(&extra)?;
            vec_branch = vec_branch.filter(extra);
        }
        for tb in vector.tiebreakers {
            vec_branch = vec_branch.tiebreak(tb);
        }

        let mut rrf_builder = E::pdb_rrf()
            .key(key)
            .score_alias(RRF_SCORE_ALIAS)
            .shared_filter(scope_expr.clone())
            .shared_filter(tenant_expr.clone())
            .k(hybrid.k)
            .text(bm25_branch)
            .vector(vec_branch)
            .limit(fetch_limit);

        for extra in &self.extra_filters {
            validate_internal_expr(extra)?;
            rrf_builder = rrf_builder.shared_filter(extra.clone());
        }

        let rrf_with_query = rrf_builder.build()?;

        // Wrap the RRF WithQuery in a CTE and join back to the entity table so
        // Ability, live-row, tenant, and shared extra filters are reapplied on
        // the outer joined table.
        let cte_alias = Alias::new(RRF_OUTER_CTE);
        let mut outer_cte = CommonTableExpression::new();
        outer_cte
            .table_name(cte_alias.clone())
            .query(rrf_with_query);
        let mut with_clause = WithClause::new();
        with_clause.cte(outer_cte);

        let mut outer: SelectStatement = Query::select();
        for col in E::Column::iter() {
            outer.column((E::default(), col));
        }
        outer
            .from(cte_alias.clone())
            .inner_join(
                E::default().table_ref(),
                Expr::col((cte_alias.clone(), key)).equals((E::default(), key)),
            )
            .and_where(scope_expr.clone())
            .and_where(tenant_expr.clone());
        for extra in self.extra_filters {
            outer.and_where(extra);
        }
        outer.order_by((cte_alias, Alias::new(RRF_SCORE_ALIAS)), Order::Desc);
        if self.tiebreakers.is_empty() {
            outer.order_by((E::default(), key), Order::Asc);
        } else {
            for tb in self.tiebreakers {
                outer.order_by((E::default(), tb), Order::Asc);
            }
        }

        let final_query = outer.with(with_clause);
        let (sql, values) = final_query.build(PostgresQueryBuilder);
        Ok(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            values,
        ))
    }

    fn decode_single_page(
        rows: Vec<nest_rs_seaorm::sea_orm::QueryResult>,
        page_limit: u64,
        page_offset: u64,
        include_score: bool,
        snippet_tags: Option<&(String, String)>,
        facet_fields: &[String],
    ) -> Result<SearchPage<E::Wire>, SearchError> {
        let mut facets = Vec::with_capacity(facet_fields.len());
        if let Some(first_row) = rows.first() {
            for (idx, field) in facet_fields.iter().enumerate() {
                let alias = format!("{FACET_ALIAS_PREFIX}{idx}");
                let raw: Option<JsonValue> = first_row
                    .try_get("", &alias)
                    .map_err(|err| SearchError::InvalidFacetPayload(err.to_string()))?;
                if let Some(json_val) = raw {
                    facets.push(parse_terms_facet(field, &json_val)?);
                }
            }
        }

        let (page_rows, has_more) = paginate_rows(rows, page_limit, page_offset);
        let mut hits = Vec::with_capacity(page_rows.len());
        for row in page_rows {
            let model = E::Model::from_query_result(&row, "")
                .map_err(|err| SearchError::Database(err.to_string()))?;
            let item = E::Wire::from(&model);

            let snippet = if let Some((start_tag, end_tag)) = snippet_tags {
                let raw_snip: Option<String> = row
                    .try_get("", SNIPPET_ALIAS)
                    .map_err(|err| SearchError::Database(err.to_string()))?;
                match raw_snip {
                    Some(raw) => Some(sanitize_snippet(&raw, start_tag, end_tag)?),
                    None => None,
                }
            } else {
                None
            };

            let score = if include_score {
                row.try_get::<Option<f32>>("", SCORE_ALIAS)
                    .map_err(|err| SearchError::Database(err.to_string()))?
            } else {
                None
            };

            hits.push(SearchHit {
                item,
                snippet,
                score,
            });
        }

        Ok(SearchPage {
            hits,
            facets,
            has_more,
            limit: u32::try_from(page_limit).unwrap_or(100),
            offset: u32::try_from(page_offset).unwrap_or(1000),
        })
    }

    fn decode_hybrid_page(
        rows: Vec<nest_rs_seaorm::sea_orm::QueryResult>,
        page_limit: u64,
        page_offset: u64,
    ) -> Result<SearchPage<E::Wire>, SearchError> {
        let (page_rows, has_more) = paginate_rows(rows, page_limit, page_offset);
        let mut hits = Vec::with_capacity(page_rows.len());
        for row in page_rows {
            let model = E::Model::from_query_result(&row, "")
                .map_err(|err| SearchError::Database(err.to_string()))?;
            hits.push(SearchHit {
                item: E::Wire::from(&model),
                snippet: None,
                score: None,
            });
        }

        Ok(SearchPage {
            hits,
            facets: Vec::new(),
            has_more,
            limit: u32::try_from(page_limit).unwrap_or(100),
            offset: u32::try_from(page_offset).unwrap_or(1000),
        })
    }
}

/// Applies Top-K offset slicing and `has_more` detection over rows fetched with
/// `LIMIT offset + page_limit + 1`.
fn paginate_rows<T>(rows: Vec<T>, page_limit: u64, page_offset: u64) -> (Vec<T>, bool) {
    let skip = usize::try_from(page_offset).unwrap_or(usize::MAX);
    let take = usize::try_from(page_limit).unwrap_or(100);
    let mut iter = rows.into_iter().skip(skip);
    let page: Vec<T> = iter.by_ref().take(take).collect();
    let has_more = iter.next().is_some();
    (page, has_more)
}

#[cfg(test)]
mod tests {
    use super::paginate_rows;

    #[test]
    fn paginate_rows_handles_first_page_exact_and_has_more() {
        let (page, has_more) = paginate_rows(vec![1, 2, 3], 3, 0);
        assert_eq!(page, vec![1, 2, 3]);
        assert!(!has_more);

        let (page, has_more) = paginate_rows(vec![1, 2, 3, 4], 3, 0);
        assert_eq!(page, vec![1, 2, 3]);
        assert!(has_more);
    }

    #[test]
    fn paginate_rows_handles_offset_and_exhausted_pages() {
        let (page, has_more) = paginate_rows(vec![1, 2, 3, 4, 5, 6], 2, 2);
        assert_eq!(page, vec![3, 4]);
        assert!(has_more);

        let (page, has_more) = paginate_rows(vec![1, 2, 3, 4], 2, 2);
        assert_eq!(page, vec![3, 4]);
        assert!(!has_more);

        let (page, has_more) = paginate_rows(vec![1, 2], 2, 5);
        assert!(page.is_empty());
        assert!(!has_more);
    }
}
