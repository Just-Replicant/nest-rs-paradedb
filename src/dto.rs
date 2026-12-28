//! Shared wire DTOs for HTTP and GraphQL ParadeDB search endpoints.

use nest_rs_core::{input, output};
use uuid::Uuid;

/// Maximum vector embedding dimensions accepted on wire DTOs.
pub const MAX_VECTOR_DIMENSIONS: usize = 16_000;

/// Maximum pagination offset accepted by scoped ParadeDB searches.
pub const MAX_SEARCH_OFFSET: u64 = 1_000;

/// Lexical search input DTO (`GET /search` or GraphQL argument).
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[input]
pub struct SearchQuery {
    /// Bound token search query (`1..=200` characters).
    #[validate(length(min = 1, max = 200))]
    pub q: String,
    /// Page size (`1..=100`, clamped via `nest_rs_seaorm::clamp_page_size`).
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    /// Offset into Top-K results (`0..=1000`).
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
    /// Optional allowlisted terms-facet field name.
    #[validate(length(min = 1, max = 64))]
    pub facet: Option<String>,
    /// Optional category equality filter.
    #[validate(length(min = 1, max = 64))]
    pub category: Option<String>,
}

/// Vector nearest-neighbor search input DTO (`POST /nearest` or GraphQL argument).
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[input]
pub struct NearestQuery {
    /// Query embedding vector (`1..=16000` elements; exact dimension checked by `SearchVector`).
    #[validate(length(min = 1, max = 16000))]
    pub embedding: Vec<f32>,
    /// Page size (`1..=100`).
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    /// Offset into Top-K results (`0..=1000`).
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
}

/// Hybrid BM25 + vector RRF search input DTO (`POST /hybrid` or GraphQL argument).
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[input]
pub struct HybridQuery {
    /// Bound token search query (`1..=200` characters).
    #[validate(length(min = 1, max = 200))]
    pub q: String,
    /// Query embedding vector (`1..=16000` elements; exact dimension checked by `SearchVector`).
    #[validate(length(min = 1, max = 16000))]
    pub embedding: Vec<f32>,
    /// Page size (`1..=100`).
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    /// Offset into Top-K results (`0..=1000`).
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
}

/// Offset pagination query DTO for HTTP routes such as `GET /{id}/similar`.
#[input]
pub struct PageQuery {
    /// Page size (`1..=100`).
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    /// Offset into Top-K results (`0..=1000`).
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
}

/// More-Like-This search input DTO.
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[input]
pub struct SimilarQuery {
    /// Unique identifier of the reference document.
    pub id: Uuid,
    /// Page size (`1..=100`).
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    /// Offset into Top-K results (`0..=1000`).
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
}

/// One wire search hit wrapping an `Exposed::Wire` item.
///
/// `score` is omitted from JSON serialization when `None` (the default on
/// shared-index tenant searches).
#[output]
#[derive(Debug, PartialEq)]
pub struct SearchHit<T> {
    /// The NestRS `Exposed::Wire` DTO mapped from the entity row.
    pub item: T,
    /// Optional HTML-escaped snippet with allowlisted highlight tags only.
    pub snippet: Option<String>,
    /// Optional BM25 score, populated only when `E: TenantPrivateScores<E>` and `with_score()` was called.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f32>,
}

/// One terms-facet bucket returned by `pdb.agg`.
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
#[output]
#[derive(Debug, PartialEq, Eq)]
pub struct FacetBucket {
    /// Stringified term value (supports string, numeric, and boolean ParadeDB keys).
    pub value: String,
    /// Number of tenant-visible documents matching this bucket.
    pub count: u64,
}

/// Aggregated terms facet mapped from `pdb.agg(...) OVER ()`.
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
#[output]
#[derive(Debug, PartialEq, Eq)]
pub struct FacetResult {
    /// Allowlisted field name that was aggregated.
    pub field: String,
    /// Returned term buckets ordered by ParadeDB's aggregation result.
    pub buckets: Vec<FacetBucket>,
    /// Count of matching documents not included in `buckets`.
    pub sum_other_doc_count: u64,
}

/// Paginated wire search response returned by [`ScopedSearch::execute_wire`](crate::ScopedSearch::execute_wire).
#[output]
#[derive(Debug, PartialEq)]
pub struct SearchPage<T> {
    /// Wire hits for the requested page.
    pub hits: Vec<SearchHit<T>>,
    /// Tenant-scoped terms facets computed alongside the search hits.
    pub facets: Vec<FacetResult>,
    /// `true` when one additional matching hit existed beyond `offset + limit`.
    pub has_more: bool,
    /// Clamped page size applied to this query (`1..=100`).
    pub limit: u32,
    /// Capped offset applied to this query (`0..=1000`).
    pub offset: u32,
}

/// Single integrity check entry returned by `pdb.verify_index`.
#[output]
#[derive(Debug, PartialEq, Eq)]
pub struct VerifyCheck {
    /// Name of the ParadeDB integrity check.
    pub check_name: String,
    /// Whether the check passed.
    pub passed: bool,
    /// Optional human-readable diagnostic details.
    pub details: Option<String>,
}

/// Operator report returned by an authorized `pdb.verify_index` route.
#[output]
#[derive(Debug, PartialEq, Eq)]
pub struct VerifyIndexReport {
    /// Name of the verified ParadeDB index.
    pub index: String,
    /// Individual integrity check outcomes.
    pub checks: Vec<VerifyCheck>,
}

#[cfg(feature = "graphql")]
mod graphql_generic_outputs {
    use std::borrow::Cow;

    use async_graphql::indexmap::IndexMap;
    use async_graphql::parser::types::Field;
    use async_graphql::registry::{Deprecation, MetaField, MetaType, MetaTypeId, Registry};
    use async_graphql::{
        ContainerType, Context, ContextSelectionSet, ObjectType, OutputType, Positioned,
        ServerResult, Value,
    };

    use super::{FacetResult, SearchHit, SearchPage};

    fn meta_field(name: &str, description: &str, ty: String) -> MetaField {
        MetaField {
            name: name.to_owned(),
            description: Some(description.to_owned()),
            args: IndexMap::new(),
            ty,
            deprecation: Deprecation::NoDeprecated,
            cache_control: Default::default(),
            external: false,
            requires: None,
            provides: None,
            visible: None,
            shareable: false,
            inaccessible: false,
            tags: Vec::new(),
            override_from: None,
            compute_complexity: None,
            directive_invocations: Vec::new(),
            requires_scopes: Vec::new(),
        }
    }

    impl<T: OutputType> ContainerType for SearchHit<T> {
        async fn resolve_field(&self, ctx: &Context<'_>) -> ServerResult<Option<Value>> {
            match ctx.item.node.name.node.as_str() {
                "item" => {
                    let ctx_obj = ctx.with_selection_set(&ctx.item.node.selection_set);
                    OutputType::resolve(&self.item, &ctx_obj, ctx.item)
                        .await
                        .map(Some)
                }
                "snippet" => {
                    let ctx_obj = ctx.with_selection_set(&ctx.item.node.selection_set);
                    OutputType::resolve(&self.snippet, &ctx_obj, ctx.item)
                        .await
                        .map(Some)
                }
                "score" => {
                    let ctx_obj = ctx.with_selection_set(&ctx.item.node.selection_set);
                    OutputType::resolve(&self.score, &ctx_obj, ctx.item)
                        .await
                        .map(Some)
                }
                _ => Ok(None),
            }
        }
    }

    impl<T: OutputType> ObjectType for SearchHit<T> {}

    impl<T: OutputType> OutputType for SearchHit<T> {
        fn type_name() -> Cow<'static, str> {
            Cow::Owned(format!("{}SearchHit", T::type_name()))
        }

        fn create_type_info(registry: &mut Registry) -> String {
            let name = Self::type_name().into_owned();
            registry.create_output_type::<Self, _>(MetaTypeId::Object, |registry| {
                let mut fields = IndexMap::new();
                fields.insert(
                    "item".to_owned(),
                    meta_field(
                        "item",
                        "Wire item mapped from Exposed::Wire.",
                        T::create_type_info(registry),
                    ),
                );
                fields.insert(
                    "snippet".to_owned(),
                    meta_field(
                        "snippet",
                        "Optional HTML-escaped snippet.",
                        <Option<String> as OutputType>::create_type_info(registry),
                    ),
                );
                fields.insert(
                    "score".to_owned(),
                    meta_field(
                        "score",
                        "Optional BM25 score (tenant-private indexes only).",
                        <Option<f32> as OutputType>::create_type_info(registry),
                    ),
                );
                MetaType::Object {
                    name: name.clone(),
                    description: Some("One wire search hit.".to_owned()),
                    fields,
                    cache_control: Default::default(),
                    extends: false,
                    shareable: false,
                    resolvable: true,
                    keys: None,
                    visible: None,
                    inaccessible: false,
                    tags: Vec::new(),
                    is_subscription: false,
                    rust_typename: Some(std::any::type_name::<Self>()),
                    directive_invocations: Vec::new(),
                    interface_object: false,
                    requires_scopes: Vec::new(),
                }
            })
        }

        async fn resolve(
            &self,
            ctx: &ContextSelectionSet<'_>,
            _field: &Positioned<Field>,
        ) -> ServerResult<Value> {
            async_graphql::resolver_utils::resolve_container(ctx, self).await
        }
    }

    impl<T: OutputType> ContainerType for SearchPage<T> {
        async fn resolve_field(&self, ctx: &Context<'_>) -> ServerResult<Option<Value>> {
            match ctx.item.node.name.node.as_str() {
                "hits" => {
                    let ctx_obj = ctx.with_selection_set(&ctx.item.node.selection_set);
                    OutputType::resolve(&self.hits, &ctx_obj, ctx.item)
                        .await
                        .map(Some)
                }
                "facets" => {
                    let ctx_obj = ctx.with_selection_set(&ctx.item.node.selection_set);
                    OutputType::resolve(&self.facets, &ctx_obj, ctx.item)
                        .await
                        .map(Some)
                }
                "hasMore" => {
                    let ctx_obj = ctx.with_selection_set(&ctx.item.node.selection_set);
                    OutputType::resolve(&self.has_more, &ctx_obj, ctx.item)
                        .await
                        .map(Some)
                }
                "limit" => {
                    let ctx_obj = ctx.with_selection_set(&ctx.item.node.selection_set);
                    OutputType::resolve(&self.limit, &ctx_obj, ctx.item)
                        .await
                        .map(Some)
                }
                "offset" => {
                    let ctx_obj = ctx.with_selection_set(&ctx.item.node.selection_set);
                    OutputType::resolve(&self.offset, &ctx_obj, ctx.item)
                        .await
                        .map(Some)
                }
                _ => Ok(None),
            }
        }
    }

    impl<T: OutputType> ObjectType for SearchPage<T> {}

    impl<T: OutputType> OutputType for SearchPage<T> {
        fn type_name() -> Cow<'static, str> {
            Cow::Owned(format!("{}SearchPage", T::type_name()))
        }

        fn create_type_info(registry: &mut Registry) -> String {
            let name = Self::type_name().into_owned();
            registry.create_output_type::<Self, _>(MetaTypeId::Object, |registry| {
                let mut fields = IndexMap::new();
                fields.insert(
                    "hits".to_owned(),
                    meta_field(
                        "hits",
                        "Wire hits for the requested page.",
                        <Vec<SearchHit<T>> as OutputType>::create_type_info(registry),
                    ),
                );
                fields.insert(
                    "facets".to_owned(),
                    meta_field(
                        "facets",
                        "Tenant-scoped terms facets.",
                        <Vec<FacetResult> as OutputType>::create_type_info(registry),
                    ),
                );
                fields.insert(
                    "hasMore".to_owned(),
                    meta_field(
                        "hasMore",
                        "Whether an extra hit existed beyond offset + limit.",
                        <bool as OutputType>::create_type_info(registry),
                    ),
                );
                fields.insert(
                    "limit".to_owned(),
                    meta_field(
                        "limit",
                        "Clamped page size (1..=100).",
                        <u32 as OutputType>::create_type_info(registry),
                    ),
                );
                fields.insert(
                    "offset".to_owned(),
                    meta_field(
                        "offset",
                        "Capped offset (0..=1000).",
                        <u32 as OutputType>::create_type_info(registry),
                    ),
                );
                MetaType::Object {
                    name: name.clone(),
                    description: Some("Paginated wire search response.".to_owned()),
                    fields,
                    cache_control: Default::default(),
                    extends: false,
                    shareable: false,
                    resolvable: true,
                    keys: None,
                    visible: None,
                    inaccessible: false,
                    tags: Vec::new(),
                    is_subscription: false,
                    rust_typename: Some(std::any::type_name::<Self>()),
                    directive_invocations: Vec::new(),
                    interface_object: false,
                    requires_scopes: Vec::new(),
                }
            })
        }

        async fn resolve(
            &self,
            ctx: &ContextSelectionSet<'_>,
            _field: &Positioned<Field>,
        ) -> ServerResult<Value> {
            async_graphql::resolver_utils::resolve_container(ctx, self).await
        }
    }
}
