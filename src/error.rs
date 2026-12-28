//! Typed search validation and security errors with NestRS `ServiceError` mapping.

use nest_rs_seaorm::ServiceError;
use sea_orm_paradedb::ValidationError;
use thiserror::Error;

/// Errors returned while configuring or executing a scoped ParadeDB search.
///
/// Allowlist and input-validation failures map to `ServiceError::invalid` (HTTP 422).
/// Missing executors, containment refusals, tenant resolution failures, and database
/// errors map to opaque `ServiceError::internal` values so internals never leak on
/// the wire.
#[derive(Debug, Clone, Error, PartialEq)]
#[non_exhaustive]
pub enum SearchError {
    /// A snippet was requested on a column that failed [`SearchableColumn::is_snippet_safe`](crate::SearchableColumn::is_snippet_safe).
    #[error("column '{column}' is not allowlisted for snippet highlighting")]
    ColumnNotSnippetSafe {
        /// The rejected column name.
        column: String,
    },

    /// A facet was requested on a field that failed [`SearchableFacet::is_facet_safe`](crate::SearchableFacet::is_facet_safe).
    #[error("facet field '{field}' is not allowlisted")]
    FacetNotAllowed {
        /// The rejected facet field name.
        field: String,
    },

    /// A terms facet requested a bucket count outside `1..=50`.
    #[error("facet size {size} must be within 1..=50")]
    InvalidFacetSize {
        /// The requested facet bucket size.
        size: u32,
    },

    /// A snippet query was executed without an explicit positive `LIMIT`.
    #[error("snippet queries require an explicit LIMIT")]
    SnippetRequiresLimit,

    /// A snippet `start_tag` or `end_tag` was outside the wire HTML allowlist or mismatched.
    #[error("snippet highlight tag '{tag}' is not in the allowlist (<b>, <mark>, <em>, <i>)")]
    DisallowedSnippetTag {
        /// The rejected tag or mismatched tag pair description.
        tag: String,
    },

    /// `SnippetOptions` failed core validation (e.g. `max_num_chars == 0`).
    #[error("invalid snippet options: {0}")]
    InvalidSnippetOptions(String),

    /// BM25 score ordering or selection was mixed with vector distance ordering.
    #[error("cannot mix BM25 score ordering or projection with vector or hybrid search")]
    MixedScoreAndVectorOrder,

    /// A custom SQL fragment (`Expr::cust` / `Expr::cust_with_expr`) was passed to a filter.
    #[error("custom SQL fragments are not permitted in scoped search predicates")]
    CustomSqlFragment,

    /// A predicate failed NestRS `contained_text` syntax containment.
    #[error("search predicate failed containment")]
    UncontainedPredicate,

    /// A bound parameter value failed NestRS `contained_value` containment.
    #[error("search value failed containment")]
    UncontainedValue,

    /// No tenant identifier could be resolved for the current authenticated request.
    #[error("missing search tenant for request")]
    MissingTenant,

    /// A background Job (`system_unit`) executed a search without providing `job_tenant`.
    #[error("missing search tenant for background job")]
    MissingJobTenant,

    /// `with_score()` was requested on a query mode that forbids wire scores (such as hybrid RRF).
    #[error(
        "BM25 scores require a tenant-private lexical index and are not available on hybrid or vector queries"
    )]
    ScoreRequiresTenantPrivateIndex,

    /// A vector nearest-neighbor query received an empty embedding vector.
    #[error("query vector must not be empty")]
    EmptyQueryVector,

    /// A vector nearest-neighbor query received a vector whose length did not match `SearchVector::dimensions()`.
    #[error("query vector dimension mismatch: expected {expected}, got {actual}")]
    VectorDimensionMismatch {
        /// Expected vector dimension declared by `SearchVector::dimensions()`.
        expected: usize,
        /// Actual length of the supplied vector.
        actual: usize,
    },

    /// A vector nearest-neighbor query contained a `NaN` or infinite component.
    #[error("query vector must contain only finite floating-point numbers")]
    NonFiniteVectorValue,

    /// Hybrid RRF rank constant `k` must be `>= 1`.
    #[error("hybrid RRF constant k ({k}) must be >= 1")]
    InvalidRrfK {
        /// The invalid rank constant.
        k: u32,
    },

    /// Hybrid RRF branch weight must be finite and strictly positive.
    #[error("hybrid RRF weight ({weight}) must be finite and > 0.0")]
    InvalidRrfWeight {
        /// The invalid weight value.
        weight: f64,
    },

    /// Hybrid RRF configuration was structurally invalid (e.g. wrong branch kinds or zero branch limit).
    #[error("invalid hybrid search configuration: {0}")]
    InvalidHybridConfig(String),

    /// A scoped search was executed without any lexical, more-like-this, vector, or hybrid predicate.
    #[error("scoped search requires at least one ParadeDB search predicate")]
    MissingSearchPredicate,

    /// A `pdb.agg` JSON payload returned by PostgreSQL could not be mapped into `FacetResult`.
    #[error("invalid ParadeDB facet aggregation payload: {0}")]
    InvalidFacetPayload(String),

    /// Core `sea-orm-paradedb` validation rejected the query configuration.
    #[error("search validation error: {0}")]
    Validation(String),

    /// No ambient NestRS SeaORM unit-of-work executor was installed on the current task.
    #[error("no ambient database executor")]
    NoAmbientExecutor,

    /// The underlying database returned an error during search execution.
    #[error("search database query failed: {0}")]
    Database(String),
}

impl From<ValidationError> for SearchError {
    fn from(err: ValidationError) -> Self {
        Self::Validation(err.to_string())
    }
}

impl From<SearchError> for ServiceError {
    fn from(err: SearchError) -> Self {
        match err {
            SearchError::ColumnNotSnippetSafe { .. }
            | SearchError::FacetNotAllowed { .. }
            | SearchError::InvalidFacetSize { .. }
            | SearchError::SnippetRequiresLimit
            | SearchError::DisallowedSnippetTag { .. }
            | SearchError::InvalidSnippetOptions(_)
            | SearchError::MixedScoreAndVectorOrder
            | SearchError::ScoreRequiresTenantPrivateIndex
            | SearchError::EmptyQueryVector
            | SearchError::VectorDimensionMismatch { .. }
            | SearchError::NonFiniteVectorValue
            | SearchError::InvalidRrfK { .. }
            | SearchError::InvalidRrfWeight { .. }
            | SearchError::InvalidHybridConfig(_)
            | SearchError::MissingSearchPredicate
            | SearchError::Validation(_) => ServiceError::invalid(err.to_string()),

            SearchError::CustomSqlFragment => {
                ServiceError::internal("search predicate refused: custom SQL fragment")
            }
            SearchError::UncontainedPredicate => {
                ServiceError::internal("search predicate failed containment")
            }
            SearchError::UncontainedValue => {
                ServiceError::internal("search value failed containment")
            }
            SearchError::MissingTenant => ServiceError::internal("missing search tenant"),
            SearchError::MissingJobTenant => ServiceError::internal("missing job search tenant"),
            SearchError::InvalidFacetPayload(_) => {
                ServiceError::internal("invalid search facet payload")
            }
            SearchError::NoAmbientExecutor => {
                ServiceError::internal("no ambient database executor")
            }
            SearchError::Database(_) => ServiceError::internal("search query failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use nest_rs_seaorm::ServiceError;

    use super::SearchError;

    #[test]
    fn validation_errors_map_to_service_error_invalid() {
        let cases = vec![
            SearchError::ColumnNotSnippetSafe {
                column: "internal_cost".into(),
            },
            SearchError::FacetNotAllowed {
                field: "secret".into(),
            },
            SearchError::InvalidFacetSize { size: 0 },
            SearchError::SnippetRequiresLimit,
            SearchError::DisallowedSnippetTag {
                tag: "<script>".into(),
            },
            SearchError::InvalidSnippetOptions("max_num_chars must be >= 1".into()),
            SearchError::MixedScoreAndVectorOrder,
            SearchError::ScoreRequiresTenantPrivateIndex,
            SearchError::EmptyQueryVector,
            SearchError::VectorDimensionMismatch {
                expected: 8,
                actual: 3,
            },
            SearchError::NonFiniteVectorValue,
            SearchError::InvalidRrfK { k: 0 },
            SearchError::InvalidRrfWeight { weight: -1.0 },
            SearchError::InvalidHybridConfig("bad branch".into()),
            SearchError::MissingSearchPredicate,
            SearchError::Validation("invalid".into()),
        ];
        for err in cases {
            let service_err = ServiceError::from(err);
            assert!(
                matches!(service_err, ServiceError::Invalid(_)),
                "expected Invalid, got: {service_err:?}"
            );
        }
    }

    #[test]
    fn security_and_infrastructure_errors_stay_opaque_internal() {
        let cases = vec![
            SearchError::CustomSqlFragment,
            SearchError::UncontainedPredicate,
            SearchError::UncontainedValue,
            SearchError::MissingTenant,
            SearchError::MissingJobTenant,
            SearchError::InvalidFacetPayload("bad json".into()),
            SearchError::NoAmbientExecutor,
            SearchError::Database("pg detail".into()),
        ];
        for err in cases {
            let service_err = ServiceError::from(err);
            assert!(
                matches!(service_err, ServiceError::Internal { .. }),
                "expected Internal, got: {service_err:?}"
            );
        }
    }
}
