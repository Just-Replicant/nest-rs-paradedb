//! Authorization policy (`AbilityFactory`) and module wiring for products search.

use nest_rs::authz::{AbilityBuilder, AbilityFactory, AbilityGuard, Action};
use nest_rs::core::{injectable, module};
use nest_rs::graphql::GraphqlView;
use nest_rs::http::EndpointGuards;

use crate::authn::{AppAuthnGuard, Claims, JwtBearerStrategy};
use crate::products::entity;

/// Per-request ability factory granting tenant-scoped `Read` and admin `Manage`.
#[injectable]
#[derive(Default)]
pub struct ProductAbility;

impl AbilityFactory for ProductAbility {
    type Actor = Claims;

    fn define(&self, actor: &Claims, ab: &mut AbilityBuilder) {
        let org_id = actor.org_id;
        ab.can(Action::Read, entity::Entity)
            .when(move |p| p.eq(entity::Column::OrgId, org_id));
        if actor.is_admin {
            ab.can(Action::Manage, entity::Entity)
                .when(move |p| p.eq(entity::Column::OrgId, org_id));
        }
    }
}

/// Concrete authorization guard used by HTTP routes and GraphQL operations.
pub type AuthzGuard = AbilityGuard<ProductAbility>;

/// Registers authentication and authorization providers for HTTP controllers.
#[module(providers = [JwtBearerStrategy, AppAuthnGuard, ProductAbility, AuthzGuard])]
pub struct AuthzModule;

/// Attaches the same `(AppAuthnGuard, AuthzGuard)` stack to the GraphQL endpoint.
#[module(
    imports = [AuthzModule],
    providers = [EndpointGuards<GraphqlView, (AppAuthnGuard, AuthzGuard)>],
)]
pub struct AuthzGraphqlModule;
