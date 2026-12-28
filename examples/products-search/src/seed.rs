//! Deterministic multi-tenant seed data for the `products-search` example app.
//!
//! Includes two organizations (`ORG_A` and `ORG_B`), live and tombstoned
//! (`deleted_at IS NOT NULL`) rows, hidden `internal_cost` values, 8-dimensional
//! embeddings, shared `"running shoes"` tokens across tenants to demonstrate
//! tenant isolation, an HTML `<script>` payload in an `ORG_A` description to
//! demonstrate snippet escaping, and `"footwear"` / `"apparel"` categories for
//! terms faceting.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement};
use uuid::Uuid;

/// First demo tenant (`org-a`).
pub const ORG_A: Uuid = Uuid::from_u128(0xaaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa);

/// Second demo tenant (`org-b`).
pub const ORG_B: Uuid = Uuid::from_u128(0xbbbb_bbbb_bbbb_bbbb_bbbb_bbbb_bbbb_bbbb);

/// Live `ORG_A` running shoes product with an embedded `<script>` tag for
/// snippet XSS escaping verification.
pub const PROD_A_RUNNER: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);

/// Second live `ORG_A` product in `footwear` for More Like This & facet counts.
pub const PROD_A_TRAIL: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_2222);

/// Live `ORG_A` product in `apparel` to give multi-bucket terms facets.
pub const PROD_A_JACKET: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_3333);

/// Soft-deleted (`deleted_at IS NOT NULL`) `ORG_A` product that must stay
/// invisible to Path A, Path B, facets, vector, hybrid, and More Like This.
pub const PROD_A_TOMBSTONED: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_4444);

/// Live `ORG_B` product sharing the `"running shoes"` token to verify strict
/// cross-tenant isolation.
pub const PROD_B_RUNNER: Uuid = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_1111);

/// Static seed row description used by `seed_products` and unit checks.
#[derive(Clone, Debug, PartialEq)]
pub struct SeedProduct {
    /// Product primary key.
    pub id: Uuid,
    /// Owning tenant id.
    pub org_id: Uuid,
    /// Product title.
    pub title: &'static str,
    /// Product description.
    pub description: &'static str,
    /// Product category.
    pub category: &'static str,
    /// Hidden internal cost in cents (never exposed on wire).
    pub internal_cost: i32,
    /// 8-dimensional semantic embedding.
    pub embedding: [f32; 8],
    /// Whether the row is soft-deleted.
    pub soft_deleted: bool,
}

/// Returns the deterministic demo product dataset.
pub fn demo_products() -> Vec<SeedProduct> {
    vec![
        SeedProduct {
            id: PROD_A_RUNNER,
            org_id: ORG_A,
            title: "Aero Running Shoes",
            description: "Lightweight running shoes <script>alert('xss')</script> built for marathon pace",
            category: "footwear",
            internal_cost: 4200,
            embedding: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            soft_deleted: false,
        },
        SeedProduct {
            id: PROD_A_TRAIL,
            org_id: ORG_A,
            title: "Trail Runner Pro",
            description: "Cushioned trail running shoes with carbon plate grip for rocky climbs",
            category: "footwear",
            internal_cost: 5100,
            embedding: [0.95, 0.05, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            soft_deleted: false,
        },
        SeedProduct {
            id: PROD_A_JACKET,
            org_id: ORG_A,
            title: "Windproof Shell Jacket",
            description: "Breathable waterproof outer layer for cold morning miles",
            category: "apparel",
            internal_cost: 6800,
            embedding: [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            soft_deleted: false,
        },
        SeedProduct {
            id: PROD_A_TOMBSTONED,
            org_id: ORG_A,
            title: "Archived Running Shoes",
            description: "Discontinued running shoes soft-deleted from the catalog",
            category: "footwear",
            internal_cost: 9999,
            embedding: [0.99, 0.01, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            soft_deleted: true,
        },
        SeedProduct {
            id: PROD_B_RUNNER,
            org_id: ORG_B,
            title: "Org B Running Shoes",
            description: "Tenant B running shoes that must never leak to Org A queries",
            category: "footwear",
            internal_cost: 7777,
            embedding: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            soft_deleted: false,
        },
    ]
}

fn format_vector_literal(embedding: &[f32; 8]) -> String {
    let items: Vec<String> = embedding.iter().map(|v| format!("{v}")).collect();
    format!("[{}]", items.join(","))
}

/// Inserts the deterministic demo products idempotently (`ON CONFLICT (id) DO NOTHING`).
pub async fn seed_products(db: &DatabaseConnection) -> Result<(), DbErr> {
    for row in demo_products() {
        let vec_literal = format_vector_literal(&row.embedding);
        let deleted_sql = if row.soft_deleted { "NOW()" } else { "NULL" };
        let sql = format!(
            "INSERT INTO products (id, org_id, title, description, category, internal_cost, embedding, deleted_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7::vector, {deleted_sql}) \
             ON CONFLICT (id) DO NOTHING"
        );
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [
                row.id.into(),
                row.org_id.into(),
                row.title.into(),
                row.description.into(),
                row.category.into(),
                row.internal_cost.into(),
                vec_literal.into(),
            ],
        ))
        .await?;
    }
    Ok(())
}
