# Changelog

All notable changes to `nest-rs-paradedb` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Phase 1 crate scaffold pinned to NestRS `=7.0.16`, SeaORM `2.0`, and `sea-orm-paradedb` `0.2`.
- Rust `1.100` MSRV (`rust-toolchain.toml`), Edition 2024, `sqlx` `tls-rustls-aws-lc-rs` TLS alignment, and `deny.toml` banning `ring`.
- Isolated NestRS `__private` ambient executor and containment seams in `src/ambient.rs` (`current_executor`, `contained_text(&Expr)`, `contained_value(&Value)`) with unit and integration tests.
- CI, nightly (digest-pinned `paradedb/paradedb:0.28.3-pg18`), and `release-plz` workflows.
- Local sibling checkout path-patch template (`.cargo/config.toml.local.example`).
- Phase 2 Path A (`RepoParadeDbExt`) and Path B (`ScopedSearch`) with lexical search, HTML-escaped allowlisted snippets, `pdb.agg` terms facets, vector nearest neighbors, hybrid RRF with outer security re-filtering, More Like This visibility gating, tenant/job isolation, and custom-SQL refusal.
- Phase 3 GraphQL output module (`src/graphql.rs`), `ParadeDbHealth` readiness/startup indicators on `pdb.version_info()` (`src/health.rs`), `verify_index_report` operator integrity helper (`src/operator.rs`), in-process `nest-rs-testing` HTTP/GraphQL/Authz/Health/Operator integration suite, and live ParadeDB (`paradedb/paradedb:0.28.3-pg18`) integration suite.
