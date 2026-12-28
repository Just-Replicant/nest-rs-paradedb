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
use nest_rs_seaorm::sea_orm::sea_query::{BinOper, Condition, Expr, Func, Value};

use crate::error::SearchError;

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

/// Typed `SearchError` wrapper around `contained_text`.
pub(crate) fn assert_contained_expr_search(expr: &Expr) -> Result<(), SearchError> {
    contained_text(expr).map_err(|_| SearchError::UncontainedPredicate)
}

/// Typed `SearchError` wrapper around `contained_value`.
pub(crate) fn assert_contained_value_search(value: &Value) -> Result<(), SearchError> {
    contained_value(value).map_err(|_| SearchError::UncontainedValue)
}

/// Recursively walks a SeaQuery [`Expr`], refusing any custom SQL fragment
/// (`Expr::Custom`, `Expr::CustomWithExpr`) when `forbid_custom` is `true`, and
/// verifying every bound [`Value`] with `contained_value`.
pub(crate) fn inspect_expr(expr: &Expr, forbid_custom: bool) -> Result<(), SearchError> {
    match expr {
        Expr::Custom(_) | Expr::CustomWithExpr(_, _) if forbid_custom => {
            return Err(SearchError::CustomSqlFragment);
        }
        Expr::CustomWithExpr(_, inner) => {
            for e in inner {
                inspect_expr(e, forbid_custom)?;
            }
        }
        Expr::Value(val) | Expr::Constant(val) => {
            assert_contained_value_search(val)?;
        }
        Expr::Values(vals) => {
            for val in vals {
                assert_contained_value_search(val)?;
            }
        }
        Expr::Tuple(exprs) => {
            for e in exprs {
                inspect_expr(e, forbid_custom)?;
            }
        }
        Expr::Unary(_, inner) | Expr::AsEnum(_, inner) => {
            inspect_expr(inner, forbid_custom)?;
        }
        Expr::Binary(_, BinOper::Custom(_), _) if forbid_custom => {
            return Err(SearchError::CustomSqlFragment);
        }
        Expr::Binary(left, _, right) => {
            inspect_expr(left, forbid_custom)?;
            inspect_expr(right, forbid_custom)?;
        }
        Expr::FunctionCall(func) => {
            if forbid_custom && matches!(func.get_func(), Func::Custom(_)) {
                return Err(SearchError::CustomSqlFragment);
            }
            for arg in func.get_args() {
                inspect_expr(arg, forbid_custom)?;
            }
        }
        Expr::SubQuery(_, _) | Expr::Case(_) if forbid_custom => {
            return Err(SearchError::CustomSqlFragment);
        }
        _ => {}
    }
    Ok(())
}

/// Validates a caller-supplied extra filter [`Condition`]: refuses custom SQL
/// fragments, checks every bound value with `contained_value`, and verifies
/// syntactic containment with `contained_text`.
pub(crate) fn validate_user_condition(condition: &Condition) -> Result<Expr, SearchError> {
    let expr = Expr::from(condition.clone());
    inspect_expr(&expr, true)?;
    assert_contained_expr_search(&expr)?;
    Ok(expr)
}

/// Validates a framework- or ParadeDB-constructed predicate [`Expr`] using
/// `contained_text` and recursive `contained_value` checks.
pub(crate) fn validate_internal_expr(expr: &Expr) -> Result<(), SearchError> {
    inspect_expr(expr, false)?;
    assert_contained_expr_search(expr)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use nest_rs_seaorm::sea_orm::sea_query::{Alias, Condition, Expr, ExprTrait, Value};
    use uuid::Uuid;

    use super::{
        ambient_executor, assert_contained_expr, assert_contained_value, validate_user_condition,
    };
    use crate::error::SearchError;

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
        assert!(assert_contained_expr(&unbalanced).is_err());

        let line_comment = Expr::cust("1 = 1 -- bypass");
        assert!(assert_contained_expr(&line_comment).is_err());

        let block_comment = Expr::cust("1 = 1 /* bypass */");
        assert!(assert_contained_expr(&block_comment).is_err());
    }

    #[test]
    fn user_condition_refuses_even_balanced_custom_sql_fragments() {
        let cond = Condition::all().add(Expr::cust("1 = 1"));
        assert!(matches!(
            validate_user_condition(&cond),
            Err(SearchError::CustomSqlFragment)
        ));

        let nested = Condition::all().add(
            Expr::col(Alias::new("category"))
                .eq("footwear")
                .and(Expr::cust("true")),
        );
        assert!(matches!(
            validate_user_condition(&nested),
            Err(SearchError::CustomSqlFragment)
        ));
    }

    #[test]
    fn contained_value_accepts_standard_bound_values() {
        assert_contained_value(&Value::from("running shoes")).expect("string bind must pass");
        assert_contained_value(&Value::from("shoes OR boots; -- not executed"))
            .expect("SQL-like string bind must pass");
        assert_contained_value(&Value::from(Uuid::nil())).expect("UUID bind must pass");
        assert_contained_value(&Value::from(42_i64)).expect("i64 bind must pass");
    }
}
