# nest-rs-paradedb

NestRS 7.0.16 companion crate for [ParadeDB](https://www.paradedb.com/) search on the ambient SeaORM unit of work, built on [`sea-orm-paradedb`](https://crates.io/crates/sea-orm-paradedb).

> **Status:** Phase 3 complete (Path A `RepoParadeDbExt`, Path B `ScopedSearch`, shared HTTP/GraphQL DTOs & `graphql` module, `ParadeDbHealth` readiness/startup indicators on `pdb.version_info()`, `verify_index_report` operator helper, `nest-rs-testing` HTTP/GraphQL/health/operator suite, and live ParadeDB PG 18 integration tests). Phase 4 adds the standalone example app and the 0.1.0 crates.io release.

## Alignment & Requirements

| Component | Pin / Target |
| --- | --- |
| **Rust MSRV** | `1.100` (Edition 2024, `rust-toolchain.toml`) |
| **NestRS** | `=7.0.16` (lockstep pin for `__private` seams) |
| **SeaORM** | `2.0` (`sqlx-postgres`, `runtime-tokio`) |
| **TLS** | `sqlx` `tls-rustls-aws-lc-rs` (`ring`, `native-tls`, and `openssl-sys` are banned in `deny.toml`) |
| **Core Crate** | `sea-orm-paradedb = "0.2"` from crates.io |
| **ParadeDB Image** | `paradedb/paradedb:0.28.3-pg18` (floor `pg_search` `0.28.1`) |
| **Pinned Image Digest** | `sha256:3a42c1fd3a749636aa5b637f917185dc60e634864675d0d7e49a42a59c0452b3` |

## Feature Flags

| Feature | Default | Description |
| --- | --- | --- |
| `http` | Yes | Enables NestRS HTTP integration (`nest-rs-seaorm/http`, `nest-rs-http`). |
| `graphql` | No | Enables GraphQL `InputObject` / `SimpleObject` derives (`nest-rs-graphql`, `async-graphql = "=7.2"`). |
| `health` | No | Enables NestRS readiness/startup health indicators (`nest-rs-health`, `anyhow`). |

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
```

## License

MIT — see [LICENSE](LICENSE).
