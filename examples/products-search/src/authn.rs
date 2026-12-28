//! JWT authentication strategy and ambient `Claims` for the example app.

use std::sync::Arc;

use nest_rs::authn::{
    AuthError, AuthnGuard, JwtService, PrincipalIdentity, Strategy, bearer_token,
};
use nest_rs::core::injectable;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Authenticated caller claims bound to the NestRS request ambient context.
#[derive(Clone, Debug, Serialize, Deserialize, PrincipalIdentity)]
pub struct Claims {
    /// Subject / actor identifier.
    #[principal(actor)]
    pub sub: String,
    /// Tenant / organization identifier used for `partition_by([OrgId])`.
    #[principal(tenant)]
    pub org_id: Uuid,
    /// Whether the caller holds operator (`Manage`) privileges inside `org_id`.
    #[serde(default)]
    pub is_admin: bool,
}

/// Returns the current authenticated caller's `org_id`, if present in ambient context.
pub fn current_org_id() -> Option<Uuid> {
    nest_rs::core::ambient::<Claims>().map(|claims| claims.org_id)
}

/// Bearer JWT authentication strategy backed by NestRS's `JwtService`.
#[injectable]
pub struct JwtBearerStrategy {
    #[inject]
    jwt: Arc<JwtService>,
}

#[async_trait::async_trait]
impl Strategy for JwtBearerStrategy {
    type Principal = Claims;

    async fn authenticate(
        &self,
        req: &mut nest_rs::http::Request,
    ) -> Result<Self::Principal, AuthError> {
        let token = bearer_token(req.headers()).ok_or(AuthError::MissingCredentials)?;
        self.jwt
            .verify::<Claims>(token)
            .await
            .map_err(|_| AuthError::InvalidToken)
    }
}

/// Concrete authentication guard type used by HTTP controllers and GraphQL.
pub type AppAuthnGuard = AuthnGuard<JwtBearerStrategy>;
