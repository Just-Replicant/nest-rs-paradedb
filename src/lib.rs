//! NestRS 7.0.16 companion crate for ParadeDB search on the ambient SeaORM
//! unit of work.
//!
//! `nest-rs-paradedb` bridges [`sea_orm_paradedb`] with NestRS's `Repo`,
//! `Exposed::Wire`, `#[authorize]`, GraphQL resolvers, health indicators,
//! operator verification routes, and ambient unit-of-work executor.
//!
//! # NestRS Lockstep & Security Posture
//!
//! - **NestRS pin:** `=7.0.16` — crate-private seams (`current_executor`,
//!   `contained_text`, `contained_value`) are isolated in the internal
//!   `ambient` module and re-checked on every NestRS version bump.
//! - **TLS:** uses `sqlx` `tls-rustls-aws-lc-rs` (`ring`, `native-tls`, and
//!   `openssl-sys` are banned by `deny.toml`).
//! - **ParadeDB target:** PostgreSQL 18 with `pg_search` `0.28.3` (floor
//!   `0.28.1`).
//!
//! # Feature Flags
//!
//! - `http` (default): enables NestRS HTTP integration.
//! - `graphql`: enables `async_graphql` `InputObject` / `SimpleObject` /
//!   `OutputType` implementations for shared search DTOs.
//! - `health`: enables [`ParadeDbHealth`] readiness and startup indicators on
//!   `pdb.version_info()`.
//!
//! # Core Crate Re-export
//!
//! ```rust
//! use nest_rs_paradedb::sea_orm_paradedb::prelude::*;
//! use nest_rs_seaorm::sea_orm::sea_query::{Alias, Expr};
//!
//! let expr = Expr::col(Alias::new("description")).pdb_match_any("running shoes");
//! assert!(!format!("{expr:?}").is_empty());
//! ```

#![cfg_attr(docsrs, feature(doc_cfg))]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub use sea_orm_paradedb;

pub(crate) mod ambient;
pub mod dto;
pub mod error;
pub mod facets;
#[cfg(feature = "graphql")]
#[cfg_attr(docsrs, doc(cfg(feature = "graphql")))]
pub mod graphql;
#[cfg(feature = "health")]
#[cfg_attr(docsrs, doc(cfg(feature = "health")))]
pub mod health;
pub mod operator;
pub mod path_a;
pub mod scoped;
pub mod snippet;
pub mod tenant;

pub use crate::error::SearchError;
#[cfg(feature = "health")]
#[cfg_attr(docsrs, doc(cfg(feature = "health")))]
pub use crate::health::ParadeDbHealth;
pub use crate::operator::verify_index_report;
pub use crate::path_a::RepoParadeDbExt;
pub use crate::scoped::{DEFAULT_HYBRID_BRANCH_LIMIT, ScopedSearch};
pub use crate::tenant::{
    SearchTenant, SearchVector, SearchableColumn, SearchableFacet, TenantPrivateScores,
};

/// Verified NestRS 7.0.16 crate-private seam helpers exposed solely for
/// compile-check and seam-verification integration tests.
///
/// Not part of the semver-guaranteed public API.
#[doc(hidden)]
pub mod __seam_check {
    use nest_rs_seaorm::ServiceError;
    use nest_rs_seaorm::sea_orm::ConnectionTrait;
    use nest_rs_seaorm::sea_orm::sea_query::{Expr, Value};

    /// Calls the isolated `ambient_executor` seam.
    pub fn ambient_executor() -> Result<impl ConnectionTrait, ServiceError> {
        crate::ambient::ambient_executor()
    }

    /// Calls the isolated `assert_contained_expr` seam.
    pub fn assert_contained_expr(expr: &Expr) -> Result<(), ServiceError> {
        crate::ambient::assert_contained_expr(expr)
    }

    /// Calls the isolated `assert_contained_value` seam.
    pub fn assert_contained_value(value: &Value) -> Result<(), ServiceError> {
        crate::ambient::assert_contained_value(value)
    }
}
