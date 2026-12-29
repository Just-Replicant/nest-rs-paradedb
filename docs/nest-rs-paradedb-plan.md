# nest-rs-paradedb: Complete Implementation Plan

This document is the single remaining work plan for `nest-rs-paradedb`. Every search feature, NestRS edge, operator surface, security rule, test, and documentation change that belongs in this repository is specified here. Implementation of this plan finishes the companion. There is no later phase.

**Current baseline:** `nest-rs-paradedb` 0.1.0 already ships Path A (`RepoParadeDbExt`), Path B (`ScopedSearch`) with `match_any` / `match_all`, snippets, terms facets, `nearest`, hybrid RRF, `more_like_this_id`, HTTP, GraphQL, health, `verify_index`, and the `products-search` example.

**This plan produces:** `nest-rs-paradedb` 0.2.0. Behavior of existing APIs may change when the change makes the companion safer, more complete, or aligned with `sea-orm-paradedb` 0.3 and NestRS 7.1.2.

**Depends on:** published `sea-orm-paradedb` 0.3, `sea-query-paradedb` 0.3, and `sea-orm-paradedb-macros` 0.3 from crates.io. CI fails if the lockfile resolves a git or path dependency for those crates. Local development may use `[patch.crates-io]` against a sibling checkout.

**Sources:**

- https://github.com/YV17labs/NestRS
- https://docs.rs/nest-rs/7.1.2/nest_rs/
- https://docs.rs/nest-rs-seaorm/7.1.2/nest_rs_seaorm/
- https://docs.rs/nest-rs-authz/7.1.2/nest_rs_authz/
- https://docs.rs/nest-rs-graphql/7.1.2/nest_rs_graphql/
- https://docs.rs/nest-rs-mcp/7.1.2/nest_rs_mcp/
- https://docs.rs/nest-rs-ws/7.1.2/nest_rs_ws/
- https://docs.rs/nest-rs-testing/7.1.2/nest_rs_testing/
- https://docs.rs/sea-orm-paradedb/0.3.0/sea_orm_paradedb/
- https://www.paradedb.com/docs/reference/overview
- https://www.paradedb.com/docs/reference/full-text/overview
- https://www.paradedb.com/docs/reference/aggregates/overview
- https://www.paradedb.com/docs/reference/vector/querying
- https://www.paradedb.com/docs/reference/hybrid/rrf
- https://www.paradedb.com/docs/reference/joins/overview
- https://www.paradedb.com/docs/reference/sql-functions
- https://release-plz.dev/docs/github/quickstart

## Table of Contents

- [1. Goal and Scope](#1-goal-and-scope)
- [2. Version, TLS, and MSRV Alignment](#2-version-tls-and-msrv-alignment)
- [3. Crate Layout](#3-crate-layout)
- [4. NestRS 7.1.2 Seams](#4-nestrs-712-seams)
- [5. Security Model](#5-security-model)
- [6. Public API](#6-public-api)
- [7. Query Surface](#7-query-surface)
- [8. Highlighting, Scores, Distances, and Pagination](#8-highlighting-scores-distances-and-pagination)
- [9. Aggregations](#9-aggregations)
- [10. Vector, Hybrid, Chunked Search, and Joins](#10-vector-hybrid-chunked-search-and-joins)
- [11. HTTP, GraphQL, MCP, and WebSockets](#11-http-graphql-mcp-and-websockets)
- [12. Health, Operator, and Index Lifecycle](#12-health-operator-and-index-lifecycle)
- [13. Reference Example](#13-reference-example)
- [14. Testing and CI](#14-testing-and-ci)
- [15. Documentation](#15-documentation)
- [16. Publishing](#16-publishing)
- [17. Done Criteria](#17-done-criteria)

## 1. Goal and Scope

`sea-orm-paradedb` is the published ORM crate. This companion is the NestRS search product: `Repo`, `Exposed::Wire`, `#[authorize]`, GraphQL, MCP, WebSockets, health, operator routes, and the ambient unit of work.

0.1.0 proved the security model. 0.2.0 wraps every ParadeDB search capability that `sea-orm-paradedb` 0.3 already exposes, under the same fail-closed rules. SQL builders stay in the core crate. NestRS mapping, allowlists, DTOs, and edges stay here.

Work in this single phase:

1. Align pins: NestRS `=7.1.2`, `sea-orm-paradedb = "0.3"`, ParadeDB `pg_search` floor `0.28.4`, target `0.28.5` on PostgreSQL 18.
2. Expand Path A and Path B to the full lexical, aggregation, vector, hybrid, chunked, and join surfaces.
3. Change existing behavior where 0.1.0 is incomplete: Path A always applies live-row and tenant predicates; search boxes query every allowlisted text field; hybrid pages carry snippets and facets; deep pages use search-after; GraphQL omits absent scores.
4. Ship HTTP, GraphQL, MCP, and WebSocket edges on the same DTOs and `ProductsSearchService`.
5. Ship the full authorized operator console: verify, list, schema, segments, vacuum/merge info, vector info, reindex, concurrent rebuild leftovers, synonym management.
6. Expand the example app, tests, CI, README, CHANGELOG, and publish path so 0.2.0 is the finished crate.

## 2. Version, TLS, and MSRV Alignment

- **NestRS:** 7.1.2, lockstep `=7.1.2`. `__private` seams may change in any NestRS release. Recheck `current_executor`, `contained_text`, and `contained_value` before moving the pin. Cargo.toml currently accepts `"7"`; 0.2.0 restores the lockstep pin.
- **SeaORM:** NestRS 7.1.2 and `sea-orm-paradedb` 0.3 both use SeaORM 2.0. Cargo unifies them.
- **Core crate:** `sea-orm-paradedb = "0.3"` with `migration`, `runtime`, `runtime-tokio`, `vector`, and `macros`.
- **ParadeDB:** PostgreSQL 18. Floor `pg_search` 0.28.4, matching `sea-orm-paradedb` 0.3. Target 0.28.5 so `pdb.json_dynamic`, `expand_dots=false`, and scalar-subquery vectors are available. Image `paradedb/paradedb:0.28.5-pg18`. After the first successful pull, record the digest and pin nightly CI to that digest. Health accepts `0.28.4` and `0.28.5`.
- **MSRV:** Rust **1.100**. Edition 2024. NestRS 7.1.2 requires 1.100.
- **TLS:** `sea-orm` `runtime-tokio` plus sqlx `tls-rustls-aws-lc-rs`. `deny.toml` bans `ring`, `native-tls`, and `openssl-sys`.
- **License:** MIT
- **async-graphql:** NestRS 7.1.2 pin. GraphQL derives use `nest_rs_graphql::async_graphql`.

```toml
[package]
name = "nest-rs-paradedb"
version = "0.2.0"
edition = "2024"
rust-version = "1.100"
license = "MIT"
description = "NestRS 7.1 ParadeDB search on the ambient SeaORM unit of work"
repository = "https://github.com/Just-Replicant/nest-rs-paradedb"
documentation = "https://docs.rs/nest-rs-paradedb"
readme = "README.md"
keywords = ["nestrs", "paradedb", "seaorm", "search", "postgres"]
categories = ["database"]
publish = true

[package.metadata.docs.rs]
all-features = true
rustdoc-args = ["--cfg", "docsrs"]

[dependencies]
sea-orm-paradedb = { version = "=0.3.0", default-features = false, features = [
  "migration",
  "runtime",
  "runtime-tokio",
  "vector",
  "macros",
] }
sea-orm = { version = "2.0", default-features = false, features = [
  "sqlx-postgres",
  "runtime-tokio",
  "macros",
  "with-uuid",
  "with-chrono",
  "with-json",
  "postgres-array",
  "postgres-vector",
] }
sqlx = { version = "0.9", default-features = false, features = [
  "runtime-tokio",
  "postgres",
  "tls-rustls-aws-lc-rs",
] }
nest-rs-core = "=7.1.2"
nest-rs-database = "=7.1.2"
nest-rs-seaorm = { version = "=7.1.2", features = ["http"] }
nest-rs-authz = "=7.1.2"
nest-rs-http = { version = "=7.1.2", optional = true }
nest-rs-graphql = { version = "=7.1.2", optional = true }
nest-rs-health = { version = "=7.1.2", optional = true }
nest-rs-mcp = { version = "=7.1.2", optional = true }
nest-rs-ws = { version = "=7.1.2", optional = true }
async-graphql = { version = "=7.2", optional = true, default-features = false }
anyhow = { version = "1", optional = true }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
uuid = { version = "1", features = ["serde", "v7"] }
tracing = "0.1"

[features]
default = ["http"]
http = ["nest-rs-seaorm/http", "dep:nest-rs-http"]
graphql = [
  "nest-rs-seaorm/graphql",
  "nest-rs-authz/graphql",
  "dep:nest-rs-graphql",
  "dep:async-graphql",
]
health = ["nest-rs-seaorm/health", "dep:nest-rs-health", "dep:anyhow"]
mcp = ["dep:nest-rs-mcp", "nest-rs-authz/mcp"]
ws = ["dep:nest-rs-ws", "nest-rs-authz/ws"]
```

Application examples depend on the `nest-rs` umbrella with `seaorm`, `http`, `authn`, `authz`, `health`, `graphql`, `mcp`, and `ws`.

## 3. Crate Layout

```text
nest-rs-paradedb/
├── Cargo.toml
├── rust-toolchain.toml
├── LICENSE
├── README.md
├── CHANGELOG.md
├── release-plz.toml
├── deny.toml
├── .github/workflows/{ci,nightly,release-plz}.yml
├── src/
│   ├── lib.rs
│   ├── ambient.rs
│   ├── tenant.rs
│   ├── query.rs              # typed SearchAst, boolean, boost, fuzzy, parse policy
│   ├── scoped.rs
│   ├── path_a.rs
│   ├── dto.rs
│   ├── facets.rs             # terms, range, histogram, date histogram, metrics, top hits
│   ├── snippet.rs
│   ├── page.rs               # offset + search-after cursor
│   ├── error.rs
│   ├── graphql.rs
│   ├── health.rs
│   ├── operator.rs
│   ├── mcp.rs
│   └── ws.rs
├── examples/products-search/
└── tests/
    ├── ambient_seams.rs
    ├── scoped_search.rs
    ├── http_graphql_mcp_ws_health.rs
    └── live_paradedb.rs
```

Rename the 0.1.0 phase-named test files as part of this phase.

## 4. NestRS 7.1.2 Seams

| Need | NestRS 7.1.2 surface | Visibility |
| --- | --- | --- |
| Lexical filter | `Repo::<E>::scoped(Action::Read).filter(...)` | public |
| Ability + soft delete | `scope_for::<E>(Action::Read)` | public |
| Soft-delete predicate | `live_condition::<E>()` when `E: SoftDeletable` | public |
| Wire mapping | `<E as Exposed>::Wire` | public |
| Page size | `clamp_page_size` (`1..=100`) | public |
| Ambient ability | `nest_rs_authz::current_ability()` | public |
| Path B connection | `nest_rs_seaorm::__private::current_executor()` | `__private`, pin `=7.1.2` |
| Contained predicate | `nest_rs_authz::__private::contained_text(&Expr)` | `__private`, pin `=7.1.2` |
| Contained bind value | `nest_rs_authz::__private::contained_value(&Value)` | `__private`, pin `=7.1.2` |
| Job scope | `current_executor_scope() == Some(ExecutorScope::Job)` | public |
| Readiness pool | injected `DatabaseConnection` | public |
| Statement timeout | NestRS pool `DEFAULT_STATEMENT_TIMEOUT` | inherited |

Isolate `__private` calls in `src/ambient.rs`. Recheck them on every NestRS bump. Fail closed when no executor is installed.

`contained_text` runs on every ParadeDB predicate, extra filter, tenant predicate, live-row predicate, search-after predicate, join predicate, and aggregation filter **before** render. `contained_value` runs on every bind. Custom SQL fragments fail before render.

A Job / `system_unit` executor is the only NestRS path that `scope_for` leaves unscoped. Path B treats a missing ability as a Job and fails closed unless `SearchTenant::job_tenant()` returns a tenant. Every other missing-ability path denies all rows.

Health probes run against the assembled container, outside a request unit of work. ParadeDB readiness calls `pdb.version_info()` on the pool. `pdb.indexes()` needs `pg_stat_scan_tables`, so it stays on the operator console. Probe bodies never include error text.

Search statements inherit the NestRS pool statement timeout. A cancelled search maps to `ServiceError` and answers opaquely on every edge.

## 5. Security Model

> **WARNING: Never leak hidden or masked columns via snippets, aggregations, top hits, or more-like-this fields**
>
> NestRS `#[expose]` seals `Exposed::Wire` and keeps raw `Model` off every edge. `pdb.snippet`, `pdb.snippets`, `pdb.snippet_positions`, `pdb.agg`, and `pdb.more_like_this` on a hidden or Ability-withheld column would return data from that column. Every highlight, aggregation field, MLT field, sort field, and top-hits projection goes through an allowlist, then maps through `<E as Exposed>::Wire`.

- **Two query paths on the NestRS unit of work**
  **Path A:** lexical filters compose on `Repo::<E>::scoped(Action::Read)`. `all_wire` and `page_wire` always AND `SearchTenant` equality. Soft-deletable Path A queries always AND `live_condition::<E>()`. Callers no longer repeat those predicates. `.all()` still returns models; wire helpers map `<E as Exposed>::Wire`.
  **Path B:** `ScopedSearch::<E>::read()` runs on `__private::current_executor()`, always ANDs `scope_for::<E>(Action::Read)`, always ANDs `live_condition::<E>()` when `E: SoftDeletable`, always ANDs the tenant partition filter, builds ParadeDB operators as bound SeaQuery expressions, refuses custom fragments, runs containment checks, and maps every row through `<E as Exposed>::Wire`.
- **Tenant, soft delete, and partial indexes**
  Path A and Path B emit `live_condition::<E>()` for SoftDeletable entities so a partial index `WHERE deleted_at IS NULL` stays usable. Both paths AND `SearchTenant` equality so `partition_by([OrgId])` can prune. Ability remains the authorization filter. A missing tenant fails closed. A Job supplies the tenant through `SearchTenant::job_tenant()`.
  Every filter, snippet, facet, sort, MLT, and vector column used by Path A or Path B is part of the ParadeDB index. Vector indexes partitioned by tenant set `paradedb.vector_allow_scalar_partition` at build time.
- **BM25 scores and row filters**
  ParadeDB BM25 statistics include every indexed row, including rows Ability or RLS hides. The default search page omits `score`. `ScopedSearch::with_score()` succeeds only when `E: TenantPrivateScores`. Path B still orders by `pdb.score()` internally so Top-K pushdown works. Hybrid RRF and linear-fusion scores stay off the tenant wire for the same reason. Distance on nearest-neighbor hits is a query-relative metric and may appear on the wire as `distance`. `SearchHit.score` skips serialization when it is `None`. GraphQL omits a null `score` field.
- **Snippet tags, HTML escape, and LIMIT**
  Allowlist HTML tags: `<b>`, `<mark>`, `<em>`, `<i>`. Escape every other `<`, `>`, and `&`. Snippet queries require `LIMIT`. Path B always applies `clamp_page_size` before snippet selection. Fuzzy highlighting stays rejected. A snippet column that fails `SearchableColumn::is_snippet_safe` fails the query. `pdb.snippet_positions` is allowed only on snippet-safe columns and returns byte offsets, never hidden text.
- **Wire search box and typed query AST**
  Default HTTP, GraphQL, MCP, and WebSocket search uses a bound token match across `SearchableText<E>` fields (`multi_match`). Values such as `shoes OR boots` stay a bound token match.
  Advanced callers send a typed `SearchAst` (`#[input]`): boolean AND/OR/NOT, match, phrase, term, term set, fuzzy, prefix, proximity, regex, range, exists, boost, and const score. The companion compiles the AST to bound ParadeDB builders. Field names must pass `SearchableText` or `SearchableFilter`. Regex patterns are capped at `MAX_REGEX_PATTERN_LEN`. Query strings are capped at `MAX_PARSE_QUERY_LEN`.
  `pdb.parse` stays off the default search box. An authorized `Manage` route may accept a parse string with `lenient = false`, field allowlisting, and the same length cap, then compile it through `sea-orm-paradedb::search::parse`. Tenant callers never receive parser syntax.
- **Aggregation allowlist and tenant-safe counts**
  `SearchableAgg<E>` lists indexed fields a caller may aggregate. Text and JSON aggregation fields use the `literal` or `literal normalized` tokenizer. Aggregations run under the same Ability, live-row, and tenant `WHERE` as the hits. Tenant aggregations always use `AggregateVisibility::Transaction`. `raw` and `threshold` visibility stay on operator diagnostics.
  Top-hits aggregations map each hit through `<E as Exposed>::Wire` and drop hidden columns. Metric aggregations on hidden numeric columns fail the allowlist.
- **Wire DTOs**
  Request DTOs are `#[input]`. GraphQL also derives `InputObject`. Response DTOs are `#[output]`. GraphQL also derives `SimpleObject` or a manual `OutputType`. Lexical `q` length is `1..=200`. `limit` uses `clamp_page_size`. Offset is `0..=1000`. Deeper pages use an opaque `search_after` cursor. Embedding length is `1..=16000` and must equal `SearchVector::dimensions()`.
- **HTTP, GraphQL, MCP, and WebSocket posture**
  HTTP routes use `#[authorize(Read, Entity)]` and bind `AuthnGuard` then `AuthzGuard`. GraphQL operations use `#[resolver]`, `#[operations]`, `#[query]`, and `#[authorize(Read, Entity)]`. MCP tools and WebSocket messages call the same service methods under the same guards and fail-closed rules. Extractor validation failures are `400`. `ServiceError::invalid` is `422`.
- **Jobs and queues**
  `ProductsSearchService` is the API. Queue processors and scheduled jobs call the same methods. A Job search requires `SearchTenant::job_tenant()`.
- **Health**
  Readiness stays on `pdb.version_info()`. Integrity scans stay on authorized operator routes.

## 6. Public API

```rust
pub trait SearchableColumn<E> {
    fn is_snippet_safe(self) -> bool;
}

pub trait SearchableText<E> {
    fn is_text_search_safe(self) -> bool;
}

pub trait SearchableFilter<E> {
    fn is_filter_safe(self) -> bool;
}

pub trait SearchableAgg<E> {
    fn is_agg_safe(field: &str) -> bool;
}

pub trait SearchableSort<E> {
    fn is_sort_safe(self) -> bool;
}

pub trait SearchableMltField<E> {
    fn is_mlt_safe(field: &str) -> bool;
}

/// Kept as an alias of SearchableAgg for terms facets.
pub trait SearchableFacet<E>: SearchableAgg<E> {}

pub trait SearchTenant<E: EntityTrait> {
    fn tenant_column() -> E::Column;
    fn tenant_id() -> Result<Value, SearchError>;
    fn job_tenant() -> Result<Value, SearchError>;
}

pub trait SearchVector<E: EntityTrait> {
    fn vector_column() -> E::Column;
    fn dimensions() -> usize;
    fn metric() -> VectorMetric;
    fn storage() -> VectorStorage; // PgVector | PdbVector | HalfVec | SparseVec | BitVec
}

pub trait SearchSynonyms<E: EntityTrait> {
    fn synonym_index() -> &'static str;
}

pub trait TenantPrivateScores<E: EntityTrait> {}

pub trait RepoParadeDbExt<E: EntityTrait + Exposed>: Sized {
    fn filter_tenant(self) -> Result<Self, SearchError>
    where
        E: SearchTenant<E>;
    fn filter_live(self) -> Self
    where
        E: SoftDeletable;
    async fn all_wire(self) -> Result<Vec<E::Wire>, ServiceError>;
    async fn page_wire(self) -> Result<SearchPage<E::Wire>, ServiceError>;
}

pub struct ScopedSearch<E: EntityTrait> { /* private fields */ }

impl<E> ScopedSearch<E>
where
    E: EntityTrait + Exposed + SearchTenant<E>,
{
    pub fn read() -> Self;
    pub fn query(self, ast: SearchAst<E>) -> Result<Self, SearchError>;
    pub fn match_any(self, col: E::Column, q: &str) -> Self;
    pub fn match_all(self, col: E::Column, q: &str) -> Self;
    pub fn multi_match(self, q: &str, opts: MultiMatchOptions) -> Result<Self, SearchError>
    where
        E::Column: SearchableText<E>;
    pub fn phrase(self, col: E::Column, q: &str) -> Result<Self, SearchError>;
    pub fn phrase_prefix(self, col: E::Column, q: &str) -> Result<Self, SearchError>;
    pub fn term(self, col: E::Column, value: impl Into<Value>) -> Result<Self, SearchError>;
    pub fn term_set(self, col: E::Column, values: impl IntoIterator<Item = Value>) -> Result<Self, SearchError>;
    pub fn fuzzy(self, col: E::Column, q: &str, distance: u8) -> Result<Self, SearchError>;
    pub fn prefix(self, col: E::Column, q: &str) -> Result<Self, SearchError>;
    pub fn autocomplete(self, col: E::Column, q: &str, opts: AutocompleteOptions) -> Result<Self, SearchError>;
    pub fn regex(self, col: E::Column, pattern: &str) -> Result<Self, SearchError>;
    pub fn proximity(self, col: E::Column, expr: ProximityExpr) -> Result<Self, SearchError>;
    pub fn range(self, col: E::Column, bound: BoundRange) -> Result<Self, SearchError>;
    pub fn exists(self, col: E::Column) -> Result<Self, SearchError>;
    pub fn json_path(self, col: E::Column, path: &str, q: &str) -> Result<Self, SearchError>;
    pub fn expand_synonyms(self, col: E::Column, q: &str) -> Result<Self, SearchError>
    where
        E: SearchSynonyms<E>;
    pub fn more_like_this_id(self, key: E::Column, id: impl Into<Value>, opts: MoreLikeThisOptions) -> Result<Self, SearchError>;
    pub fn more_like_this_doc(self, key: E::Column, doc: MoreLikeThisDoc<E>, opts: MoreLikeThisOptions) -> Result<Self, SearchError>;
    pub fn filter(self, condition: impl IntoCondition) -> Result<Self, SearchError>;
    pub fn with_snippet(self, col: E::Column, opts: SnippetOptions) -> Result<Self, SearchError>;
    pub fn with_snippets(self, col: E::Column, opts: SnippetsOptions) -> Result<Self, SearchError>;
    pub fn with_snippet_positions(self, col: E::Column, opts: SnippetPositionsOptions) -> Result<Self, SearchError>;
    pub fn with_agg(self, spec: AggRequest) -> Result<Self, SearchError>
    where
        E: SearchableAgg<E>;
    pub fn with_terms_facet(self, field: &str, size: u32) -> Result<Self, SearchError>;
    pub fn with_total_count(self) -> Self;
    pub fn nearest(self, vector: QueryVector) -> Result<Self, SearchError>
    where
        E: SearchVector<E>;
    pub fn distance_threshold(self, max_distance: f32) -> Result<Self, SearchError>;
    pub fn hybrid_rrf(lexical: Self, vector: Self) -> Result<Self, SearchError>;
    pub fn hybrid_linear(lexical: Self, vector: Self) -> Result<Self, SearchError>;
    pub fn hybrid_k(self, k: u32) -> Result<Self, SearchError>;
    pub fn hybrid_weights(self, text: f64, vector: f64) -> Result<Self, SearchError>;
    pub fn with_score(self) -> Result<Self, SearchError>
    where
        E: TenantPrivateScores<E>;
    pub fn order_by_score_desc(self) -> Self;
    pub fn order_by(self, col: E::Column, dir: SortDirection) -> Result<Self, SearchError>
    where
        E::Column: SearchableSort<E>;
    pub fn tiebreak(self, col: E::Column) -> Self;
    pub fn limit(self, n: u64) -> Self;
    pub fn offset(self, n: u64) -> Self;
    pub fn search_after(self, cursor: SearchCursor) -> Result<Self, SearchError>;
    pub async fn execute_wire(self) -> Result<SearchPage<E::Wire>, ServiceError>;
}

pub struct ScopedJoin<L, R> { /* private fields */ }

impl<L, R> ScopedJoin<L, R>
where
    L: EntityTrait + Exposed + SearchTenant<L>,
    R: EntityTrait + Exposed + SearchTenant<R>,
{
    pub fn inner(left: ScopedSearch<L>, right: ScopedSearch<R>, on: JoinKeys) -> Result<Self, SearchError>;
    pub async fn execute_wire(self) -> Result<JoinSearchPage<L::Wire, R::Wire>, ServiceError>;
}

pub struct ChunkedSearch<C, D> { /* chunk entity + document entity */ }
```

`SearchError` covers every allowlist miss, validation failure, mixed order, custom fragment, missing tenant, Job without `job_tenant`, score on a shared index, vector mismatch, snippet tag, aggregation payload, cursor, join, parse policy, regex cap, and RRF/linear config error. Allowlist and validation failures are `ServiceError::invalid`. Missing executor, containment refusal, and database failures stay opaque.

## 7. Query Surface

Path B compiles every query through `sea-orm-paradedb` bound builders.

| Query | Builder | Wire default |
| --- | --- | --- |
| Match any / all | `pdb_match_any` / `pdb_match_all` | yes, via `multi_match` |
| Multi-field match | `pdb_multi_match` over `SearchableText` | yes, default search box |
| Phrase / phrase prefix / slop | `phrase`, `phrase_prefix`, `slop` | typed AST |
| Term / term set | `pdb_term` / `pdb_term_set` | typed AST and category filters |
| Fuzzy / prefix | `fuzzy`, `prefix`, `AutocompleteOptions` | autocomplete route |
| Regex / regex phrase | `regex`, `regex_phrase` with length cap | typed AST |
| Proximity | `ProximityExpr` | typed AST |
| Range / range term | `BoundRange` | typed AST and numeric filters |
| Exists / all / empty | `exists`, `all`, `empty` | internal and typed AST |
| Boolean | `BooleanQuery` AND/OR/NOT | typed AST |
| Boost / const score | `boost`, `const_score` with core min/max | typed AST |
| JSON path / `json_dynamic` | allowlisted `metadata.color` style paths | typed AST |
| Array / term set | indexed text arrays | typed AST |
| Synonyms | `expand_synonym` against `SearchSynonyms` | opt-in on search |
| More like this by id | visibility-gated unique key | similar route |
| More like this by document | allowlisted `MoreLikeThisDoc` fields | `POST /similar-doc` |
| Constrained parse | `Manage` only, `lenient = false` | operator/admin search |

Default product search:

```rust
ScopedSearch::<entity::Entity>::read()
    .multi_match(&input.q, MultiMatchOptions::disjunction())?
    .with_snippet(entity::Column::Description, SnippetOptions::default().max_num_chars(140))?
    .with_snippet(entity::Column::Title, SnippetOptions::default().max_num_chars(80))?
    .with_total_count()
    .order_by_score_desc()
    .tiebreak(entity::Column::Id)
    .limit(limit)
    .execute_wire()
    .await
```

`SearchableText` for products is `Title` and `Description`. `internal_cost` and `embedding` stay off text search.

Autocomplete uses an edge-ngram alias on `title` (`title_autocomplete`) and `pdb_autocomplete`. The example index stores that alias.

Synonym search expands `q` through the tenant-visible synonym table. Synonym rows themselves are tenant-scoped. Operator routes create, list, and delete synonym rules.

## 8. Highlighting, Scores, Distances, and Pagination

`SearchHit<T>` becomes:

```rust
#[output]
pub struct SearchHit<T> {
    pub item: T,
    pub snippet: Option<String>,
    pub snippets: Vec<FieldSnippet>,
    pub snippet_positions: Vec<SnippetSpan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<f32>,
}

#[output]
pub struct FieldSnippet {
    pub field: String,
    pub text: String,
}

#[output]
pub struct SearchPage<T> {
    pub hits: Vec<SearchHit<T>>,
    pub aggregations: Vec<AggResult>,
    pub facets: Vec<FacetResult>, // terms aggregations, kept for 0.1 clients
    pub total_count: Option<u64>,
    pub has_more: bool,
    pub limit: u32,
    pub offset: u32,
    pub next_cursor: Option<String>,
}
```

- Multiple snippet columns are allowed. Each column must be snippet-safe. Each snippet is HTML-escaped independently.
- `with_snippets` returns several escaped fragments per field (`limit` 1..=5, `sort_by` score or position).
- `with_snippet_positions` returns `[start, end)` byte offsets for client-side highlighting of already-exposed text.
- Hybrid pages accept snippets and aggregations after the outer Ability / live-row / tenant re-filter.
- Nearest-neighbor pages fill `distance` from the indexed metric. Distance is query-relative and does not leak corpus BM25 statistics.
- `with_total_count` adds `pdb.agg('{"filter":"*"}') OVER ()` under transaction visibility and the same tenant `WHERE`.
- First pages may use `offset` `0..=1000`. `SearchPage.next_cursor` encodes the last hit's sort keys. Later pages send `search_after` and keep Top-K pushdown. Cursors are HMAC-signed with the NestRS application key, bound to tenant id, query fingerprint, and sort, and expire after 15 minutes.
- Field sort uses `SearchableSort` columns that are in the ParadeDB index. Score sort and distance sort stay mutually exclusive. Tiebreakers remain indexed columns, defaulting to the primary key. Composite primary keys emit every key column as a tiebreaker.

## 9. Aggregations

`with_agg` accepts a typed `AggRequest`. Every field must pass `SearchableAgg`. Size caps: terms `1..=50`, histogram buckets `1..=50`, top hits `1..=10`, percentiles at most 10 percents.

Supported aggregations, all mapped from `sea-orm-paradedb` facet decoders:

- terms
- range
- histogram
- date histogram
- filters
- avg, sum, min, max, count, value_count, stats
- percentiles
- cardinality
- top hits, with `Exposed::Wire` mapping and hidden-column stripping

`SearchQuery` accepts `aggs: Vec<AggRequest>` in addition to the 0.1.0 `facet` field. `facet=category` still produces a terms aggregation and fills both `facets` and `aggregations`.

Window aggregations use `pdb.agg(...) OVER ()`. Grouped combine aggregations use `pdb.combine_agg` only on operator diagnostics.

The example product index adds `price_cents`, `rating`, `created_at`, `tags text[]`, and `metadata jsonb` with `pdb.json_dynamic`. Aggregations cover `category` terms, `price_cents` histogram, `created_at` date histogram, `rating` stats, and `tags` terms.

## 10. Vector, Hybrid, Chunked Search, and Joins

**Nearest neighbors.** `nearest` accepts `QueryVector` matching `SearchVector::storage()`: `pgvector`, `pdb.vector`, `halfvec`, `sparsevec`, or `bitvec`. Empty, non-finite, and dimension-mismatched vectors fail validation. The query ANDs `pdb.all()` or another ParadeDB predicate, orders by distance ascending `NULLS LAST`, and applies Ability, live rows, tenant, extra filters, and `LIMIT` in the same block. `distance_threshold` is an outer filter after Top-K. Mixing `pdb.score()` into a vector `ORDER BY` stays rejected.

**Recall controls.** A request may set `vector_cluster_max_probe` in `1..=1000` and `vector_adaptive_probing`. Path B applies those GUCs with `SET LOCAL` on the ambient transaction. Defaults stay ParadeDB defaults.

**Hybrid.** `hybrid_rrf` remains the default fusion. `hybrid_linear` uses `E::pdb_linear()` with configurable normalization. Both branches share Ability, live rows, tenant, and extra filters. The fused outer query reapplies those filters. Default RRF `k` is 60. Default weights are `1.0` / `1.0`. Default branch limit is 100. Hybrid pages may include snippets, aggregations, and `total_count`. Tenant scores stay omitted.

**Chunked search.** `ChunkedSearch` ranks documents by nearest chunk (`document_id` distinct) using `sea-orm-paradedb::chunk`. Chunk rows and parent documents both enforce tenant, Ability, and live-row filters. The example adds `product_chunks` with multiple embeddings per product.

**Joins.** `ScopedJoin` supports inner, left, semi, and anti joins when both entities implement `SearchTenant` and both tables have ParadeDB indexes. Join keys, filters, and order columns must be indexed. Both sides AND Ability, live rows, and tenant equality. Join pages require `LIMIT`. The example joins `products` to `product_reviews` for "products matching this query that have a review matching that query".

**Vector storage in the example.** Products keep `vector(8)` pgvector embeddings. A second indexed field demonstrates `pdb.vector`. halfvec / sparsevec / bitvec are covered by companion unit tests and a live fixture table.

## 11. HTTP, GraphQL, MCP, and WebSockets

Shared DTOs drive every edge.

HTTP (`/products`):

- `GET /search` — lexical search, snippets, aggregations, cursor
- `POST /search` — typed `SearchAst` body
- `GET /autocomplete?q=`
- `GET /filter` — Path A
- `POST /nearest`
- `POST /hybrid` — `fusion = rrf | linear`
- `GET /{id}/similar`
- `POST /similar-doc`
- `POST /chunked-nearest`
- `POST /join-search`

GraphQL queries with the same names in camelCase: `productSearch`, `productSearchAst`, `productAutocomplete`, `productNearest`, `productHybrid`, `productSimilar`, `productSimilarDoc`, `productChunkedNearest`, `productJoinSearch`.

MCP tools, behind the `mcp` feature, expose the same operations as tools with the same DTOs and `#[authorize(Read, Entity)]`.

WebSocket messages, behind the `ws` feature, accept a search request and stream one `SearchPage` per request on the ambient unit of work. Each message re-resolves Ability and tenant.

All edges:

- require authentication
- authorize `Read` on the entity
- validate DTOs
- omit hidden columns
- omit tenant scores on a shared index
- return opaque errors

Operator HTTP stays under `/admin` with `Manage`.

## 12. Health, Operator, and Index Lifecycle

Readiness and startup keep `pdb.version_info()` and accept `0.28.4` / `0.28.5`. `/health/live` stays independent of ParadeDB.

Authorized operator helpers in `src/operator.rs`, all mapping to serializable DTOs and all requiring `Manage`:

- `verify_index_report`
- `verify_all_indexes_report`
- `list_indexes`
- `index_schema`
- `index_fields`
- `index_segments`
- `index_info`
- `vacuum_info`
- `merge_info`
- `vector_info` / `vector_config` / `vector_clusters`
- `index_created_at` / `index_created_by`
- `reindex_concurrently`
- `drop_invalid_paradedb_indexes`
- `rebuild_index_zero_downtime`
- synonym rule CRUD and `synonym_expansion` debug
- `tokenize_preview` for an allowlisted field

`pdb.indexes()` and metadata listings stay off readiness. Operator responses never include raw database error text.

The example app ships migrations for:

- `pg_search` and `vector`
- products table with price, rating, created_at, tags, metadata, embedding
- product_chunks and product_reviews
- tenant synonym table and synonym index
- partial, tenant-partitioned BM25 + vector index, including title edge-ngram alias, JSON dynamic rules, and `allow_scalar_partition`
- concurrent rebuild migration with `INVALID` leftover cleanup

Operator notes in README cover `VACUUM`, `REINDEX INDEX CONCURRENTLY`, concurrent rebuild leftovers, `vector_allow_scalar_partition`, synonym tokenizer matching, and Citus: when the application uses Citus, distribute on the tenant key first, then create the ParadeDB index, using `sea-orm-paradedb` Citus helpers.

## 13. Reference Example

`examples/products-search` is the complete NestRS 7.1.2 application for this crate.

Entity `Product`:

- exposed: `id`, `org_id`, `title`, `description`, `category`, `price_cents`, `rating`, `created_at`, `tags`
- hidden: `embedding`, `metadata` internal keys that are not allowlisted, `internal_cost`, `deleted_at`
- traits: `SearchableColumn`, `SearchableText`, `SearchableFilter`, `SearchableAgg`, `SearchableSort`, `SearchableMltField`, `SearchTenant`, `SearchVector`, `SearchSynonyms`

`ProductsSearchService` implements every method in sections 7–11. Seed data keeps two orgs, live and tombstoned rows, shared `running shoes` tokens, a `<script` snippet payload, footwear/apparel categories, prices, ratings, tags, JSON metadata, chunk embeddings, reviews, and synonym rules (`sneakers => running shoes`).

The example README documents every route, GraphQL query, MCP tool, and WebSocket message, plus local run commands against the already-running ParadeDB instance.

## 14. Testing and CI

Hermetic tests cover SQL generation, allowlists, sanitizers, DTO validation, cursor signing, GraphQL schema, MCP/WS adapters, and fail-closed executor/tenant behavior.

Live tests run on ParadeDB PostgreSQL 18 and cover:

- tenant isolation, Ability, and soft delete on every query mode
- Path A auto live-row and tenant predicates
- multi-field search, phrase, fuzzy, autocomplete, regex cap, proximity, JSON path, synonyms
- snippet escaping on title and description, multi-snippet, positions
- every aggregation kind, including numeric keys and top-hits wire mapping
- total count excluding the other tenant
- nearest distance, threshold, halfvec fixture, chunked nearest
- hybrid RRF and linear, with snippets and facets
- more-like-this id and document, including foreign-tenant empty pages
- join search isolation on both sides
- search-after cursor tamper, tenant mismatch, and expiry
- `with_score` failure on a shared index and success on `TenantPrivateScores`
- Job `system_unit` fail-closed and tenant success
- HTTP, GraphQL, MCP, and WebSocket parity
- `/health/ready` without error text
- operator routes require `Manage`
- `EXPLAIN` Top-K on lexical, nearest, hybrid branches, autocomplete, and join search
- statement timeout opacity
- constrained parse rejected for `Read` and accepted for `Manage`

CI:

- `cargo fmt --check` for the crate and the example
- `cargo clippy --all-targets --all-features -- -D warnings`
- `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --all-features`
- `cargo test --all-features` and `cargo test --doc --all-features`
- `cargo hack --feature-powerset --depth 2` including `mcp` and `ws`
- `cargo deny`
- MSRV 1.100
- lockfile registry-only check for core ParadeDB crates
- ambient-seam compile check on NestRS 7.1.2
- live ParadeDB tests
- `cargo publish --dry-run --locked` on pull requests
- nightly live tests on the pinned image digest, Rust 1.100 and stable

Local live tests use the dedicated test database from the workspace environment rules. Application data stays in the app database.

## 15. Documentation

README covers install, TLS, MSRV, NestRS 7.1.2 pins, security model, Path A/B, typed AST, aggregations, vector/hybrid/chunked/join search, cursors, MCP/WS, health, operator console, example app, `VACUUM` / `REINDEX` / concurrent rebuild / scalar partition / synonyms / Citus, and local sibling-core development.

Crate rustdocs cover every public trait, builder method, DTO, and feature flag. `CHANGELOG.md` records 0.2.0 as the complete companion, including behavior changes from 0.1.0.

## 16. Publishing

This companion publishes one crate: `nest-rs-paradedb`.

- If 0.1.0 is not yet on crates.io, publish 0.1.0 first only when needed to reserve the name, then publish 0.2.0 from this plan. If 0.1.0 is already published, 0.2.0 is the next release.
- Depend on published `sea-orm-paradedb = "=0.3.0"`.
- Conventional commits: `feat`, `fix`, `docs`, `chore`, `refactor`. Breaking changes use `feat!:` or a `BREAKING CHANGE:` footer.
- Git tag: `nest-rs-paradedb-v{{ version }}`.
- `release-plz.toml` keeps `semver_check_features` for `[]`, `["default"]`, and `["http", "graphql", "health", "mcp", "ws"]`.
- After the crate name exists on crates.io, enable trusted publishing. Keep `CARGO_REGISTRY_TOKEN` out of the workflow once trusted publishing is on.
- Confirm docs.rs builds with all features.

## 17. Done Criteria

The phase is complete only when all of the following are true:

- NestRS dependencies are lockstep `=7.1.2`, core ParadeDB crates are crates.io `0.3`, and health requires `pg_search` `>= 0.28.4`.
- Path A wire helpers apply tenant and live-row predicates without caller repetition.
- Path B supports the full query, highlight, aggregation, vector, hybrid, chunked, join, synonym, and pagination surfaces in this plan.
- HTTP, GraphQL, MCP, and WebSocket edges share DTOs, guards, and `ProductsSearchService`.
- Operator console covers verification, metadata, maintenance, and synonyms, all behind `Manage`.
- Example app, seed data, migrations, tests, CI, README, rustdocs, and CHANGELOG match this plan.
- Live tests pass on ParadeDB PostgreSQL 18.
- `cargo publish --dry-run --locked` succeeds.
- No remaining companion feature, improvement, or deferred 0.1.0 boundary item is left unimplemented.

## Verified Sources

- [NestRS Framework](https://github.com/YV17labs/NestRS)
- [nest-rs 7.1.2](https://docs.rs/nest-rs/7.1.2/nest_rs/)
- [nest-rs-seaorm 7.1.2](https://docs.rs/nest-rs-seaorm/7.1.2/nest_rs_seaorm/)
- [nest-rs-authz 7.1.2](https://docs.rs/nest-rs-authz/7.1.2/nest_rs_authz/)
- [ParadeDB Reference](https://www.paradedb.com/docs/reference/overview)
- [ParadeDB Full-Text](https://www.paradedb.com/docs/reference/full-text/overview)
- [ParadeDB Aggregates](https://www.paradedb.com/docs/reference/aggregates/overview)
- [ParadeDB Vectors](https://www.paradedb.com/docs/reference/vector/querying)
- [ParadeDB Hybrid RRF](https://www.paradedb.com/docs/reference/hybrid/rrf)
- [ParadeDB Joins](https://www.paradedb.com/docs/reference/joins/overview)
- [ParadeDB SQL Functions](https://www.paradedb.com/docs/reference/sql-functions)
- [ParadeDB Highlighting](https://www.paradedb.com/docs/reference/full-text/highlight)
- [ParadeDB More Like This](https://www.paradedb.com/docs/reference/full-text/more-like-this)
- [ParadeDB Synonyms](https://www.paradedb.com/docs/reference/full-text/synonyms/getting-started)
- [ParadeDB JSON](https://www.paradedb.com/docs/reference/indexing/field-types/json)
- [ParadeDB Chunked Search](https://www.paradedb.com/docs/reference/vector/chunked-search)
- [release-plz GitHub quickstart](https://release-plz.dev/docs/github/quickstart)
