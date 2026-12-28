//! Integration test verifying that the pinned NestRS `=7.0.16` `__private`
//! seams compile and enforce containment for both standard SeaQuery predicates
//! and ParadeDB operator expressions from `sea-orm-paradedb`.

use std::borrow::Cow;
use std::sync::Arc;

use nest_rs_paradedb::__seam_check::{
    ambient_executor, assert_contained_expr, assert_contained_value,
};
use nest_rs_seaorm::ServiceError;
use nest_rs_seaorm::sea_orm::sea_query::{
    Alias, ArrayType, Enum, Expr, ExprTrait, OptionEnum, Value,
};
use sea_orm_paradedb::prelude::*;
use uuid::Uuid;

#[test]
fn ambient_executor_seam_fails_closed_outside_uow() {
    let err = ambient_executor()
        .err()
        .expect("must fail closed when no unit of work is active");
    assert!(matches!(err, ServiceError::Internal { .. }));
}

#[test]
fn contained_expr_seam_accepts_paradedb_operator_expressions() {
    let match_any_expr = Expr::col(Alias::new("description")).pdb_match_any("running shoes");
    assert_contained_expr(&match_any_expr)
        .expect("bound ParadeDB match_any expression must pass NestRS containment");

    let match_all_expr = Expr::col(Alias::new("title")).pdb_match_all("trail runner");
    assert_contained_expr(&match_all_expr)
        .expect("bound ParadeDB match_all expression must pass NestRS containment");

    let tenant_and_live = Expr::col(Alias::new("org_id"))
        .eq(Uuid::nil())
        .and(Expr::col(Alias::new("deleted_at")).is_null())
        .and(match_any_expr);
    assert_contained_expr(&tenant_and_live)
        .expect("combined tenant + live + ParadeDB predicate must pass containment");
}

#[test]
fn contained_expr_seam_rejects_every_uncontained_pattern() {
    let bad_fragments = [
        ("unbalanced close paren", "true) OR (org_id IS NOT NULL"),
        ("unbalanced open paren", "(org_id IS NOT NULL"),
        ("unclosed string", "title = 'unterminated"),
        ("unclosed identifier", r#""unterminated = 1"#),
        ("line comment", "1 = 1 -- trailing comment"),
        ("block comment", "1 = 1 /* block comment */"),
        ("dollar quoting", "title = $$quoted$$"),
        ("backslash in standard string", r"title = 'escape\'"),
    ];

    for (label, sql) in bad_fragments {
        let err = assert_contained_expr(&Expr::cust(sql))
            .expect_err(&format!("{label} must fail containment"));
        assert!(
            matches!(err, ServiceError::Internal { .. }),
            "{label}: expected opaque Internal ServiceError, got: {err:?}"
        );
    }

    let nul_sql = format!("1 = 1{}", char::from(0));
    let err = assert_contained_expr(&Expr::cust(nul_sql))
        .expect_err("NUL byte in custom SQL must fail containment");
    assert!(matches!(err, ServiceError::Internal { .. }));
}

#[test]
fn contained_value_seam_accepts_search_binds_and_rejects_unsafe_enum_types() {
    for value in [
        Value::from("running shoes"),
        Value::from("shoes OR boots"),
        Value::from(Uuid::now_v7()),
        Value::from(100_i64),
    ] {
        assert_contained_value(&value).expect("standard search bind value must pass containment");
    }

    let safe_enum = Value::Enum(OptionEnum::Some(Box::new(Enum {
        type_name: Arc::from("product_status"),
        value: Cow::Borrowed("active"),
    })));
    assert_contained_value(&safe_enum).expect("safe enum type name must pass containment");

    let quoted_enum = Value::Enum(OptionEnum::Some(Box::new(Enum {
        type_name: Arc::from(r#"bad"type"#),
        value: Cow::Borrowed("active"),
    })));
    let err = assert_contained_value(&quoted_enum)
        .expect_err("enum type name containing a double quote must fail containment");
    assert!(matches!(err, ServiceError::Internal { .. }));

    let nul_type = format!("bad{}type", char::from(0));
    let nul_enum = Value::Enum(OptionEnum::None(Arc::from(nul_type)));
    let err = assert_contained_value(&nul_enum)
        .expect_err("enum type name containing a NUL byte must fail containment");
    assert!(matches!(err, ServiceError::Internal { .. }));

    let array_enum = Value::Array(
        ArrayType::Enum(Box::new(Arc::from(r#"bad"array_enum"#))),
        Some(Box::new(vec![])),
    );
    let err = assert_contained_value(&array_enum)
        .expect_err("array enum type name containing a double quote must fail containment");
    assert!(matches!(err, ServiceError::Internal { .. }));
}

#[tokio::test]
async fn ambient_executor_seam_fails_closed_inside_tokio_task_without_uow() {
    let err = ambient_executor()
        .err()
        .expect("must fail closed inside a Tokio task with no active unit of work");
    assert!(matches!(err, ServiceError::Internal { .. }));
}

#[test]
fn contained_expr_seam_accepts_paradedb_phrase_and_term_operators() {
    let phrase = Expr::col(Alias::new("description")).pdb_phrase("running shoes");
    assert_contained_expr(&phrase).expect("bound ParadeDB phrase expression must pass containment");

    let term = Expr::col(Alias::new("category")).pdb_term("footwear");
    assert_contained_expr(&term).expect("bound ParadeDB term expression must pass containment");
}
