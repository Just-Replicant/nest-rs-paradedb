# `products-search` — Runnable NestRS 7.0.16 + ParadeDB Example

Standalone example application exercising every surface of `nest-rs-paradedb`:

- **Entity (`src/products/entity.rs`):** `#[expose(name = "Product", graphql, soft_delete)]` with `embedding: PgVector` (`vector(8)`), hidden `internal_cost` and `deleted_at`, and `SearchableColumn` / `SearchableFacet` / `SearchTenant` / `SearchVector` traits.
- **Search Service (`src/products/search_service.rs`):** Path A `filter_by_text` and Path B `search` (HTML-escaped allowlisted snippets + `category` terms facets), `nearest`, `hybrid` (RRF `k = 60`, weights `1.0 / 1.0`, outer re-filter), and `similar` (`more_like_this_id`).
- **HTTP & GraphQL (`controller.rs`, `resolver.rs`):**
  - `GET /products/search?q=running+shoes&facet=category`
  - `GET /products/filter?q=running+shoes` (Path A)
  - `POST /products/nearest`
  - `POST /products/hybrid`
  - `GET /products/{id}/similar`
  - `POST /graphql` (`productSearch`, `productNearest`, `productHybrid`, `productSimilar`)
- **Health & Operator Routes (`health.rs`, `admin_controller.rs`):**
  - `GET /health/live` (independent of ParadeDB)
  - `GET /health/ready` and `GET /health/startup` (`pdb.version_info()`)
  - `GET /admin/search-index/verify` (`Action::Manage` operator route returning `VerifyIndexReport`)
- **Migrations & Seed (`src/migration/`, `src/seed.rs`):**
  - `m20261228_000001_create_products_and_search_index`: creates `products` + `products_search_idx` (`partition_by([OrgId])`, `WHERE deleted_at IS NULL`, `vector(8)` cosine).
  - `m20261228_000002_concurrent_rebuild_products_search_index`: non-transactional (`use_transaction() -> Some(false)`) concurrent rebuild to `products_search_idx_v2` with `drop_invalid_paradedb_indexes` cleanup.
  - `seed_products`: idempotent two-tenant demo dataset (`ORG_A` and `ORG_B`, live & tombstoned rows, `<script>` snippet test, 8D embeddings).

## Quickstart

```bash
# Start ParadeDB 0.28.3 (PostgreSQL 18)
docker run --rm --name paradedb-dev \
  -e POSTGRES_USER=postgres -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=postgres \
  -p 5432:5432 \
  paradedb/paradedb:0.28.3-pg18

# Boot the app (runs migrations and inserts demo data when flags are set)
NESTRS_SEAORM__URL=postgres://postgres:postgres@127.0.0.1:5432/postgres \
  RUN_MIGRATIONS=1 SEED_DEMO_DATA=1 \
  cargo run

# Run unit tests (no DB required)
cargo test

# Run live ParadeDB end-to-end test
DATABASE_URL=postgres://postgres:postgres@127.0.0.1:5432/postgres \
  cargo test -- --ignored --nocapture
```
