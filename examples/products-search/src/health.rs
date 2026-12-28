//! ParadeDB readiness and startup health indicator re-export.
//!
//! `ParadeDbHealth` pings `pdb.version_info()` on the injected SeaORM pool and
//! verifies that `pg_search` is within the supported `0.28.x` (`>= 0.28.1`) line.
//! `/health/live` stays independent of ParadeDB; `/health/ready` and
//! `/health/startup` surface opaque status without leaking raw database errors.

pub use nest_rs_paradedb::ParadeDbHealth;
