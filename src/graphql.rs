//! GraphQL `OutputType` / `ObjectType` implementations for generic ParadeDB
//! search DTOs (`SearchHit<T>` and `SearchPage<T>`).
//!
//! Concrete DTOs (`SearchQuery`, `NearestQuery`, `HybridQuery`, `SimilarQuery`,
//! `FacetBucket`, `FacetResult`, `VerifyCheck`, `VerifyIndexReport`) derive
//! `async_graphql::InputObject` or `async_graphql::SimpleObject` directly in
//! [`crate::dto`]. Generic response wrappers implement `ContainerType`,
//! `ObjectType`, and `OutputType` here so any `Exposed::Wire` GraphQL object
//! `T` can be returned directly from `#[resolver]` / `#[operations]` / `#[query]`
//! fields with camelCase GraphQL names (`hasMore`, `sumOtherDocCount`, etc.).

use std::borrow::Cow;

use async_graphql::indexmap::IndexMap;
use async_graphql::parser::types::Field;
use async_graphql::registry::{Deprecation, MetaField, MetaType, MetaTypeId, Registry};
use async_graphql::{
    ContainerType, Context, ContextSelectionSet, ObjectType, OutputType, Positioned, ServerResult,
    Value,
};

use crate::dto::{FacetResult, SearchHit, SearchPage};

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
                    "Optional BM25 score (populated only on tenant-private indexes).",
                    <Option<f32> as OutputType>::create_type_info(registry),
                ),
            );
            MetaType::Object {
                name: name.clone(),
                description: Some("One ParadeDB search hit.".to_owned()),
                fields,
                cache_control: Default::default(),
                extends: false,
                shareable: false,
                resolvable: true,
                keys: None,
                visible: None,
                inaccessible: false,
                interface_object: false,
                tags: Vec::new(),
                is_subscription: false,
                rust_typename: Some(std::any::type_name::<Self>()),
                directive_invocations: Vec::new(),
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
                    "Whether another hit exists beyond offset + limit.",
                    <bool as OutputType>::create_type_info(registry),
                ),
            );
            fields.insert(
                "limit".to_owned(),
                meta_field(
                    "limit",
                    "Clamped page size applied to this query.",
                    <u32 as OutputType>::create_type_info(registry),
                ),
            );
            fields.insert(
                "offset".to_owned(),
                meta_field(
                    "offset",
                    "Capped offset applied to this query.",
                    <u32 as OutputType>::create_type_info(registry),
                ),
            );
            MetaType::Object {
                name: name.clone(),
                description: Some("Paginated ParadeDB search response.".to_owned()),
                fields,
                cache_control: Default::default(),
                extends: false,
                shareable: false,
                resolvable: true,
                keys: None,
                visible: None,
                inaccessible: false,
                interface_object: false,
                tags: Vec::new(),
                is_subscription: false,
                rust_typename: Some(std::any::type_name::<Self>()),
                directive_invocations: Vec::new(),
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

#[cfg(test)]
mod tests {
    use async_graphql::{EmptyMutation, EmptySubscription, Object, Schema, SimpleObject};

    use crate::dto::{
        FacetBucket, FacetResult, HybridQuery, NearestQuery, SearchHit, SearchPage, SearchQuery,
        SimilarQuery,
    };

    #[derive(SimpleObject, Clone)]
    struct SampleItem {
        id: String,
        title: String,
    }

    struct QueryRoot;

    #[Object]
    impl QueryRoot {
        async fn product_search(&self, query: SearchQuery) -> SearchPage<SampleItem> {
            SearchPage {
                hits: vec![SearchHit {
                    item: SampleItem {
                        id: "1".into(),
                        title: query.q,
                    },
                    snippet: Some("<b>running</b>".into()),
                    score: None,
                }],
                facets: vec![FacetResult {
                    field: "category".into(),
                    buckets: vec![FacetBucket {
                        value: "footwear".into(),
                        count: 2,
                    }],
                    sum_other_doc_count: 0,
                }],
                has_more: true,
                limit: query.limit.unwrap_or(10),
                offset: query.offset.unwrap_or(0),
            }
        }

        async fn product_nearest(&self, _query: NearestQuery) -> SearchPage<SampleItem> {
            SearchPage::empty(10, 0)
        }

        async fn product_hybrid(&self, _query: HybridQuery) -> SearchPage<SampleItem> {
            SearchPage::empty(10, 0)
        }

        async fn product_similar(&self, _query: SimilarQuery) -> SearchPage<SampleItem> {
            SearchPage::empty(10, 0)
        }
    }

    #[tokio::test]
    async fn graphql_schema_exposes_camel_case_fields_and_resolves_search_page() {
        let schema = Schema::build(QueryRoot, EmptyMutation, EmptySubscription).finish();
        let sdl = schema.sdl();
        assert!(sdl.contains("productSearch(query: SearchQuery!): SampleItemSearchPage!"));
        assert!(sdl.contains("productNearest(query: NearestQuery!): SampleItemSearchPage!"));
        assert!(sdl.contains("productHybrid(query: HybridQuery!): SampleItemSearchPage!"));
        assert!(sdl.contains("productSimilar(query: SimilarQuery!): SampleItemSearchPage!"));
        assert!(sdl.contains("hasMore: Boolean!"));
        assert!(sdl.contains("sumOtherDocCount: Int!"));

        let res = schema
            .execute(
                r#"{
                    productSearch(query: { q: "running shoes", limit: 5 }) {
                        hits { item { id title } snippet score }
                        facets { field buckets { value count } sumOtherDocCount }
                        hasMore
                        limit
                        offset
                    }
                }"#,
            )
            .await;
        assert!(
            res.errors.is_empty(),
            "unexpected GraphQL errors: {:?}",
            res.errors
        );
        let data = serde_json::to_value(res.data).expect("serialize graphql data");
        assert_eq!(data["productSearch"]["hasMore"], true);
        assert_eq!(data["productSearch"]["limit"], 5);
        assert_eq!(
            data["productSearch"]["hits"][0]["score"],
            serde_json::Value::Null
        );
        assert_eq!(
            data["productSearch"]["hits"][0]["snippet"],
            "<b>running</b>"
        );
        assert_eq!(
            data["productSearch"]["facets"][0]["buckets"][0]["value"],
            "footwear"
        );
    }
}
