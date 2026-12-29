# Changelog

All notable changes to `nest-rs-paradedb` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1](https://github.com/Just-Replicant/nest-rs-paradedb/compare/nest-rs-paradedb-v0.1.0...nest-rs-paradedb-v0.1.1) - 2026-12-29

### Fixed

- *(search)* adapt score ordering and visibility to sea-orm-paradedb 0.3

### Other

- *(plan)* replace the 0.1 blueprint with the 0.2.0 completion plan

## [0.1.0] - 2026-12-28

### Added

- **Phase 1 — Scaffold & Seams:** Crate scaffold pinned to NestRS `=7.0.16`, SeaORM `2.0`, and `sea-orm-paradedb` `0.2`; Rust `1.100` MSRV (`rust-toolchain.toml`), Edition 2024, `sqlx` `tls-rustls-aws-lc-rs` TLS alignment, `deny.toml` banning `ring` / `native-tls` / `openssl-sys`; isolated NestRS `__private` ambient executor and containment seams in `src/ambient.rs` (`current_executor`, `contained_text(&Expr)`, `contained_value(&Value)`); CI, nightly (digest-pinned `paradedb/paradedb:0.28.3-pg18`), and `release-plz` workflows; local sibling checkout path-patch template (`.cargo/config.toml.local.example`).
- **Phase 2 — Path A & Path B Scoped Search:** `SearchableColumn`, `SearchableFacet`, `SearchTenant`, `SearchVector`, `TenantPrivateScores`; Path A `RepoParadeDbExt::all_wire` with tenant equality and `live_condition`; Path B `ScopedSearch` on the ambient executor with lexical search, HTML-escaped allowlisted snippets, `pdb.agg` terms facets (string and numeric keys), vector nearest neighbors (`pdb.all()` + `NULLS LAST`), hybrid RRF (`k`, weights, branch limits, outer security re-filtering), visibility-gated `more_like_this_id`, tenant/job fail-closed isolation, Top-K pagination (`LIMIT offset + page + 1`, `has_more`), and custom-SQL refusal.
- **Phase 3 — HTTP, GraphQL, Health, Operator & Live Tests:** Shared HTTP/GraphQL DTOs and `src/graphql.rs` (`InputObject` / `SimpleObject` / `OutputType`), `ParadeDbHealth` readiness and startup indicators on `pdb.version_info()` (`src/health.rs`), `verify_index_report` operator integrity helper (`src/operator.rs`), in-process `nest-rs-testing` HTTP/GraphQL/Authz/Health/Operator integration suite, and live ParadeDB (`paradedb/paradedb:0.28.3-pg18`) integration suite.
- **Phase 4 — Example App, Docs & 0.1.0 Release Readiness:** Complete standalone runnable NestRS `7.0.16` example application in `examples/products-search/` (8-dimensional `pgvector` embeddings, soft deletes, `partition_by([OrgId])`, deterministic multi-tenant seed data, non-transactional concurrent rebuild migration with `INVALID` leftover cleanup, HTTP + GraphQL + `/health/ready` + `/admin/search-index/verify` routes, and unit + live integration tests); comprehensive `README.md` with NestRS install, TLS/MSRV posture, security model, and ParadeDB operator notes (`VACUUM`, `REINDEX`, `INVALID` concurrent rebuild leftovers, `paradedb.vector_allow_scalar_partition`); CI verification of the example app and `cargo publish --dry-run --locked` readiness for the manual `0.1.0` crates.io release.
