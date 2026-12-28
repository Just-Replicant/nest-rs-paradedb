//! Authorized operator route for ParadeDB index integrity verification.
//!
//! `pdb.verify_index()` stays on this `Manage`-gated operator endpoint rather
//! than on the unauthenticated `/health/ready` readiness probe.

use std::sync::Arc;

use nest_rs::authz::Manage;
use nest_rs::http::{Json, controller, routes};
use nest_rs::seaorm::ServiceError;
use nest_rs::seaorm::sea_orm::DatabaseConnection;
use nest_rs_paradedb::dto::VerifyIndexReport;
use nest_rs_paradedb::verify_index_report;

use crate::authn::AppAuthnGuard;
use crate::authz::AuthzGuard;
use crate::products::{PRODUCTS_SEARCH_INDEX, entity};

/// Operator-only HTTP controller mounted at `/admin`.
#[controller(path = "/admin")]
#[use_guards(AppAuthnGuard, AuthzGuard)]
pub struct SearchIndexAdminController {
    #[inject]
    db: Arc<DatabaseConnection>,
}

#[routes]
impl SearchIndexAdminController {
    /// Runs `pdb.verify_index('products_search_idx')` and returns a
    /// serializable `VerifyIndexReport`.
    #[get("/search-index/verify")]
    #[authorize(Manage, entity::Entity)]
    pub async fn verify_index(&self) -> Result<Json<VerifyIndexReport>, ServiceError> {
        let report =
            verify_index_report(&*self.db, PRODUCTS_SEARCH_INDEX, Default::default()).await?;
        Ok(Json(report))
    }
}
