//! Product entity, ParadeDB search service, HTTP/GraphQL endpoints, and
//! operator index-verification controller.

pub mod admin_controller;
pub mod controller;
pub mod entity;
pub mod resolver;
pub mod search_service;

/// Name of the primary ParadeDB BM25 + vector index on `products`.
pub const PRODUCTS_SEARCH_INDEX: &str = "products_search_idx";

/// Name of the replacement index created by the concurrent rebuild migration.
pub const PRODUCTS_SEARCH_INDEX_V2: &str = "products_search_idx_v2";
