//! Isolated NestRS `__private` seams for ambient unit-of-work execution and
//! predicate containment checks.
//!
//! All crate-private NestRS 7.0.16 seams live in this module so every NestRS
//! version bump can re-verify them in one place:
//!
//! - `nest_rs_seaorm::__private::current_executor`
//! - `nest_rs_authz::__private::contained_text`
//! - `nest_rs_authz::__private::contained_value`

use nest_rs_authz::__private::{contained_text, contained_value};
use nest_rs_seaorm::ServiceError;
use nest_rs_seaorm::sea_orm::ConnectionTrait;
use nest_rs_seaorm::sea_orm::sea_query::{Expr, Value};

/// Returns the ambient NestRS SeaORM unit-of-work executor, failing closed with
/// an opaque internal error when no executor is installed on the current task.
pub(crate) fn ambient_executor() -> Result<impl ConnectionTrait, ServiceError> {
    nest_rs_seaorm::__private::current_executor()
        .ok_or_else(|| ServiceError::internal("no ambient database executor"))
}

/// Verifies that a SeaQuery predicate expression stays syntactically contained
/// inside one pair of parentheses with no comments or unclosed tokens.
pub(crate) fn assert_contained_expr(expr: &Expr) -> Result<(), ServiceError> {
    contained_text(expr).map_err(|_| ServiceError::internal("search predicate failed containment"))
}

/// Verifies that a bound SeaQuery value satisfies NestRS containment rules.
pub(crate) fn assert_contained_value(value: &Value) -> Result<(), ServiceError> {
    contained_value(value).map_err(|_| ServiceError::internal("search value failed containment"))
}

#[cfg(test)]
mod tests {
    use nest_rs_seaorm::sea_orm::sea_query::{Alias, Expr, ExprTrait, Value};
    use uuid::Uuid;

    use super::{ambient_executor, assert_contained_expr, assert_contained_value};

    #[test]
    fn ambient_executor_fails_closed_without_unit_of_work() {
        let err = ambient_executor()
            .err()
            .expect("ambient_executor must fail closed outside a unit of work");
        assert!(
            matches!(err, nest_rs_seaorm::ServiceError::Internal { .. }),
            "expected opaque Internal ServiceError, got: {err:?}"
        );
    }

    #[test]
    fn contained_expr_accepts_bound_sea_query_predicates() {
        let eq = Expr::col(Alias::new("org_id")).eq(Uuid::nil());
        assert_contained_expr(&eq).expect("bound equality predicate must be contained");

        let is_null = Expr::col(Alias::new("deleted_at")).is_null();
        assert_contained_expr(&is_null).expect("IS NULL predicate must be contained");

        let combined = eq.and(is_null);
        assert_contained_expr(&combined).expect("compound AND predicate must be contained");
    }

    #[test]
    fn contained_expr_rejects_uncontained_or_commented_custom_sql() {
        let unbalanced = Expr::cust("1 = 1) OR (1 = 1");
        assert!(
            assert_contained_expr(&unbalanced).is_err(),
            "unbalanced parentheses in custom SQL must fail containment"
        );

        let line_comment = Expr::cust("1 = 1 -- bypass");
        assert!(
            assert_contained_expr(&line_comment).is_err(),
            "SQL line comment in custom SQL must fail containment"
        );

        let block_comment = Expr::cust("1 = 1 /* bypass */");
        assert!(
            assert_contained_expr(&block_comment).is_err(),
            "SQL block comment in custom SQL must fail containment"
        );
    }

    #[test]
    fn contained_value_accepts_standard_bound_values() {
        assert_contained_value(&Value::from("running shoes"))
            .expect("string bind value must pass containment");
        assert_contained_value(&Value::from("shoes OR boots; -- not executed"))
            .expect("bound string with SQL-like text must pass containment");
        assert_contained_value(&Value::from(Uuid::nil()))
            .expect("UUID bind value must pass containment");
        assert_contained_value(&Value::from(42_i64))
            .expect("integer bind value must pass containment");
    }
}
