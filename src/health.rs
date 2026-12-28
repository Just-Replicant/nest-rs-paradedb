//! NestRS readiness and startup health indicators for ParadeDB (`pg_search`).
//!
//! [`ParadeDbHealth`] pings `pdb.version_info()` on the injected SeaORM
//! `DatabaseConnection` pool and verifies that the installed `pg_search`
//! version sits within the supported `0.28.x` line (`>= 0.28.1`).
//!
//! - `/health/live` stays independent of ParadeDB.
//! - `/health/ready` and `/health/startup` run `paradedb_version` and
//!   `paradedb_startup`.
//! - Any database error is mapped to an opaque error message; NestRS's
//!   `HealthService` additionally reports only an opaque failure reason in the
//!   HTTP response body so raw database errors never leak.

use std::sync::Arc;

use nest_rs_core::injectable;
use nest_rs_health::indicators;
use nest_rs_seaorm::sea_orm::{ConnectionTrait, DatabaseConnection};
use sea_orm_paradedb::diagnostics::{self, VersionInfo};

/// Supported `pg_search` major version.
pub const SUPPORTED_PG_SEARCH_MAJOR: u64 = 0;

/// Supported `pg_search` minor version.
pub const SUPPORTED_PG_SEARCH_MINOR: u64 = 28;

/// Minimum supported `pg_search` patch version within the `0.28.x` line.
pub const MIN_PG_SEARCH_PATCH: u64 = 1;

/// Validates that a `pg_search` semantic version string is within the supported
/// `0.28.x` line and at or above the `0.28.1` floor.
///
/// Optional pre-release (`-...`) and build metadata (`+...`) suffixes on the
/// patch component are tolerated.
///
/// ```rust
/// use nest_rs_paradedb::health::validate_pg_search_version;
///
/// assert!(validate_pg_search_version("0.28.3").is_ok());
/// assert!(validate_pg_search_version("0.28.0").is_err());
/// ```
pub fn validate_pg_search_version(version: &str) -> anyhow::Result<()> {
    let trimmed = version.trim();
    let core = trimmed.split(['-', '+']).next().unwrap_or_default();
    let mut parts = core.split('.');
    let (Some(maj_s), Some(min_s), Some(pat_s), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        anyhow::bail!("pg_search version string is not a valid semver triple");
    };

    let parse_component = |s: &str, label: &str| -> anyhow::Result<u64> {
        anyhow::ensure!(
            !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()),
            "pg_search {label} version is not numeric"
        );
        s.parse()
            .map_err(|_| anyhow::anyhow!("pg_search {label} version is out of range"))
    };
    let major = parse_component(maj_s, "major")?;
    let minor = parse_component(min_s, "minor")?;
    let patch = parse_component(pat_s, "patch")?;

    anyhow::ensure!(
        major == SUPPORTED_PG_SEARCH_MAJOR
            && minor == SUPPORTED_PG_SEARCH_MINOR
            && patch >= MIN_PG_SEARCH_PATCH,
        "pg_search version is outside the supported 0.28.x (>= 0.28.1) line"
    );

    Ok(())
}

/// Queries `pdb.version_info()` on `db` and verifies the installed `pg_search`
/// version against the supported `0.28.x` (`>= 0.28.1`) floor.
///
/// Database errors are mapped to an opaque message so raw SQL or connection
/// error strings never escape readiness probes.
pub async fn check_paradedb_version<C: ConnectionTrait>(db: &C) -> anyhow::Result<VersionInfo> {
    let info = diagnostics::version_info(db)
        .await
        .map_err(|_| anyhow::anyhow!("paradedb version_info probe failed"))?;
    validate_pg_search_version(&info.version)?;
    Ok(info)
}

/// NestRS injectable health provider checking ParadeDB readiness and startup
/// via `pdb.version_info()` on the application's SeaORM pool.
///
/// Register `ParadeDbHealth` in a module alongside `HealthModule` and
/// `SeaOrmDatabaseModule`:
///
/// ```rust,ignore
/// #[module(
///     imports = [SeaOrmDatabaseModule, HealthModule],
///     providers = [ParadeDbHealth],
/// )]
/// pub struct ApiModule;
/// ```
#[injectable]
pub struct ParadeDbHealth {
    #[inject]
    db: Arc<DatabaseConnection>,
}

impl ParadeDbHealth {
    /// Creates a [`ParadeDbHealth`] provider from an explicit SeaORM pool.
    #[must_use]
    pub fn new(db: Arc<DatabaseConnection>) -> Self {
        Self { db }
    }
}

#[indicators]
impl ParadeDbHealth {
    #[readiness]
    async fn paradedb_version(&self) -> anyhow::Result<()> {
        self.db
            .ping()
            .await
            .map_err(|_| anyhow::anyhow!("paradedb database pool is unreachable"))?;
        check_paradedb_version(self.db.as_ref()).await?;
        Ok(())
    }

    #[startup]
    async fn paradedb_startup(&self) -> anyhow::Result<()> {
        self.paradedb_version().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_supported_0_28_versions() {
        for v in [
            "0.28.1",
            "0.28.3",
            "0.28.12",
            "0.28.3-rc1",
            "0.28.3+pg18",
            " 0.28.3 ",
        ] {
            assert!(
                validate_pg_search_version(v).is_ok(),
                "expected {v:?} to be accepted"
            );
        }
    }

    #[test]
    fn rejects_unsupported_and_malformed_versions() {
        for v in [
            "0.28.0",
            "0.27.9",
            "0.29.0",
            "1.0.0",
            "",
            "0.28",
            "0.28.3.1",
            "abc.def.ghi",
            "v0.28.3",
            "+0.28.3",
            "0.+28.3",
            "0.28.+3",
        ] {
            assert!(
                validate_pg_search_version(v).is_err(),
                "expected {v:?} to be rejected"
            );
        }
    }
}
