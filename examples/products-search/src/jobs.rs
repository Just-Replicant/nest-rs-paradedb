//! Background job ambient tenant helper.
//!
//! `ScopedSearch` fails closed inside `system_unit` / background jobs unless
//! an explicit job tenant is installed in the ambient context.

use nest_rs::core::AmbientValue;
use uuid::Uuid;

/// Ambient tenant scope for background jobs executing inside `system_unit`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobTenant {
    /// Tenant / organization identifier that the background job is scoped to.
    pub org_id: Uuid,
}

impl AmbientValue for JobTenant {}

/// Returns the active background job's `org_id`, if installed.
pub fn current_job_org_id() -> Option<Uuid> {
    nest_rs::core::ambient::<JobTenant>().map(|tenant| tenant.org_id)
}
