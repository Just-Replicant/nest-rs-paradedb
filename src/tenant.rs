//! Allowlist, tenant-partitioning, vector, and score-privacy traits for scoped search.

use nest_rs_authz::current_ability;
use nest_rs_database::{ExecutorScope, current_executor_scope};
use nest_rs_seaorm::sea_orm::EntityTrait;
use nest_rs_seaorm::sea_orm::sea_query::Value;
use sea_orm_paradedb::indexing::VectorMetric;

use crate::ambient::assert_contained_value_search;
use crate::error::SearchError;

/// Allowlist of entity columns that may be passed to `pdb.snippet`.
///
/// Implement this trait on `entity::Column` so hidden, secret, or Ability-withheld
/// columns can never be highlighted and leaked on the wire.
pub trait SearchableColumn<E> {
    /// Returns `true` if `self` is safe to highlight and return on the wire.
    #[allow(clippy::wrong_self_convention)]
    fn is_snippet_safe(self) -> bool;
}

/// Allowlist of indexed field names that callers may request as terms facets.
///
/// Text or JSON facet fields should use ParadeDB's `literal` or
/// `literal_normalized` tokenizer.
pub trait SearchableFacet<E> {
    /// Returns `true` if `field` may be aggregated with `pdb.agg` terms facets.
    fn is_facet_safe(field: &str) -> bool;
}

/// Tenant partitioning contract for ParadeDB searches on `E`.
///
/// Both Path A and Path B AND `<tenant_column> = $tenant` alongside NestRS
/// Ability predicates so ParadeDB `partition_by` indexes can prune foreign
/// partitions and searches fail closed whenever no tenant is present.
pub trait SearchTenant<E: EntityTrait> {
    /// The entity column storing the tenant partition key (e.g. `Column::OrgId`).
    fn tenant_column() -> E::Column;

    /// Resolves the tenant value for an authenticated request caller.
    ///
    /// Must fail closed (typically `Err(SearchError::MissingTenant)`) when no
    /// authenticated tenant is installed.
    fn tenant_id() -> Result<Value, SearchError>;

    /// Resolves the tenant value for a background Job (`system_unit`).
    ///
    /// Must fail closed when the job did not explicitly bind a tenant.
    fn job_tenant() -> Result<Value, SearchError>;
}

/// Vector column metadata for nearest-neighbor and hybrid RRF searches on `E`.
pub trait SearchVector<E: EntityTrait> {
    /// The entity column storing the `pgvector` embedding.
    fn vector_column() -> E::Column;

    /// Fixed vector dimension expected by the ParadeDB vector index.
    fn dimensions() -> usize;

    /// Distance metric configured on the ParadeDB vector index.
    fn metric() -> VectorMetric;
}

/// Opt-in marker trait permitting BM25 scores to be returned on the wire via
/// [`ScopedSearch::with_score`](crate::ScopedSearch::with_score).
///
/// **Security note:** ParadeDB BM25 statistics include every indexed row,
/// including rows hidden by Ability or RLS. Implement this trait **only** when
/// `E` uses a tenant-private table and index where cross-tenant IDF leakage is
/// impossible.
pub trait TenantPrivateScores<E: EntityTrait> {}

/// Resolves the active tenant value for the current execution context and checks
/// its NestRS containment.
///
/// - When an ambient `Ability` is installed, resolves via `E::tenant_id()`.
/// - When no `Ability` is installed and the ambient executor is `ExecutorScope::Job`,
///   resolves via `E::job_tenant()`, failing closed with `MissingJobTenant` on error.
/// - Otherwise (no ability and not a job), fails closed with `MissingTenant`.
pub(crate) fn resolve_tenant_value<E>() -> Result<Value, SearchError>
where
    E: EntityTrait + SearchTenant<E>,
{
    let value = if current_ability().is_some() {
        E::tenant_id()?
    } else if current_executor_scope() == Some(ExecutorScope::Job) {
        E::job_tenant().map_err(|err| match err {
            SearchError::MissingTenant => SearchError::MissingJobTenant,
            other => other,
        })?
    } else {
        return Err(SearchError::MissingTenant);
    };

    assert_contained_value_search(&value)?;
    Ok(value)
}
