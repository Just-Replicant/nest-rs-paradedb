//! Root NestRS module wiring HTTP, GraphQL, Authn/Authz, SeaORM, Health,
//! and ParadeDB search controllers/resolvers.

use nest_rs::authn::AuthnModule;
use nest_rs::core::module;
use nest_rs::graphql::GraphqlModule;
use nest_rs::health::HealthModule;
use nest_rs::seaorm::SeaOrmDatabaseModule;

use crate::authz::{AuthzGraphqlModule, AuthzModule};
use crate::health::ParadeDbHealth;
use crate::products::admin_controller::SearchIndexAdminController;
use crate::products::controller::ProductsSearchController;
use crate::products::resolver::ProductsSearchResolver;
use crate::products::search_service::ProductsSearchService;

/// Products feature module bundling the search service, HTTP controller,
/// operator admin controller, and GraphQL resolver.
#[module(
    imports = [AuthzModule, AuthzGraphqlModule],
    providers = [
        ProductsSearchService,
        ProductsSearchResolver,
        ProductsSearchController,
        SearchIndexAdminController,
    ],
)]
pub struct ProductsModule;

/// Top-level API module for the runnable `products-search` example application.
#[module(
    imports = [
        SeaOrmDatabaseModule,
        AuthnModule,
        HealthModule,
        GraphqlModule,
        ProductsModule,
    ],
    providers = [ParadeDbHealth],
)]
pub struct ApiModule;
