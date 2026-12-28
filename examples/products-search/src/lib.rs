//! Runnable NestRS 7.0.16 + ParadeDB example application demonstrating
//! `nest-rs-paradedb` across HTTP, GraphQL, health probes, operator index
//! verification, tenant partitioning, soft deletes, 8-dimensional pgvector
//! embeddings, seed data, and concurrent index rebuild migrations.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod authn;
pub mod authz;
pub mod health;
pub mod jobs;
pub mod migration;
pub mod module;
pub mod products;
pub mod seed;
