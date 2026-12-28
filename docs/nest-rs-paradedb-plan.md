# nest-rs-paradedb: Architecture & Implementation Plan

Best-practice blueprint for the NestRS 7.0.16 companion crate. This crate lives in its own repository and depends on the published crates.io packages `sea-orm-paradedb` and `sea-query-paradedb`. Start this work after `sea-orm-paradedb` 0.2.0 is on crates.io. Score and snippet helpers already ship in `sea-orm-paradedb` 0.1.0. Path B of this companion needs facets, vector distances, hybrid RRF, and `more_like_this` from the published core crates.

**Depends on:** [`sea-orm-paradedb-plan.md`](sea-orm-paradedb-plan.md)

**Prerequisite:** `sea-orm-paradedb` 0.2.0, `sea-query-paradedb` 0.2.0, and `sea-orm-paradedb-macros` 0.2.0 are on crates.io. This companion does not start against a path or git dependency in CI.

**Sources:**

- https://github.com/YV17labs/NestRS
- https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/
- https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/struct.Repo.html
- https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/struct.RepoSelect.html
- https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/fn.scope_for.html
- https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/fn.live_condition.html
- https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/trait.Exposed.html
- https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/trait.SoftDeletable.html
- https://docs.rs/nest-rs-seaorm/7.0.16/src/nest_rs_seaorm/lib.rs.html
- https://docs.rs/nest-rs-authz/7.0.16/nest_rs_authz/
- https://docs.rs/nest-rs-authz/7.0.16/src/nest_rs_authz/contained.rs.html
- https://docs.rs/nest-rs-graphql/7.0.16/nest_rs_graphql/
- https://docs.rs/nest-rs-graphql/7.0.16/nest_rs_graphql/attr.operations.html
- https://docs.rs/nest-rs-testing/7.0.16/nest_rs_testing/
- https://docs.rs/nest-rs-http/7.0.16/nest_rs_http/attr.routes.html
- https://docs.rs/nest-rs-health/7.0.16/nest_rs_health/
- https://nestrs.dev/http/extractors/
- https://nestrs.dev/graphql/
- https://nestrs.dev/graphql/queries-mutations/
- https://nestrs.dev/graphql/services-and-context/
- https://nestrs.dev/security/authorization/endpoint-guards/
- https://nestrs.dev/health/
- https://nestrs.dev/database/health/
- https://nestrs.dev/upgrading/
- https://crates.io/crates/nest-rs/7.0.16
- https://crates.io/crates/sea-orm
- https://www.paradedb.com/docs/reference/full-text/score
- https://www.paradedb.com/docs/reference/full-text/highlight
- https://www.paradedb.com/docs/reference/full-text/query-parser
- https://www.paradedb.com/docs/reference/full-text/more-like-this
- https://www.paradedb.com/docs/reference/vector/querying
- https://www.paradedb.com/docs/reference/hybrid/rrf
- https://www.paradedb.com/docs/reference/aggregates/overview
- https://www.paradedb.com/docs/reference/aggregates/facets
- https://www.paradedb.com/docs/reference/aggregates/bucket/terms
- https://www.paradedb.com/docs/reference/filtering-and-sorting/top-k
- https://www.paradedb.com/docs/reference/indexing/partition-by
- https://www.paradedb.com/docs/reference/indexing/indexing-partial
- https://release-plz.dev/docs/github/quickstart

## Table of Contents

- [1. Why a Separate Repository](#1-why-a-separate-repository)
- [2. Version, TLS, and MSRV Alignment](#2-version-tls-and-msrv-alignment)
- [3. Crate Layout](#3-crate-layout)
- [4. NestRS 7.0.16 Seams](#4-nestrs-7016-seams)
- [5. Security Model](#5-security-model)
- [6. Public API](#6-public-api)
- [7. Reference Examples](#7-reference-examples)
- [8. Testing and CI](#8-testing-and-ci)
- [9. Phased Roadmap](#9-phased-roadmap)
- [10. Publishing with release-plz](#10-publishing-with-release-plz)
- [11. Core-Crate Boundary](#11-core-crate-boundary)

## 1. Why a Separate Repository

`sea-orm-paradedb` is the published ORM crate. NestRS users need a companion that understands `Repo`, `Exposed::Wire`, `#[authorize]`, GraphQL resolvers, health probes, and the ambient unit of work. Those concerns stay in this companion so a normal SeaORM app keeps its own MSRV, TLS choice, and dependency tree.

- **Repo:** `nest-rs-paradedb`
- **Crate:** `nest-rs-paradedb` on crates.io
- **Depends on:** `sea-orm-paradedb = "0.2"` from crates.io
- **SQL builders:** lexical operators, snippets, score, facets, vector, hybrid RRF, and `more_like_this` come from `sea-orm-paradedb`

Local development may use a `[patch.crates-io]` path to a sibling checkout. The published manifest uses crates.io versions only. CI fails if the lockfile resolves a git or path dependency for `sea-orm-paradedb` or `sea-query-paradedb`.

`sea-orm-paradedb` 0.1.0 already exposes score, snippets, and `more_like_this`. This companion still waits for 0.2.0 because `ScopedSearch` Path B needs window facets, vector `nearest`, and hybrid RRF from that release.

## 2. Version, TLS, and MSRV Alignment

- **NestRS:** 7.0.16, lockstep `=7.0.16`. `__private` seams may change in any NestRS release. Recheck `current_executor`, `contained_text`, and `contained_value` on every NestRS bump, then move the pin.
- **SeaORM:** NestRS 7.0.16 pins `sea-orm = "=2.0"` (`>=2.0.0, <2.1.0`). `sea-orm-paradedb` uses `2.0`, so Cargo unifies them.
- **ParadeDB:** PostgreSQL 18 image `paradedb/paradedb:0.28.3-pg18`, matching NestRS suites. Floor `pg_search` 0.28.1. Target 0.28.3.
- **MSRV:** Rust **1.100**. Edition 2024. NestRS 7.0.16 itself requires 1.100.
- **TLS:** `sea-orm` `runtime-tokio` plus sqlx `tls-rustls-aws-lc-rs`. NestRS `deny.toml` bans `ring`.
- **License:** MIT
- **async-graphql:** NestRS 7.0.16 pins `=7.2`. GraphQL derives use `nest_rs_graphql::async_graphql`. The companion crate depends on `async-graphql = "=7.2"` only because `#[derive(InputObject)]` and `#[derive(SimpleObject)]` expand against the local prelude.

```toml
[package]
name = "nest-rs-paradedb"
version = "0.1.0"
edition = "2024"
rust-version = "1.100"
license = "MIT"
description = "NestRS 7.0 ParadeDB search on the ambient SeaORM unit of work"
repository = "https://github.com/YOUR_ORG/nest-rs-paradedb"
documentation = "https://docs.rs/nest-rs-paradedb"
readme = "README.md"
keywords = ["nestrs", "paradedb", "seaorm", "search", "postgres"]
categories = ["database"]
publish = true

[package.metadata.docs.rs]
all-features = true
rustdoc-args = ["--cfg", "docsrs"]

[dependencies]
sea-orm-paradedb = { version = "0.2", default-features = false, features = [
  "migration",
  "runtime",
  "vector",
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
nest-rs-core = "=7.0.16"
nest-rs-seaorm = { version = "=7.0.16", features = ["http"] }
nest-rs-authz = "=7.0.16"
nest-rs-http = { version = "=7.0.16", optional = true }
nest-rs-graphql = { version = "=7.0.16", optional = true }
nest-rs-health = { version = "=7.0.16", optional = true }
async-graphql = { version = "=7.2", optional = true, default-features = false }
anyhow = { version = "1", optional = true }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
uuid = { version = "1", features = ["serde", "v7"] }

[dev-dependencies]
nest-rs-testing = { version = "=7.0.16", features = [
  "http",
  "orm",
  "authn",
  "authz",
  "database",
  "graphql",
] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }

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
```

`#[input]` and `#[output]` already derive validator, serde, and schemars through NestRS. The companion crate does not declare those crates unless a non-DTO type needs them.

Application examples depend on the `nest-rs` umbrella with `seaorm`, `http`, `authn`, `authz`, `health`, and, when GraphQL is on, `graphql`. Decorator expansions root at `nest_rs::…`. The companion crate itself depends on `nest-rs-core`, `nest-rs-seaorm`, `nest-rs-http`, and siblings. GraphQL ships in 0.1.0 behind the `graphql` feature. Health ships behind the `health` feature. The example app enables `http`, `graphql`, and `health`.

## 3. Crate Layout

```text
nest-rs-paradedb/
├── Cargo.toml
├── rust-toolchain.toml          # channel = "1.100"
├── LICENSE
├── README.md
├── CHANGELOG.md
├── release-plz.toml
├── deny.toml                    # ban sqlx ring
├── .github/workflows/
│   ├── ci.yml
│   ├── nightly.yml
│   └── release-plz.yml
├── src/
│   ├── lib.rs                   # public re-exports
│   ├── ambient.rs               # current_executor + contained_text(&Expr) + contained_value
│   ├── tenant.rs                # SearchTenant, SearchVector, TenantPrivateScores
│   ├── scoped.rs                # Path B builder and execute_wire
│   ├── path_a.rs                # RepoSelect Wire helper
│   ├── dto.rs                   # SearchQuery, NearestQuery, HybridQuery, SimilarQuery, pages
│   ├── facets.rs                # pdb.agg JSON -> FacetResult
│   ├── snippet.rs               # HTML escape + allowlisted tags
│   ├── error.rs                 # SearchError -> ServiceError
│   ├── graphql.rs               # GraphQL derives behind the graphql feature
│   └── health.rs                # #[indicators] readiness on the injected pool
├── examples/products-search/    # runnable NestRS app
│   ├── Cargo.toml
│   ├── src/
│   │   ├── main.rs
│   │   ├── module.rs
│   │   ├── authn.rs
│   │   ├── authz/
│   │   ├── products/
│   │   ├── health.rs
│   │   └── migration/
│   └── tests/
└── tests/
    └── nest-rs-testing suite on paradedb/paradedb:0.28.3-pg18
```

`rust-toolchain.toml`:

```toml
[toolchain]
channel = "1.100"
components = ["rustfmt", "clippy"]
```

`deny.toml` bans `ring` and any crate that pulls sqlx off `tls-rustls-aws-lc-rs`.

## 4. NestRS 7.0.16 Seams

These are the public and crate-private surfaces this companion actually compiles against.

| Need | NestRS 7.0.16 surface | Visibility |
| --- | --- | --- |
| Lexical filter | `Repo::<E>::scoped(Action::Read).filter(...)` | public |
| Ability + soft delete | `scope_for::<E>(Action::Read)` | public |
| Soft-delete predicate outside Repo | `live_condition::<E>()` when `E: SoftDeletable` | public |
| Wire mapping | `<E as Exposed>::Wire` (`From<&Model>`) | public |
| Page size | `clamp_page_size` (`1..=100`) | public |
| Ambient ability | `nest_rs_authz::current_ability()` | public |
| Path B connection | `nest_rs_seaorm::__private::current_executor()` → `Option<SeaOrmExecutor>` | `__private`, pin `=7.0.16` |
| Contained predicate | `nest_rs_authz::__private::contained_text(&Expr)` | `__private`, pin `=7.0.16` |
| Contained bind value | `nest_rs_authz::__private::contained_value(&Value)` | `__private`, pin `=7.0.16` |
| Readiness pool | injected `DatabaseConnection` | public, same pattern as the `seaorm` health indicator |
| Statement timeout | NestRS pool `DEFAULT_STATEMENT_TIMEOUT` (15s) | inherited; Path B does not open a second timeout |

`Repo::conn()` is `pub(crate)` in NestRS 7.0.16. Application services and this companion read the unit-of-work handle through `__private::current_executor()`. `SeaOrmExecutor` implements `ConnectionTrait`. Isolate that call in `src/ambient.rs`. Recheck the seam on every NestRS bump. Fail closed when no executor is installed.

`contained_text` takes a SeaQuery `Expr`, renders that expression with placeholders, and checks that the fragment stays inside one pair of parentheses. It does not take rendered `SELECT` text. Path B runs `contained_text` on every ParadeDB predicate, extra filter, tenant predicate, and live-row predicate **before** the statement is built. Path B also runs `contained_value` on every bound value. Path A inherits the same rule from `RepoSelect::filter`. Custom SQL fragments fail before render.

A Job / `system_unit` executor is the only NestRS path that `scope_for` leaves unscoped. Path B treats a missing ability (`current_ability()` is `None`) as a Job and fails closed unless `SearchTenant::job_tenant()` returns a tenant. Every other missing-ability path denies all rows.

Health probes run against the assembled container, outside a request unit of work. NestRS's own `seaorm` indicator pings the injected `DatabaseConnection` on readiness and startup. ParadeDB readiness follows that pattern and calls `pdb.version_info()` on the pool. `pdb.indexes()` needs `pg_stat_scan_tables`, so it stays off the readiness path. Probe bodies never include error text. NestRS maps a failed indicator to `"check failed"`. Each indicator has a 750 ms ceiling inside a 900 ms probe deadline, so `version_info` stays the only ParadeDB readiness query.

Search statements inherit the NestRS pool statement timeout. A cancelled search maps to `ServiceError` and answers opaquely on every edge.

`RepoSelect::all` returns `Result<Vec<E::Model>, RepoError>`. `RepoParadeDbExt::all_wire` converts `RepoError` into `ServiceError` and then maps each model through `<E as Exposed>::Wire`.

## 5. Security Model

> **WARNING: Never leak hidden or masked columns via `pdb.snippet`**
>
> NestRS `#[expose]` seals `Exposed::Wire` and keeps raw `Model` off HTTP and GraphQL. `pdb.snippet(col)` on a hidden or Ability-withheld column would return highlighted text from that column. `nest-rs-paradedb` requires a `SearchableColumn<E>` allowlist before snippet selection, HTML-escapes snippet text, and maps every row through `<E as Exposed>::Wire`.

- **Two query paths on the NestRS unit of work**  
  `RepoSelect<E>` implements none of SeaORM's builder traits. Order keys are entity columns; expressions such as `pdb.score()` stay on Path B. NestRS validates every `.filter(...)` so raw fragments close every parenthesis, string, and identifier they open and contain no comments. ParadeDB operators bind through SeaQuery expressions so Path A stays inside that check.  
  **Path A:** lexical filters compose on `Repo::<E>::scoped(Action::Read).filter(...)`. Path A also ANDs the tenant equality from `SearchTenant<E>` so `partition_by([OrgId])` can prune even when Ability is broader than one tenant. Soft-deletable Path A queries also repeat `live_condition::<E>()` so a partial index stays usable. `.all()` returns `Vec<E::Model>`. `RepoParadeDbExt::all_wire` maps each row with `<E as Exposed>::Wire::from`.  
  **Path B:** scored, snippet, facet, vector, hybrid, and more-like-this queries use `ScopedSearch::<E>::read()`. That executor runs on the ambient unit-of-work handle from `__private::current_executor()`, always ANDs `scope_for::<E>(Action::Read)`, always ANDs `live_condition::<E>()` when `E: SoftDeletable`, always ANDs the tenant partition filter from `SearchTenant<E>`, builds ParadeDB operators as bound SeaQuery expressions, refuses custom fragments, runs `contained_text` on every predicate `Expr`, runs `contained_value` on every bind, and maps every row through `<E as Exposed>::Wire`.
- **Tenant, soft delete, and partial indexes**  
  `scope_for::<E>(Action::Read)` returns the caller's Ability condition and, for SoftDeletable entities, the tombstone hide. A partial ParadeDB index `WHERE deleted_at IS NULL` is used only when the query repeats that predicate. Path A and Path B both emit `live_condition::<E>()` for SoftDeletable entities. Entities without `soft_delete` emit no `deleted_at` predicate.  
  `partition_by([OrgId])` prunes other tenants when queries filter to one org. Path A and Path B therefore also AND the equality from `SearchTenant<E>`. Ability remains the authorization filter. The tenant equality is the partition-pruning filter and a second fail-closed check. `SearchTenant::tenant_id()` reads the authenticated caller. A missing tenant fails closed. A Job supplies the tenant through `SearchTenant::job_tenant()`.  
  Every filter column used in Path A or Path B (`org_id`, `category`, `id`, snippet columns, vector column) is part of the ParadeDB index. If the same index also stores a vector field, tenant partitioning needs `paradedb.vector_allow_scalar_partition` at build time. Partitioned indexes restore optimal boundaries with `REINDEX` after heavy writes. Vector queries keep recall when they filter to one tenant.
- **BM25 scores and row filters**  
  ParadeDB BM25 statistics include every indexed row, including rows Ability or RLS hides. Returning scores to a tenant-restricted caller can leak corpus information. Tenant-private scores need a per-tenant table and index, or the API omits scores. The default NestRS search page omits `score`. `ScopedSearch::with_score()` succeeds only when `E: TenantPrivateScores`. Dead rows stay in BM25 statistics until `VACUUM`. Path B still orders by `pdb.score()` internally so Top-K pushdown works. Hybrid RRF scores stay off the tenant wire for the same reason. `SearchHit.score` skips serialization when it is `None`, so the tenant JSON has no `score` key.
- **Snippet tags, HTML escape, and LIMIT**  
  Allowlist HTML tags on the wire path: `<b>`, `<mark>`, `<em>`, `<i>`. `with_snippet` rejects a `SnippetOptions` whose `start_tag` or `end_tag` is outside that allowlist. Escape every other `<`, `>`, and `&` in the snippet body. Snippet queries require `LIMIT`. Path B always applies `clamp_page_size` before snippet selection. Fuzzy highlighting stays rejected by `sea-orm-paradedb`. A snippet column that fails `SearchableColumn::is_snippet_safe` fails the query.
- **Wire search box**  
  `SearchQuery.q` is a bound token match through `match_any`. The HTTP and GraphQL wire path never exposes `pdb.parse`. Tantivy parser syntax stays an internal operator API. `q` values such as `shoes OR boots` stay a bound token match.
- **Facet allowlist and tenant-safe counts**  
  `SearchableFacet<E>` lists the indexed fields a caller may request. Facet fields that are text or JSON use the `literal` or `literal normalized` tokenizer. `SearchQuery.facet` is optional. When present, Path B calls `with_terms_facet` with that field after the allowlist check. Unknown fields fail validation. Window `pdb.agg` JSON maps into `FacetResult`. Facet windows run under the same Ability, live-row, and tenant `WHERE` as the hits, so bucket counts cannot include another tenant. Terms `key` may be a string or a number; the mapper stringifies both. `sum_other_doc_count` is returned on `FacetResult`. Extra JSON keys such as `doc_count_error_upper_bound` stay internal.
- **Wire DTOs**  
  `SearchQuery`, `NearestQuery`, `HybridQuery`, and `SimilarQuery` are `#[input]`. GraphQL also derives `InputObject` on those same inputs. `SearchHit<T>`, `SearchPage<T>`, `FacetBucket`, `FacetResult`, and `VerifyIndexReport` are `#[output]`. GraphQL also derives `SimpleObject` on those outputs. NestRS holds every extracted `Query<T>`, `Json<T>`, and GraphQL argument to the validator rules of `T` after the guards and before the handler. Lexical `q` has a length cap of 1..=200. `limit` uses NestRS `clamp_page_size` (`1..=100`). `offset` is `0..=1000`. Embedding length is `1..=16000` at the DTO (`MAX_VECTOR_DIMENSIONS`) and must equal `SearchVector::dimensions()` at the service. Search uses offset because BM25 order is not NestRS keyset `first`/`after`. Deep pages stay capped. `SearchPage.has_more` is true when the executor fetched one extra hit. Lexical search is `GET` with `Query<SearchQuery>`. Nearest and hybrid take `POST` JSON bodies because a query vector does not belong in a query string. Similar is `GET /products/{id}/similar`.
- **HTTP and GraphQL posture**  
  HTTP routes use `#[authorize(Read, Entity)]` and bind `AuthnGuard` then `AuthzGuard`. GraphQL operations use `#[resolver]`, `#[operations]`, `#[query]`, and `#[authorize(Read, Entity)]`. GraphQL resolvers bind `AuthzGuard` only. `AuthnGuard` on a resolver is a compile error; `/graphql` authenticates through `AuthzGraphqlModule`. The handler returns `Json<SearchPage<Product>>`. GraphQL returns `SearchPage<Product>`. `ServiceError` implements `ToProblem` and maps to HTTP problems and GraphQL `extensions.code`. Extractor validation failures are `400`. `ServiceError::invalid` is `422`.
- **Jobs, MCP, and WebSockets**  
  `ProductsSearchService` is the API. HTTP and GraphQL are the 0.1.0 edges. MCP tools, WebSocket messages, and queue processors call the same service methods under the same fail-closed rules. A Job search requires `SearchTenant::job_tenant()`.
- **Health**  
  Readiness is an `#[indicators]` method tagged `#[readiness]` on an `#[injectable]` provider. The check runs `pdb.version_info()` on the injected pool and returns `anyhow::Result<()>`. Integrity scans stay on an operator route. Probe bodies never include error text. NestRS maps a failed indicator to `"check failed"`.

## 6. Public API

```rust
pub trait SearchableColumn<E> {
    fn is_snippet_safe(self) -> bool;
}

pub trait SearchableFacet<E> {
    fn is_facet_safe(field: &str) -> bool;
}

pub trait SearchTenant<E: EntityTrait> {
    fn tenant_column() -> E::Column;
    fn tenant_id() -> Result<Value, SearchError>;
    fn job_tenant() -> Result<Value, SearchError>;
}

pub trait SearchVector<E: EntityTrait> {
    fn vector_column() -> E::Column;
    fn dimensions() -> usize;
    fn metric() -> VectorMetric;
}

pub trait TenantPrivateScores<E: EntityTrait> {}

pub trait RepoParadeDbExt<E: EntityTrait + Exposed>: Sized {
    async fn all_wire(self) -> Result<Vec<E::Wire>, ServiceError>;
}

pub struct ScopedSearch<E: EntityTrait> { /* private fields */ }

impl<E> ScopedSearch<E>
where
    E: EntityTrait + Exposed + SearchTenant<E>,
{
    pub fn read() -> Self { /* ... */ }
    pub fn match_any(self, col: E::Column, q: &str) -> Self { /* ... */ }
    pub fn match_all(self, col: E::Column, q: &str) -> Self { /* ... */ }
    pub fn more_like_this_id(
        self,
        key: E::Column,
        id: impl Into<Value>,
    ) -> Result<Self, SearchError> { /* ... */ }
    pub fn filter(self, condition: impl IntoCondition) -> Result<Self, SearchError> { /* ... */ }
    pub fn with_snippet(
        self,
        col: E::Column,
        opts: SnippetOptions,
    ) -> Result<Self, SearchError>
    where
        E::Column: SearchableColumn<E>,
    { /* ... */ }
    pub fn with_terms_facet(self, field: &str, size: u32) -> Result<Self, SearchError>
    where
        E: SearchableFacet<E>,
    { /* ... */ }
    pub fn nearest(self, vector: Vec<f32>) -> Result<Self, SearchError>
    where
        E: SearchVector<E>,
    { /* ... */ }
    pub fn hybrid(lexical: Self, vector: Self) -> Result<Self, SearchError> { /* ... */ }
    pub fn hybrid_k(self, k: u32) -> Result<Self, SearchError> { /* ... */ }
    pub fn hybrid_weights(self, text: f64, vector: f64) -> Result<Self, SearchError> { /* ... */ }
    pub fn with_score(self) -> Result<Self, SearchError>
    where
        E: TenantPrivateScores<E>,
    { /* ... */ }
    pub fn order_by_score_desc(self) -> Self { /* ... */ }
    pub fn tiebreak(self, col: E::Column) -> Self { /* ... */ }
    pub fn limit(self, n: u64) -> Self { /* ... */ }
    pub fn offset(self, n: u64) -> Self { /* ... */ }
    pub async fn execute_wire(self) -> Result<SearchPage<E::Wire>, ServiceError> { /* ... */ }
}
```

`SearchError` covers a missing snippet allowlist, a missing facet allowlist, a snippet query with no `LIMIT`, a mixed score/vector order, a custom SQL fragment, a missing tenant, a Job with no `job_tenant`, `with_score` on a shared index, an empty query vector, a vector dimension mismatch, a snippet tag outside the allowlist, and an RRF `k` or weight that fails validation. `SearchError` converts into `ServiceError`. Allowlist and validation failures are `ServiceError::invalid`. Missing executor, containment refusal, and database failures stay opaque.

Path B still orders by `pdb.score()` internally so Top-K pushdown works. The wire DTO omits the score field unless `with_score` succeeded. `nearest` orders by distance first, ascending, `NULLS LAST`, plus an indexed tiebreaker. Vector `nearest` ANDs `E::pdb_search(all())` or another ParadeDB predicate so the scan stays on the index. Ability, live-row, tenant, and extra filters sit in the same `WHERE` as `ORDER BY ... LIMIT`. Mixing `pdb.score()` into a vector `ORDER BY` stays rejected by `sea-orm-paradedb`. Distance thresholds stay in an outer filter after Top-K. Path B builds vector order with `pdb_order_by_distance` / `pdb_order_by_distance_with_tiebreaks`.

`hybrid` is an associated constructor: the lexical branch is a BM25 Top-K query and the vector branch is a cosine/L2/IP Top-K query. Both branches share eligibility filters, including Ability, live rows, tenant partition, and extra filters. The vector branch ANDs `pdb.all()`. Default RRF `k` is 60. Default branch weights are `1.0` and `1.0`. Default branch limit is 100. Path B builds the fused query with `E::pdb_rrf()`, `shared_filter` for Ability / live rows / tenant, `RrfBranch::bm25()`, and `RrfBranch::cosine` (or L2 / inner product). The fused outer query reapplies Ability, live rows, and the tenant filter on the joined table. The fused page maps `Exposed::Wire` and omits tenant scores. `execute_rrf` runs the builder on the ambient executor.

`with_terms_facet` rejects fields that fail `SearchableFacet`. Facet `size` is `1..=50`. `execute_wire` maps the window JSON:

```json
{"buckets":[{"key":"footwear","doc_count":12},{"key":4,"doc_count":3}],"sum_other_doc_count":1}
```

into `FacetResult { field, buckets: [{ value: "footwear", count: 12 }, { value: "4", count: 3 }], sum_other_doc_count: 1 }`. Nested `pdb.agg` objects stay internal.

Top-K pagination: Path B asks the index for `LIMIT offset + page_size + 1`, then skips `offset` rows and sets `has_more` from the extra hit. Live tests assert `EXPLAIN` `TopKScanExecState` for lexical, vector, and both hybrid branches, using `diagnostics::explain` and `ExplainPlan::assert_top_k_pushdown`.

`more_like_this_id` uses the unique key column. The reference row must itself pass Ability, live-row, and tenant filters. A hidden or foreign-tenant id returns an empty page.

## 7. Reference Examples

Application examples use the `nest-rs` umbrella. `Product` is `<entity::Entity as Exposed>::Wire`. The entity uses `#[expose(name = "Product", service = ProductsSearchService, graphql, soft_delete)]`.

### Ambient Executor Seam

```rust
use nest_rs_authz::__private::{contained_text, contained_value};
use nest_rs_seaorm::sea_orm::sea_query::{Expr, Value};
use nest_rs_seaorm::sea_orm::ConnectionTrait;
use nest_rs_seaorm::ServiceError;

pub(crate) fn ambient_executor() -> Result<impl ConnectionTrait, ServiceError> {
    nest_rs_seaorm::__private::current_executor()
        .ok_or_else(|| ServiceError::internal("no ambient database executor"))
}

pub(crate) fn assert_contained_expr(expr: &Expr) -> Result<(), ServiceError> {
    contained_text(expr)
        .map_err(|_| ServiceError::internal("search predicate failed containment"))
}

pub(crate) fn assert_contained_value(value: &Value) -> Result<(), ServiceError> {
    contained_value(value)
        .map_err(|_| ServiceError::internal("search value failed containment"))
}
```

Keep these helpers in `src/ambient.rs`. Path B and any custom SQL run on the returned handle. Path B runs `assert_contained_expr` on every predicate and `assert_contained_value` on every bind before render. Custom fragments fail before render.

### Entity, Claims, Ability, and Tenant

```rust
use nest_rs_seaorm::expose;
use sea_orm::entity::prelude::*;

#[expose(name = "Product", service = super::search_service::ProductsSearchService, graphql, soft_delete)]
#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "products")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    #[expose]
    pub id: Uuid,
    #[expose]
    pub org_id: Uuid,
    #[expose]
    pub title: String,
    #[expose]
    pub description: String,
    #[expose]
    pub category: String,
    #[sea_orm(column_type = "Vector(Some(8))")]
    pub embedding: PgVector,
    pub internal_cost: i32,
    pub deleted_at: Option<DateTimeWithTimeZone>,
}
```

`embedding`, `internal_cost`, and `deleted_at` stay off the wire because they have no `#[expose]`. The embedding column is SeaORM `PgVector` (`vector(8)`), which requires the `postgres-vector` feature.

```rust
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub org_id: Uuid,
}

impl nest_rs_core::AmbientValue for Claims {}

pub fn current_org_id() -> Option<Uuid> {
    nest_rs_core::ambient::<Claims>().map(|claims| claims.org_id)
}
```

```rust
use nest_rs_authz::{AbilityBuilder, AbilityFactory, Action};
use crate::authn::Claims;
use crate::products::entity;

pub struct AuthzAbility;

impl AbilityFactory for AuthzAbility {
    type Actor = Claims;

    fn define(&self, actor: &Claims, ab: &mut AbilityBuilder) {
        ab.can(Action::Read, entity::Entity)
            .when(|p| p.eq(entity::Column::OrgId, actor.org_id));
        ab.can(Action::Manage, entity::Entity)
            .when(|p| p.eq(entity::Column::OrgId, actor.org_id));
    }
}
```

The example grants `Manage` only inside the caller's org. The operator verify route still requires `Manage`.

### Tenant, Allowlists, and Service

```rust
use nest_rs::core::injectable;
use nest_rs::seaorm::{clamp_page_size, Exposed, Repo, ServiceError};
use nest_rs::authz::Action;
use nest_rs_paradedb::dto::{
    HybridQuery, NearestQuery, SearchPage, SearchQuery, SimilarQuery,
};
use nest_rs_paradedb::{
    RepoParadeDbExt, ScopedSearch, SearchTenant, SearchVector, SearchableColumn,
    SearchableFacet,
};
use sea_orm_paradedb::indexing::VectorMetric;
use sea_orm_paradedb::prelude::*;
use sea_orm_paradedb::search::SnippetOptions;

use crate::products::entity::{self, Product};

impl SearchableColumn<entity::Entity> for entity::Column {
    fn is_snippet_safe(self) -> bool {
        matches!(self, entity::Column::Title | entity::Column::Description)
    }
}

impl SearchableFacet<entity::Entity> for entity::Entity {
    fn is_facet_safe(field: &str) -> bool {
        matches!(field, "category")
    }
}

impl SearchTenant<entity::Entity> for entity::Entity {
    fn tenant_column() -> entity::Column {
        entity::Column::OrgId
    }

    fn tenant_id() -> Result<sea_orm::Value, nest_rs_paradedb::SearchError> {
        crate::authn::current_org_id()
            .map(Into::into)
            .ok_or(nest_rs_paradedb::SearchError::MissingTenant)
    }

    fn job_tenant() -> Result<sea_orm::Value, nest_rs_paradedb::SearchError> {
        crate::jobs::current_job_org_id()
            .map(Into::into)
            .ok_or(nest_rs_paradedb::SearchError::MissingTenant)
    }
}

impl SearchVector<entity::Entity> for entity::Entity {
    fn vector_column() -> entity::Column {
        entity::Column::Embedding
    }

    fn dimensions() -> usize {
        8
    }

    fn metric() -> VectorMetric {
        VectorMetric::Cosine
    }
}

#[injectable]
pub struct ProductsSearchService;

impl ProductsSearchService {
    fn page_limit(limit: Option<u32>) -> u64 {
        clamp_page_size(u64::from(limit.unwrap_or(20)))
    }

    fn page_offset(offset: Option<u32>) -> u64 {
        u64::from(offset.unwrap_or(0)).min(1000)
    }

    fn tenant_eq() -> Result<sea_orm::sea_query::SimpleExpr, ServiceError> {
        let tenant = entity::Entity::tenant_id().map_err(ServiceError::from)?;
        Ok(entity::Column::OrgId.eq(tenant))
    }

    /// Path A: lexical filter on RepoSelect. Ability and SoftDeletable apply automatically.
    /// all_wire maps Wire before the handler returns.
    /// Soft-deletable Path A also repeats live_condition so the partial index stays usable.
    /// Path A also ANDs the tenant equality so partition_by can prune.
    pub async fn filter_by_text(&self, q: &str) -> Result<Vec<Product>, ServiceError> {
        Repo::<entity::Entity>::scoped(Action::Read)
            .filter(entity::Column::Description.pdb_match_any(q))
            .filter(Self::tenant_eq()?)
            .filter(nest_rs_seaorm::live_condition::<entity::Entity>())
            .limit(20)
            .all_wire()
            .await
    }

    /// Path B: safe snippet and window facets on the ambient unit of work.
    /// Scores stay off the tenant wire unless the index is tenant-private.
    /// q is a bound token match. pdb.parse stays off this wire path.
    pub async fn search(&self, input: SearchQuery) -> Result<SearchPage<Product>, ServiceError> {
        let limit = Self::page_limit(input.limit);
        let offset = Self::page_offset(input.offset);
        let mut search = ScopedSearch::<entity::Entity>::read()
            .match_any(entity::Column::Description, &input.q)
            .with_snippet(
                entity::Column::Description,
                SnippetOptions::default().max_num_chars(140),
            )?;
        if let Some(category) = input.category.as_deref() {
            search = search.filter(entity::Column::Category.eq(category))?;
        }
        if let Some(field) = input.facet.as_deref() {
            search = search.with_terms_facet(field, 10)?;
        }
        search
            .order_by_score_desc()
            .tiebreak(entity::Column::Id)
            .limit(limit)
            .offset(offset)
            .execute_wire()
            .await
    }

    pub async fn nearest(&self, input: NearestQuery) -> Result<SearchPage<Product>, ServiceError> {
        ScopedSearch::<entity::Entity>::read()
            .nearest(input.embedding)?
            .tiebreak(entity::Column::Id)
            .limit(Self::page_limit(input.limit))
            .offset(Self::page_offset(input.offset))
            .execute_wire()
            .await
    }

    pub async fn hybrid(&self, input: HybridQuery) -> Result<SearchPage<Product>, ServiceError> {
        let lexical = ScopedSearch::<entity::Entity>::read()
            .match_any(entity::Column::Description, &input.q)
            .order_by_score_desc()
            .tiebreak(entity::Column::Id)
            .limit(100);
        let vector = ScopedSearch::<entity::Entity>::read()
            .nearest(input.embedding)?
            .tiebreak(entity::Column::Id)
            .limit(100);
        ScopedSearch::hybrid(lexical, vector)?
            .hybrid_k(60)?
            .hybrid_weights(1.0, 1.0)?
            .limit(Self::page_limit(input.limit))
            .offset(Self::page_offset(input.offset))
            .execute_wire()
            .await
    }

    pub async fn similar(&self, input: SimilarQuery) -> Result<SearchPage<Product>, ServiceError> {
        ScopedSearch::<entity::Entity>::read()
            .more_like_this_id(entity::Column::Id, input.id)?
            .order_by_score_desc()
            .tiebreak(entity::Column::Id)
            .limit(Self::page_limit(input.limit))
            .offset(Self::page_offset(input.offset))
            .execute_wire()
            .await
    }
}
```

`ScopedSearch::read()` ANDs `scope_for::<entity::Entity>(Action::Read)`, `live_condition::<entity::Entity>()`, and `org_id = $tenant` before `execute_wire` runs. Path A repeats `live_condition` and the tenant equality so the partial index stays usable and `partition_by([OrgId])` can prune.

### DTOs, Controller, and Module

```rust
use nest_rs::core::{input, output};

#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[input]
pub struct SearchQuery {
    #[validate(length(min = 1, max = 200))]
    pub q: String,
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
    #[validate(length(min = 1, max = 64))]
    pub facet: Option<String>,
    #[validate(length(min = 1, max = 64))]
    pub category: Option<String>,
}

#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[input]
pub struct NearestQuery {
    #[validate(length(min = 1, max = 16000))]
    pub embedding: Vec<f32>,
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
}

#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[input]
pub struct HybridQuery {
    #[validate(length(min = 1, max = 200))]
    pub q: String,
    #[validate(length(min = 1, max = 16000))]
    pub embedding: Vec<f32>,
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
}

#[input]
pub struct PageQuery {
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
}

#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[input]
pub struct SimilarQuery {
    pub id: uuid::Uuid,
    #[validate(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    #[validate(range(min = 0, max = 1000))]
    pub offset: Option<u32>,
}

#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
#[output]
pub struct SearchHit<T> {
    pub item: T,
    pub snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f32>,
}

#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
#[output]
pub struct FacetBucket {
    pub value: String,
    pub count: u64,
}

#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
#[output]
pub struct FacetResult {
    pub field: String,
    pub buckets: Vec<FacetBucket>,
    pub sum_other_doc_count: u64,
}

#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
#[output]
pub struct SearchPage<T> {
    pub hits: Vec<SearchHit<T>>,
    pub facets: Vec<FacetResult>,
    pub has_more: bool,
    pub limit: u32,
    pub offset: u32,
}

#[output]
pub struct VerifyCheck {
    pub check_name: String,
    pub passed: bool,
    pub details: Option<String>,
}

#[output]
pub struct VerifyIndexReport {
    pub index: String,
    pub checks: Vec<VerifyCheck>,
}
```

`score` is `None` on the tenant wire and is omitted from JSON. A tenant-private index fills it only after `with_score`. GraphQL and HTTP share these DTOs. The companion crate compiles the GraphQL derives only when the `graphql` feature is on.

```rust
use std::sync::Arc;
use nest_rs::authz::Read;
use nest_rs::core::module;
use nest_rs::health::HealthModule;
use nest_rs::http::{controller, get, post, routes, use_guards, Json, Path, Query};
use nest_rs::seaorm::{ServiceError, SeaOrmDatabaseModule};
use nest_rs_paradedb::dto::{
    HybridQuery, NearestQuery, PageQuery, SearchPage, SearchQuery, SimilarQuery,
};

use crate::authn::AuthnGuard;
use crate::authz::{AuthzGuard, AuthzModule};
use crate::health::ParadeDbHealth;
use crate::products::entity::{self, Product};
use crate::products::search_service::ProductsSearchService;

#[controller(path = "/products")]
#[use_guards(AuthnGuard, AuthzGuard)]
pub struct ProductsSearchController {
    #[inject]
    search: Arc<ProductsSearchService>,
}

#[routes]
impl ProductsSearchController {
    #[get("/search")]
    #[authorize(Read, entity::Entity)]
    pub async fn search(
        &self,
        Query(query): Query<SearchQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.search(query).await?))
    }

    #[post("/nearest")]
    #[authorize(Read, entity::Entity)]
    pub async fn nearest(
        &self,
        Json(query): Json<NearestQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.nearest(query).await?))
    }

    #[post("/hybrid")]
    #[authorize(Read, entity::Entity)]
    pub async fn hybrid(
        &self,
        Json(query): Json<HybridQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(self.search.hybrid(query).await?))
    }

    #[get("/{id}/similar")]
    #[authorize(Read, entity::Entity)]
    pub async fn similar(
        &self,
        Path(id): Path<uuid::Uuid>,
        Query(page): Query<PageQuery>,
    ) -> Result<Json<SearchPage<Product>>, ServiceError> {
        Ok(Json(
            self.search
                .similar(SimilarQuery {
                    id,
                    limit: page.limit,
                    offset: page.offset,
                })
                .await?,
        ))
    }
}

#[module(providers = [ProductsSearchService])]
pub struct ProductsSearchModule;

#[module(
    imports = [ProductsSearchModule, AuthzModule],
    providers = [ProductsSearchController]
)]
pub struct ProductsSearchHttpModule;

#[module(
    imports = [
        SeaOrmDatabaseModule,
        HealthModule,
        AuthnModule,
        AuthzModule,
        ProductsSearchHttpModule,
        ProductsSearchGraphqlModule,
        GraphqlModule,
    ],
    providers = [ParadeDbHealth, SearchIndexAdminController]
)]
pub struct ApiModule;
```

HTTP similar takes the product id from the path and `limit` / `offset` from `PageQuery`. GraphQL `productSimilar` takes a complete `SimilarQuery`. The service always receives a complete `SimilarQuery`.

`Piped<P, Query<SearchQuery>>` remains available when a reusable pipe is needed after validation. OpenAPI schemas come from `#[input]` and `#[output]`.

### GraphQL Example

```rust
use std::sync::Arc;
use nest_rs::authz::Read;
use nest_rs::core::module;
use nest_rs::graphql::{operations, resolver};
use nest_rs::seaorm::ServiceError;
use nest_rs_paradedb::dto::{
    HybridQuery, NearestQuery, SearchPage, SearchQuery, SimilarQuery,
};

use crate::authz::AuthzGuard;
use crate::products::entity::{self, Product};
use crate::products::search_service::ProductsSearchService;

#[resolver]
#[use_guards(AuthzGuard)]
pub struct ProductsSearchResolver {
    #[inject]
    search: Arc<ProductsSearchService>,
}

#[operations]
impl ProductsSearchResolver {
    #[query]
    #[authorize(Read, entity::Entity)]
    async fn product_search(
        &self,
        query: SearchQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.search(query).await
    }

    #[query]
    #[authorize(Read, entity::Entity)]
    async fn product_nearest(
        &self,
        query: NearestQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.nearest(query).await
    }

    #[query]
    #[authorize(Read, entity::Entity)]
    async fn product_hybrid(
        &self,
        query: HybridQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.hybrid(query).await
    }

    #[query]
    #[authorize(Read, entity::Entity)]
    async fn product_similar(
        &self,
        query: SimilarQuery,
    ) -> Result<SearchPage<Product>, ServiceError> {
        self.search.similar(query).await
    }
}

#[module(
    imports = [ProductsSearchModule, AuthzGraphqlModule],
    providers = [ProductsSearchResolver]
)]
pub struct ProductsSearchGraphqlModule;
```

`SearchHit<T>`, `SearchPage<T>`, `FacetBucket`, and `FacetResult` derive `SimpleObject` behind the `graphql` feature. `Product` is already a GraphQL object because the entity uses `#[expose(..., graphql)]`. GraphQL field names camelCase: `productSearch`, `productNearest`, `productHybrid`, `productSimilar`. The GraphQL fields use the same validator rules, the same Path B executor, and the same omitted tenant scores as HTTP. Enable the `graphql` feature to compile this resolver. `AuthzGraphqlModule` declares `EndpointGuards<GraphqlView, (AuthnGuard, AuthzGuard)>`.

### Vector Nearest Neighbors

```rust
use nest_rs_paradedb::ScopedSearch;

let page = ScopedSearch::<entity::Entity>::read()
    .nearest(query_vec)?
    .tiebreak(entity::Column::Id)
    .limit(limit)
    .execute_wire()
    .await?;
```

`nearest` reads the column, metric, and dimension from `SearchVector`. It emits `ORDER BY distance ASC NULLS LAST, id LIMIT k` and ANDs `pdb.all()` plus Ability, live rows, tenant, and extra filters in the same query block. Distance thresholds stay in an outer filter after Top-K. Mixing `pdb.score()` into this order fails in `sea-orm-paradedb`. The query vector is a bound parameter with the indexed dimension.

### Hybrid Search

```rust
let lexical = ScopedSearch::<entity::Entity>::read()
    .match_any(entity::Column::Description, &input.q)
    .order_by_score_desc()
    .tiebreak(entity::Column::Id)
    .limit(100);
let vector = ScopedSearch::<entity::Entity>::read()
    .nearest(query_vec)?
    .tiebreak(entity::Column::Id)
    .limit(100);
let page = ScopedSearch::hybrid(lexical, vector)?
    .hybrid_k(60)?
    .hybrid_weights(1.0, 1.0)?
    .limit(limit)
    .execute_wire()
    .await?;
```

Both branches keep Ability, live rows, extra filters, and the tenant partition filter. The fused outer query reapplies those filters on the joined table. The fused page still maps `Exposed::Wire` and omits tenant scores. Live tests assert `TopKScanExecState` on both branches.

### More Like This

```rust
let page = ScopedSearch::<entity::Entity>::read()
    .more_like_this_id(entity::Column::Id, product_id)?
    .order_by_score_desc()
    .tiebreak(entity::Column::Id)
    .limit(limit)
    .execute_wire()
    .await?;
```

The reference id must pass Ability, live-row, and tenant filters. JSON document MLT stays a service-only operator API.

### Readiness Indicator

```rust
use nest_rs::core::injectable;
use nest_rs::health::indicators;
use nest_rs::seaorm::sea_orm::DatabaseConnection;
use sea_orm_paradedb::diagnostics;

#[injectable]
pub struct ParadeDbHealth {
    #[inject]
    db: DatabaseConnection,
}

#[indicators]
impl ParadeDbHealth {
    #[readiness]
    async fn paradedb_version(&self) -> anyhow::Result<()> {
        let info = diagnostics::version_info(&self.db).await?;
        anyhow::ensure!(
            info.version.starts_with("0.28."),
            "pg_search version is outside the supported 0.28 line"
        );
        Ok(())
    }

    #[startup]
    async fn paradedb_startup(&self) -> anyhow::Result<()> {
        self.paradedb_version().await
    }
}
```

`ApiModule` imports `HealthModule` and `SeaOrmDatabaseModule` so `/health/ready` and `/health/startup` can ping ParadeDB on the pool. NestRS already attaches the `seaorm` pool indicator when `nest-rs-seaorm` enables `health`; this provider adds the `pg_search` version check. Readiness calls `pdb.version_info()`. Metadata listings such as `pdb.indexes()` stay on operator tooling. `/health/live` stays independent of ParadeDB.

### Operator Integrity Route

```rust
use nest_rs::authz::Manage;
use nest_rs::http::{get, Json};
use nest_rs::seaorm::sea_orm::DatabaseConnection;
use nest_rs::seaorm::ServiceError;
use nest_rs_paradedb::dto::{VerifyCheck, VerifyIndexReport};
use sea_orm_paradedb::diagnostics;

#[controller(path = "/admin")]
#[use_guards(AuthnGuard, AuthzGuard)]
pub struct SearchIndexAdminController {
    #[inject]
    db: DatabaseConnection,
}

#[routes]
impl SearchIndexAdminController {
    #[get("/search-index/verify")]
    #[authorize(Manage, entity::Entity)]
    pub async fn verify_index(&self) -> Result<Json<VerifyIndexReport>, ServiceError> {
        let rows = diagnostics::verify_index(&self.db, "products_search_idx", Default::default())
            .await
            .map_err(|_| ServiceError::internal("paradedb verify_index failed"))?;
        Ok(Json(VerifyIndexReport {
            index: "products_search_idx".into(),
            checks: rows
                .into_iter()
                .map(|row| VerifyCheck {
                    check_name: row.check_name,
                    passed: row.passed,
                    details: row.details,
                })
                .collect(),
        }))
    }
}
```

`VerifyCheckResult` does not implement `Serialize`. The operator route maps it into `VerifyIndexReport`. Keep `pdb.verify_index` on this authorized operator route. Readiness stays on `pdb.version_info()`.

### Tenant, Soft-Delete, and Vector Index Migration

```rust
use sea_orm_migration::prelude::*;
use sea_orm_paradedb::indexing::{ParadeDbField, ParadeDbIndex, VectorField, VectorMetric};
use sea_orm_paradedb::migration::{ensure_pg_search_ready, ParadeDbSchemaManagerExt};
use sea_orm_paradedb::tokenizer::{LiteralOptions, SimpleOptions, Tokenizer};

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_pg_search_extension().await?;
        ensure_pg_search_ready(manager.get_connection()).await?;

        let idx = ParadeDbIndex::create("products_search_idx")
            .on(Products::Table)
            .if_not_exists()
            .key(Products::Id)
            .field(ParadeDbField::col(Products::OrgId))
            .field(ParadeDbField::col(Products::Title).with_tokenizer(
                Tokenizer::simple(SimpleOptions::default().stemmer("english").pnorms(true)),
            ))
            .field(
                ParadeDbField::col(Products::Category)
                    .with_tokenizer(Tokenizer::literal(LiteralOptions::default())),
            )
            .field(
                ParadeDbField::col(Products::Description).with_tokenizer(
                    Tokenizer::simple(
                        SimpleOptions::default()
                            .stemmer("english")
                            .pnorms(true),
                    ),
                ),
            )
            .vector(VectorField::pgvector_col(
                Products::Embedding,
                VectorMetric::Cosine,
            ))
            .partition_by([Products::OrgId])
            .target_segment_count(16)
            .and_where(Expr::col(Products::DeletedAt).is_null());

        manager.create_paradedb_index(idx).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_paradedb_index("products_search_idx", true).await
    }
}
```

The embedding column is pgvector `vector(8)`. Path A and Path B queries against this index always include `live_condition` and the tenant `org_id` filter. Because the index stores a vector field and `partition_by([OrgId])`, the create path sets `paradedb.vector_allow_scalar_partition` for the build and resets it afterwards, as `sea-orm-paradedb` already does. After heavy writes on a partitioned index, `REINDEX` restores partition boundaries.

A concurrent rebuild migration:

```rust
#[async_trait::async_trait]
impl MigrationTrait for ConcurrentRebuild {
    fn use_transaction(&self) -> Option<bool> {
        Some(false)
    }

    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        sea_orm_paradedb::migration::drop_invalid_paradedb_indexes(
            manager.get_connection(),
            "products_search_idx_v2",
        )
        .await?;
        manager
            .create_paradedb_index_concurrently(
                ParadeDbIndex::create("products_search_idx_v2")
                    .on(Products::Table)
                    .concurrently()
                    .key(Products::Id)
                    .field(ParadeDbField::col(Products::OrgId))
                    .field(ParadeDbField::col(Products::Title))
                    .field(
                        ParadeDbField::col(Products::Category)
                            .with_tokenizer(Tokenizer::literal(LiteralOptions::default())),
                    )
                    .field(ParadeDbField::col(Products::Description))
                    .vector(VectorField::pgvector_col(
                        Products::Embedding,
                        VectorMetric::Cosine,
                    ))
                    .partition_by([Products::OrgId])
                    .and_where(Expr::col(Products::DeletedAt).is_null()),
            )
            .await?;
        manager
            .drop_paradedb_index_concurrently("products_search_idx", true)
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_paradedb_index_concurrently("products_search_idx_v2", true)
            .await
    }
}
```

After a cancelled concurrent rebuild, drop leftover `INVALID` indexes with `drop_invalid_paradedb_indexes`.

### Seed Data

Live tests insert two orgs, live and tombstoned rows, a hidden `internal_cost`, and 8-dimensional embeddings. Org-a and org-b share the token `running shoes` so tenant isolation is observable. One org-a description contains `<script` so snippet escaping is observable. Category values include `footwear` and a numeric-looking key path is covered by a second facet fixture if a numeric facet field is added later; the reference facet field is `category`.

### nest-rs-testing Suite

```rust
use nest_rs_testing::TestApp;
use serde::Serialize;
use uuid::Uuid;

#[derive(Serialize)]
struct Claims {
    sub: String,
    org_id: Uuid,
}

#[tokio::test]
async fn search_respects_tenant_ability_and_soft_delete() {
    let app = TestApp::builder()
        .module::<ApiModule>()
        .ephemeral_database::<Migrator>()
        .ephemeral_signing_key()
        .build()
        .await
        .unwrap();

    let authorization = app.bearer(&Claims {
        sub: "user-a".into(),
        org_id: Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap(),
    });

    let res = app
        .http()
        .get("/products/search")
        .query("q", &"running shoes")
        .query("limit", &10)
        .query("facet", &"category")
        .header("authorization", &authorization)
        .send()
        .await;

    res.assert_status_is_ok();
    let json = res.json().await;
    let hits = json.value().object().get("hits").array();
    for hit_value in hits.iter() {
        let hit = hit_value.object();
        assert!(hit.get("item").object().get_opt("internal_cost").is_none());
        assert!(hit.get_opt("score").is_none());
        if let Some(snippet) = hit.get_opt("snippet") {
            let text = snippet.string();
            assert!(!text.contains("internal_cost"));
            assert!(!text.contains("<script"));
        }
    }
    assert!(json.value().object().get_opt("has_more").is_some());
    let facets = json.value().object().get("facets").array();
    for bucket in facets.iter() {
        let facet = bucket.object();
        assert!(facet.get_opt("field").is_some());
        assert!(facet.get_opt("buckets").is_some());
        assert!(facet.get_opt("sum_other_doc_count").is_some());
    }

    app.close().await;
}
```

Point `<PREFIX>_SEAORM__URL` at `paradedb/paradedb:0.28.3-pg18`. Also cover:

- snippet on a non-allowlisted column fails
- snippet body HTML-escapes `<script` and keeps allowlisted tags
- snippet `start_tag` outside the allowlist fails
- facet field outside `SearchableFacet` is rejected
- numeric facet keys stringify
- facet counts exclude the other tenant
- `SearchQuery` has no parser flag, and `q` values such as `shoes OR boots` stay a bound token match
- offset above 1000 is rejected by validation
- unauthorized callers get 401
- a second tenant sees none of org-a's rows
- Path B outside a unit of work fails closed
- Path B queries include `deleted_at IS NULL` and `org_id`
- Path A queries include `deleted_at IS NULL` and `org_id`
- Path B on `system_unit` fails closed without `job_tenant`
- Path B on `system_unit` with `job_tenant` returns only that tenant
- `/health/ready` reports ParadeDB down when `pg_search` is missing
- `/health/ready` body never includes the database error text
- GraphQL `productSearch` returns the same tenant-safe page when the `graphql` feature is on
- GraphQL `productNearest`, `productHybrid`, and `productSimilar` return tenant-safe pages
- HTTP `POST /products/nearest`, `POST /products/hybrid`, and `GET /products/{id}/similar` return tenant-safe pages
- a nearest or hybrid embedding whose length is not 8 is rejected
- `EXPLAIN` of Path B lexical, nearest, and both hybrid branches shows `TopKScanExecState`
- `with_score` on a shared index fails; a `TenantPrivateScores` entity may return scores
- a cancelled statement timeout answers opaquely
- operator `verify_index` requires `Manage` and returns `VerifyIndexReport`
- a more-like-this id from the other tenant returns an empty page

Walk the body with `TestJson` helpers from nest-rs-testing 7.0.16: `value`, `object`, `array`, `iter`, `get`, `get_opt`, `assert_string`, and `string`. Drive GraphQL with `app.http().post("/graphql").body_json(...)`. Drive Job paths with `app.system_unit(...)`. Drive ability-scoped service calls with `app.unit(ability, ...)`.

## 8. Testing and CI

- `cargo fmt --check`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --all-features`
- `cargo test --all-features`
- `cargo test --doc --all-features`
- `cargo hack --feature-powerset --depth 2`
- `cargo deny` with sqlx `ring` banned
- MSRV job on Rust 1.100
- Live tests on `paradedb/paradedb:0.28.3-pg18`
- `cargo publish --dry-run --locked` on pull requests
- Compile check that `src/ambient.rs` still resolves `__private::current_executor`, `contained_text(&Expr)`, and `contained_value(&Value)` on the pinned NestRS version
- README covers NestRS install, TLS, MSRV, BM25 score visibility, snippet escaping, tenant partition, `VACUUM`, `REINDEX`, concurrent rebuild leftovers, and the products search example
- After the first successful pull of `paradedb/paradedb:0.28.3-pg18`, record the image digest and pin nightly CI to that digest

```yaml
services:
  paradedb:
    image: paradedb/paradedb:0.28.3-pg18
    env:
      POSTGRES_USER: postgres
      POSTGRES_PASSWORD: postgres
      POSTGRES_DB: postgres
    ports: ["5432:5432"]
    options: >-
      --health-cmd "pg_isready -h 127.0.0.1 -U postgres -d postgres"
      --health-interval 10s --health-timeout 5s --health-retries 12
```

Pin `sea-orm-paradedb` to a crates.io version. CI fails if the lockfile resolves a git or path dependency for that crate.

`.github/workflows/ci.yml` runs fmt, clippy, docs, tests, feature powerset, deny, MSRV, live ParadeDB tests, the ambient-seam compile check, and `cargo publish --dry-run --locked`. `.github/workflows/nightly.yml` repeats live tests against the pinned image digest.

## 9. Phased Roadmap

This companion starts after `sea-orm-paradedb` 0.2.0 is published. Score, snippets, and `more_like_this` already ship in 0.1.0 of the core crate. Path B of this companion needs facets, vector distances, and hybrid RRF from 0.2.0. These four phases finish `nest-rs-paradedb` 0.1.0. After Phase 4, the companion crate, example app, tests, docs, and publish path are done.

1. **Phase 1 — Scaffold and verified seams**  
   Create the `nest-rs-paradedb` repo, MSRV 1.100, NestRS 7.0.16 pins, TLS pair, `deny.toml`, LICENSE, publish metadata, docs.rs metadata, rust-toolchain, CI skeleton, and a path patch for local core work. Compile-check `current_executor`, `contained_text(&Expr)`, and `contained_value(&Value)`. Record the ParadeDB image digest after the first successful pull.

2. **Phase 2 — Path A, Path B, and the full scoped builder**  
   `SearchableColumn`, `SearchableFacet`, `SearchTenant`, `SearchVector`, `TenantPrivateScores`, Path A `all_wire` with tenant equality and `live_condition`, Path B on `__private::current_executor()` with `scope_for(Action::Read)`, `live_condition` for SoftDeletable entities, the tenant partition filter, Job fail-closed plus `job_tenant`, bound SeaQuery expressions, custom-fragment refusal, `contained_text` / `contained_value`, snippet allowlist plus HTML escape plus tag allowlist, terms facets with string and numeric keys, extra filters, `nearest` with `pdb.all()` and `NULLS LAST`, `ScopedSearch::hybrid` with `k`, weights, branch limits, and outer re-filter, `more_like_this_id`, score opt-in, Top-K `LIMIT offset+page+1`, and `has_more`.

3. **Phase 3 — HTTP, GraphQL, health, operator routes, live tests**  
   Shared `#[input]` / `#[output]` DTOs with GraphQL `InputObject` / `SimpleObject`, lexical `GET /search`, `POST /nearest`, `POST /hybrid`, `GET /{id}/similar`, `#[resolver]` / `#[operations]` / `#[query]` GraphQL fields on the same DTOs, `SearchQuery.facet` driving `with_terms_facet`, `pdb.agg` JSON mapped to `FacetResult`, `#[authorize(Read, Entity)]`, `AuthzModule` and `AuthzGraphqlModule`, snippet-tag allowlist, snippet `LIMIT`, omitted tenant scores, `#[indicators]` / `#[readiness]` / `#[startup]` on `pdb.version_info()`, operator `verify_index` route with `VerifyIndexReport`, `nest-rs-testing` on PostgreSQL 18, tenant isolation, Job `system_unit`, fail-closed outside a unit of work, `/health/ready`, GraphQL parity, and `EXPLAIN` Top-K.

4. **Phase 4 — Docs and 0.1.0 publish**  
   README, CHANGELOG, complete example app with embedding, soft delete, tenant partition, seed data, concurrent rebuild migration, operator notes for `VACUUM` / `REINDEX` / `INVALID` leftovers / `vector_allow_scalar_partition`, first **manual** crates.io publish of `nest-rs-paradedb` 0.1.0, docs.rs confirmation, then trusted publishing. release-plz owns 0.1.1 and later.

## 10. Publishing with release-plz

This companion publishes one crate: `nest-rs-paradedb`. The crate lives at the repository root, so `changelog_path = "CHANGELOG.md"` is relative to that package directory.

### crates.io rules

- First publish is manual. crates.io trusted publishing starts after the crate name exists.
- Depend on published `sea-orm-paradedb = "0.2"`. crates.io accepts versioned registry dependencies.
- Conventional commits: `feat`, `fix`, `docs`, `chore`, `refactor`. Breaking changes use `feat!:` or a `BREAKING CHANGE:` footer.
- Git tag: `nest-rs-paradedb-v{{ version }}`.

### `release-plz.toml`

```toml
[workspace]
changelog_update = true
dependencies_update = false
git_release_enable = true
git_tag_enable = true
git_tag_name = "{{ package }}-v{{ version }}"
publish = true
publish_timeout = "15m"
release_always = false
semver_check = true
semver_check_features = [[], ["default"], ["http", "graphql", "health"]]

[[package]]
name = "nest-rs-paradedb"
changelog_path = "CHANGELOG.md"
```

`release_always = false` publishes only after the release PR merges. `dependencies_update = false` keeps dependency bumps in ordinary PRs, where CI can test them.

### `.github/workflows/release-plz.yml`

```yaml
name: Release-plz

on:
  push:
    branches: [main]

jobs:
  release-plz-release:
    name: Release-plz release
    runs-on: ubuntu-latest
    if: ${{ github.repository_owner == 'YOUR_ORG' }}
    permissions:
      contents: write
      pull-requests: read
      id-token: write
    steps:
      - uses: actions/checkout@v6
        with:
          fetch-depth: 0
          persist-credentials: false
      - uses: dtolnay/rust-toolchain@1.100
      - uses: release-plz/action@v0.5.149
        with:
          command: release
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}

  release-plz-pr:
    name: Release-plz PR
    runs-on: ubuntu-latest
    if: ${{ github.repository_owner == 'YOUR_ORG' }}
    permissions:
      contents: write
      pull-requests: write
    concurrency:
      group: release-plz-${{ github.ref }}
      cancel-in-progress: false
    steps:
      - uses: actions/checkout@v6
        with:
          fetch-depth: 0
          persist-credentials: false
      - uses: dtolnay/rust-toolchain@1.100
      - uses: release-plz/action@v0.5.149
        with:
          command: release-pr
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

Replace `YOUR_ORG` with the GitHub owner. Enable "Allow GitHub Actions to create and approve pull requests". After the first manual publish, configure crates.io trusted publishing for `nest-rs-paradedb`. Until trusted publishing is set, the release job may use `CARGO_REGISTRY_TOKEN` with `publish-new` and `publish-update` scopes. After trusted publishing is on, keep `CARGO_REGISTRY_TOKEN` out of the workflow.

### First release checklist

1. Confirm `sea-orm-paradedb` 0.2.0 is on crates.io.
2. Manually publish `nest-rs-paradedb` 0.1.0.
3. Confirm docs.rs builds with all features.
4. Turn on trusted publishing.
5. Let release-plz own 0.1.1 and later.

## 11. Core-Crate Boundary

These ParadeDB surfaces stay in `sea-orm-paradedb`. The NestRS companion does not wrap them in 0.1.0, and finishing the four phases does not leave companion work on them:

- `pdb.parse` on HTTP or GraphQL
- Returning BM25 or RRF scores to tenant-restricted callers on a shared index
- Using `pdb.indexes()` or `pdb.verify_index()` on the unauthenticated readiness path
- Join-pushdown helpers
- Range, histogram, date-histogram, and top-hits aggregations
- `pdb.snippets` and `pdb.snippet_positions` on the wire
- JSON document `more_like_this`
- Chunked vector search, Citus helpers, and `halfvec` / `sparsevec`
- ParadeDB 0.29 pre-release SQL

MCP, WebSocket, and queue adapters stay in the application. They call `ProductsSearchService`. The companion ships the service-facing builder, DTOs, HTTP, GraphQL, and health.

## Verified Sources

- [NestRS Framework](https://github.com/YV17labs/NestRS)
- [nest-rs-seaorm 7.0.16](https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/)
- [Repo 7.0.16](https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/struct.Repo.html)
- [RepoSelect 7.0.16](https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/struct.RepoSelect.html)
- [scope_for 7.0.16](https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/fn.scope_for.html)
- [live_condition 7.0.16](https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/fn.live_condition.html)
- [Exposed 7.0.16](https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/trait.Exposed.html)
- [SoftDeletable 7.0.16](https://docs.rs/nest-rs-seaorm/7.0.16/nest_rs_seaorm/trait.SoftDeletable.html)
- [nest-rs-authz 7.0.16](https://docs.rs/nest-rs-authz/7.0.16/nest_rs_authz/)
- [contained_text 7.0.16](https://docs.rs/nest-rs-authz/7.0.16/src/nest_rs_authz/contained.rs.html)
- [nest-rs-graphql 7.0.16](https://docs.rs/nest-rs-graphql/7.0.16/nest_rs_graphql/)
- [nest-rs-testing 7.0.16](https://docs.rs/nest-rs-testing/7.0.16/nest_rs_testing/)
- [nest-rs-http routes](https://docs.rs/nest-rs-http/7.0.16/nest_rs_http/attr.routes.html)
- [nest-rs-health](https://docs.rs/nest-rs-health/7.0.16/nest_rs_health/)
- [NestRS extractors](https://nestrs.dev/http/extractors/)
- [NestRS GraphQL](https://nestrs.dev/graphql/)
- [NestRS GraphQL queries](https://nestrs.dev/graphql/queries-mutations/)
- [NestRS GraphQL services](https://nestrs.dev/graphql/services-and-context/)
- [NestRS endpoint guards](https://nestrs.dev/security/authorization/endpoint-guards/)
- [NestRS health](https://nestrs.dev/health/)
- [NestRS database health](https://nestrs.dev/database/health/)
- [NestRS 6.x to 7.0 upgrade](https://nestrs.dev/upgrading/)
- [ParadeDB BM25 Scoring](https://www.paradedb.com/docs/reference/full-text/score)
- [ParadeDB Highlighting](https://www.paradedb.com/docs/reference/full-text/highlight)
- [ParadeDB Query Parser](https://www.paradedb.com/docs/reference/full-text/query-parser)
- [ParadeDB More Like This](https://www.paradedb.com/docs/reference/full-text/more-like-this)
- [ParadeDB Querying Vectors](https://www.paradedb.com/docs/reference/vector/querying)
- [ParadeDB Hybrid RRF](https://www.paradedb.com/docs/reference/hybrid/rrf)
- [ParadeDB Aggregates](https://www.paradedb.com/docs/reference/aggregates/overview)
- [ParadeDB Facets](https://www.paradedb.com/docs/reference/aggregates/facets)
- [ParadeDB Terms Aggregations](https://www.paradedb.com/docs/reference/aggregates/bucket/terms)
- [ParadeDB Top K Sorting](https://www.paradedb.com/docs/reference/filtering-and-sorting/top-k)
- [ParadeDB Index Partitioning](https://www.paradedb.com/docs/reference/indexing/partition-by)
- [ParadeDB Partial Indexes](https://www.paradedb.com/docs/reference/indexing/indexing-partial)
- [release-plz GitHub quickstart](https://release-plz.dev/docs/github/quickstart)
- [sea-orm-paradedb core plan](sea-orm-paradedb-plan.md)
