# nest-rs-paradedb

NestRS `7.0.16` companion crate for [ParadeDB](https://www.paradedb.com/) search on the ambient SeaORM unit of work, built on [`sea-orm-paradedb`](https://crates.io/crates/sea-orm-paradedb).

> **Status:** `0.1.0` feature-complete (Phases 1–4): Path A (`RepoParadeDbExt`), Path B (`ScopedSearch`), shared HTTP & GraphQL DTOs, `ParadeDbHealth` readiness/startup indicators on `pdb.version_info()`, `verify_index_report` operator helper, standalone runnable `examples/products-search` app, full documentation & operator guide, and CI/publish-ready release configuration.

## Alignment & Requirements

| Component | Pin / Target |
| --- | --- |
| **Rust MSRV** | `1.100` (Edition 2024, `rust-toolchain.toml`) |
| **NestRS** | `=7.0.16` (lockstep pin for `__private` seams) |
| **SeaORM** | `2.0` (`sqlx-postgres`, `runtime-tokio`, `postgres-vector`) |
| **TLS** | `sqlx` `tls-rustls-aws-lc-rs` (`ring`, `native-tls`, and `openssl-sys` are banned in `deny.toml`) |
| **Core Crate** | `sea-orm-paradedb = "0.2"` from crates.io |
| **ParadeDB Image** | `paradedb/paradedb:0.28.3-pg18` (floor `pg_search` `0.28.1`) |
| **Pinned Image Digest** | `sha256:3a42c1fd3a749636aa5b637f917185dc60e634864675d0d7e49a42a59c0452b3` |

## Installation

In a NestRS `7.0.16` application using the `nest-rs` umbrella crate:

```toml
[dependencies]
nest-rs = { version = "=7.0.16", features = ["seaorm", "http", "authn", "authz", "health", "graphql"] }
nest-rs-paradedb = { version = "0.1", features = ["http", "graphql", "health"] }
sea-orm-paradedb = { version = "0.2", default-features = false, features = ["migration", "runtime", "vector"] }
sea-orm = { version = "2.0", default-features = false, features = ["sqlx-postgres", "runtime-tokio", "macros", "with-uuid", "with-chrono", "with-json", "postgres-array", "postgres-vector"] }
sqlx = { version = "0.9", default-features = false, features = ["runtime-tokio", "postgres", "tls-rustls-aws-lc-rs"] }
```

### Feature Flags

| Feature | Default | Description |
| --- | --- | --- |
| `http` | Yes | Enables NestRS HTTP integration (`nest-rs-seaorm/http`, `nest-rs-http`). |
| `graphql` | No | Enables GraphQL `InputObject` / `SimpleObject` / `OutputType` implementations (`nest-rs-graphql`, `async-graphql = "=7.2"`). |
| `health` | No | Enables `ParadeDbHealth` readiness and startup health indicators on `pdb.version_info()` (`nest-rs-health`, `anyhow`). |

### TLS & MSRV Posture

- **TLS:** All `sqlx` dependencies use `tls-rustls-aws-lc-rs`. `deny.toml` bans `ring`, `native-tls`, and `openssl-sys` so the dependency graph stays aligned with NestRS's TLS posture.
- **MSRV:** Rust `1.100` (Edition 2024), pinned in `rust-toolchain.toml` and verified in CI.

## Security Model

### Path A (`RepoParadeDbExt`) vs Path B (`ScopedSearch`)

- **Path A (`Repo::<E>::scoped(Action::Read)...all_wire()`):** For lexical filtering directly on NestRS's `RepoSelect`. `Repo::scoped` applies Ability and `SoftDeletable`; callers also pass tenant equality and `live_condition::<E>()` so partial, tenant-partitioned indexes remain usable, and `.all_wire()` maps results to `<E as Exposed>::Wire` before returning.
- **Path B (`ScopedSearch::<E>::read()`):** Runs BM25 lexical search, snippets, `pdb.agg` terms facets, vector nearest neighbors, hybrid RRF, and More Like This on the ambient NestRS SeaORM unit-of-work executor (`nest_rs_seaorm::__private::current_executor()`). It fails closed when no ambient unit of work is installed, ANDs `scope_for::<E>(Action::Read)`, `live_condition::<E>()` (for `SoftDeletable` entities), and the tenant partition predicate (`tenant_column() = tenant_id()`), and verifies every predicate expression and bound value through NestRS's containment checks before rendering SQL. Custom SQL fragments and `pdb.parse` are refused on the wire.

### Tenant Partition & Job Isolation

- Every searchable entity implements `SearchTenant<E>`, binding `tenant_column()`, `tenant_id()`, and `job_tenant()`.
- Request paths resolve `tenant_id()` from ambient authenticated claims and filter every branch (including both branches and the outer join of hybrid RRF, plus the reference-row visibility check of `more_like_this_id`) to that single tenant partition.
- Background jobs running inside `system_unit` fail closed unless an explicit job tenant is installed and returned by `SearchTenant::job_tenant()`.

### BM25 & RRF Score Visibility

- On a shared multi-tenant BM25 index, raw BM25 IDF/length statistics can leak information about corpus term frequencies across tenants.
- By default, `SearchHit::score` is `None` and omitted from serialized JSON (`#[serde(skip_serializing_if = "Option::is_none")]`), and calling `.with_score()` fails at compile time unless the entity explicitly implements the marker trait `TenantPrivateScores<E>` (reserved for strictly tenant-private indexes).

### Snippet Escaping & Allowlisting

- `with_snippet(col, opts)` only accepts columns permitted by `SearchableColumn<E>::is_snippet_safe` (for example `Title` and `Description`, never `InternalCost` or `Embedding`).
- Returned snippets are HTML-escaped and restricted to an explicit highlight tag allowlist (`<b>`/`</b>`, `<em>`/`</em>`, `<mark>`/`</mark>`), stripping or escaping untrusted HTML such as `<script>`.
- Snippets require an explicit bounded `LIMIT`.

## Quick Example

```rust,ignore
use nest_rs::seaorm::{clamp_page_size, ServiceError};
use nest_rs_paradedb::dto::{SearchPage, SearchQuery};
use nest_rs_paradedb::ScopedSearch;
use sea_orm_paradedb::search::SnippetOptions;

pub async fn search(input: SearchQuery) -> Result<SearchPage<Product>, ServiceError> {
    let limit = clamp_page_size(u64::from(input.limit.unwrap_or(20)));
    let offset = u64::from(input.offset.unwrap_or(0)).min(1000);
    let mut search = ScopedSearch::<entity::Entity>::read()
        .match_any(entity::Column::Description, &input.q)
        .with_snippet(
            entity::Column::Description,
            SnippetOptions::default().max_num_chars(140),
        )?;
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
```

## Products Search Example (`examples/products-search`)

A complete, runnable NestRS `7.0.16` application lives in [`examples/products-search/`](examples/products-search/). It demonstrates:

- **Entity (`src/products/entity.rs`):** `#[expose(name = "Product", graphql, soft_delete)]` with 8-dimensional `PgVector` (`vector(8)`), hidden `internal_cost` and `deleted_at`, and `SearchableColumn` / `SearchableFacet` / `SearchTenant` / `SearchVector` implementations.
- **Search Service (`src/products/search_service.rs`):** Path A `filter_by_text` and Path B `search` (snippets + `category` terms facets), `nearest` (cosine distance + `pdb.all()` + `NULLS LAST`), `hybrid` (RRF with `k = 60`, weights `1.0 / 1.0`, outer security re-filter), and `similar` (`more_like_this_id` visibility-gated).
- **HTTP & GraphQL Parity (`controller.rs`, `resolver.rs`):** `GET /products/search`, `GET /products/filter`, `POST /products/nearest`, `POST /products/hybrid`, `GET /products/{id}/similar`, plus matching GraphQL queries (`productSearch`, `productNearest`, `productHybrid`, `productSimilar`) on the exact same DTOs and guards.
- **Health & Operator Routes (`health.rs`, `admin_controller.rs`):** `/health/ready` and `/health/startup` check `pdb.version_info()` without leaking database errors; `/health/live` stays independent of ParadeDB; `GET /admin/search-index/verify` requires `Action::Manage` and returns `VerifyIndexReport`.
- **Migrations & Seed Data (`src/migration/`, `src/seed.rs`):** Initial partial, tenant-partitioned vector BM25 index (`products_search_idx`), non-transactional concurrent rebuild migration (`products_search_idx` -> `products_search_idx_v2`), and idempotent two-tenant seed data.

### Running the Example Locally

```bash
# 1. Start ParadeDB 0.28.3 (PostgreSQL 18)
docker run --rm --name paradedb-dev \
  -e POSTGRES_USER=postgres -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=postgres \
  -p 5432:5432 \
  paradedb/paradedb:0.28.3-pg18

# 2. Run the example app with migrations + demo seed data
NESTRS_SEAORM__URL=postgres://postgres:postgres@127.0.0.1:5432/postgres \
  RUN_MIGRATIONS=1 SEED_DEMO_DATA=1 \
  cargo run --manifest-path examples/products-search/Cargo.toml

# 3. Run the example's unit and live ParadeDB integration tests
cargo test --manifest-path examples/products-search/Cargo.toml
DATABASE_URL=postgres://postgres:postgres@127.0.0.1:5432/postgres \
  cargo test --manifest-path examples/products-search/Cargo.toml -- --ignored --nocapture
```

## Operator Notes

### `VACUUM`

Soft deletes update `deleted_at` to a non-null timestamp, leaving dead tuples in the heap and stale entries in partial BM25 indexes (`WHERE deleted_at IS NULL`). Keep PostgreSQL autovacuum tuned aggressively on high-churn search tables and run manual `VACUUM` after large bulk soft-delete or archival batches so dead tuples are reclaimed and BM25 segments stay compact.

### `REINDEX`

ParadeDB indexes configured with `partition_by([OrgId])` partition segments along the tenant key, and vector columns cluster existing rows at index build time while newly inserted rows are scanned unclustered until reindexed. After heavy write bursts, bulk imports, or significant tenant growth, run `REINDEX INDEX CONCURRENTLY products_search_idx` during a maintenance window to restore partition boundaries and re-cluster vector segments.

### Concurrent Rebuilds & `INVALID` Leftovers

Zero-downtime index changes use a non-transactional SeaORM migration (`fn use_transaction(&self) -> Option<bool> { Some(false) }`) with `create_paradedb_index_concurrently` and `drop_paradedb_index_concurrently` (see `examples/products-search/src/migration/m20261228_000002_concurrent_rebuild_products_search_index.rs`).

If a `CREATE INDEX CONCURRENTLY` or `REINDEX INDEX CONCURRENTLY` is cancelled or fails mid-flight, PostgreSQL leaves an `INVALID` index behind. Before retrying a concurrent build:

- Call `sea_orm_paradedb::migration::drop_invalid_paradedb_indexes(conn, "products_search_idx_v2").await?` at the start of the migration (already demonstrated in the example app).
- Or inspect manually in `psql` with `\d products` (or `SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;`) and drop the invalid index with `DROP INDEX CONCURRENTLY IF EXISTS <invalid_index_name>;`.

### `paradedb.vector_allow_scalar_partition`

By default, ParadeDB partitions a vector-enabled BM25 index by the vector column itself (`paradedb.vector_allow_scalar_partition = off`). Partitioning a vector index by a scalar tenant column such as `partition_by([OrgId])` requires `paradedb.vector_allow_scalar_partition = on` while the index is built:

- Opt in on the index builder with `.allow_scalar_partition()`; `sea-orm-paradedb`'s `create_paradedb_index` and `create_paradedb_index_concurrently` then pin one pooled PostgreSQL connection, run `SET paradedb.vector_allow_scalar_partition = on` for the build, and `RESET` it afterwards.
- Each tenant partition maintains its own vector clusters, so recall holds for queries that filter to a single partition (`org_id = $tenant`). Queries that omit the tenant predicate and span partitions can lose vector recall — another reason both Path A and Path B always enforce the tenant equality predicate.

## Verified NestRS 7.0.16 Seams

All NestRS `__private` calls are isolated inside `src/ambient.rs`:

- `nest_rs_seaorm::__private::current_executor()` — reads the ambient unit-of-work executor and fails closed when none is installed.
- `nest_rs_authz::__private::contained_text(&Expr)` — verifies every predicate SeaQuery expression remains syntactically contained.
- `nest_rs_authz::__private::contained_value(&Value)` — verifies bound values satisfy NestRS containment rules.

On every NestRS version bump, re-check `src/ambient.rs` and the `ambient_seams` integration test before moving the `=7.0.16` pin.

## Local Development Against a Sibling `sea-orm-paradedb` Checkout

The committed `Cargo.toml` and `Cargo.lock` always resolve `sea-orm-paradedb` and `sea-query-paradedb` from crates.io (enforced in CI). To iterate against a local sibling checkout at `../sea-orm-paradedb`, copy the untracked Cargo config template:

```bash
cp .cargo/config.toml.local.example .cargo/config.toml
```

`.cargo/config.toml` is listed in `.gitignore` so local path patches never leak into commits or CI.

## Verification Commands

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --all-features
cargo test --all-features
cargo test --doc --all-features
cargo hack check --feature-powerset --depth 2
cargo deny check
cargo publish --dry-run --locked

# Standalone example app
cargo fmt --manifest-path examples/products-search/Cargo.toml -- --check
cargo clippy --manifest-path examples/products-search/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path examples/products-search/Cargo.toml
```

## Publishing & Release Flow

1. Confirm `sea-orm-paradedb` `0.2.x` is published on crates.io and `cargo publish --dry-run --locked` passes.
2. Perform the first **manual** crates.io publish of `nest-rs-paradedb` `0.1.0` (`cargo publish --locked`).
3. Confirm docs.rs builds `nest-rs-paradedb` `0.1.0` cleanly with `all-features = true`.
4. Configure crates.io Trusted Publishing for `nest-rs-paradedb` (matching `.github/workflows/release-plz.yml`) and keep `CARGO_REGISTRY_TOKEN` out of the workflow once trusted publishing is active.
5. Let `release-plz` (`release-plz.toml`, `.github/workflows/release-plz.yml`) own `0.1.1` and later releases via Conventional Commits (`nest-rs-paradedb-v{{ version }}` tags).

## Core-Crate Boundary

Low-level ParadeDB SQL surfaces remain in `sea-orm-paradedb` rather than being exposed on the NestRS companion wire:

- `pdb.parse` on HTTP or GraphQL
- Returning BM25 or RRF scores to tenant-restricted callers on a shared index
- Calling `pdb.indexes()` or `pdb.verify_index()` on unauthenticated readiness probes
- Join-pushdown helpers, range/histogram/date-histogram/top-hits aggregations, `pdb.snippets` / `pdb.snippet_positions` on the wire, JSON-document `more_like_this`, chunked vector search, Citus helpers, `halfvec` / `sparsevec`, and ParadeDB 0.29 pre-release SQL

## License

MIT — see [LICENSE](LICENSE).
