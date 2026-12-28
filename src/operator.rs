//! Authorized operator helpers for ParadeDB index integrity verification.
//!
//! Keep `pdb.verify_index` behind an authorized operator route (for example
//! `#[authorize(Manage, entity::Entity)]`). Readiness probes stay on
//! `pdb.version_info()` via `ParadeDbHealth`.

use nest_rs_seaorm::ServiceError;
use nest_rs_seaorm::sea_orm::ConnectionTrait;
use sea_orm_paradedb::diagnostics::{self, VerifyIndexOptions};

use crate::dto::VerifyIndexReport;

/// Executes `pdb.verify_index` on `db` and maps the result into a serializable
/// [`VerifyIndexReport`].
///
/// - Empty or whitespace-only index names fail with `ServiceError::invalid`.
/// - Database errors fail closed with an opaque `ServiceError::internal` so
///   raw SQL or server error text is never returned on the wire.
pub async fn verify_index_report<C: ConnectionTrait>(
    db: &C,
    index: impl Into<String>,
    options: VerifyIndexOptions,
) -> Result<VerifyIndexReport, ServiceError> {
    let index_name = index.into();
    let trimmed = index_name.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(ServiceError::invalid(
            "paradedb index name must be non-empty without control characters",
        ));
    }

    let rows = diagnostics::verify_index(db, trimmed, options)
        .await
        .map_err(|_| ServiceError::internal("paradedb verify_index failed"))?;

    Ok(VerifyIndexReport::from_results(trimmed, rows))
}

#[cfg(test)]
mod tests {
    use sea_orm_paradedb::diagnostics::VerifyCheckResult;

    use crate::dto::{VerifyCheck, VerifyIndexReport};

    #[test]
    fn maps_verify_check_results_into_serializable_report() {
        let rows = vec![
            VerifyCheckResult {
                check_name: "segment_integrity".into(),
                passed: true,
                details: None,
            },
            VerifyCheckResult {
                check_name: "doc_count".into(),
                passed: false,
                details: Some("mismatch".into()),
            },
        ];

        let report = VerifyIndexReport::from_results("products_search_idx", rows);
        assert_eq!(report.index, "products_search_idx");
        assert!(!report.all_passed());
        assert_eq!(
            report.checks,
            vec![
                VerifyCheck {
                    check_name: "segment_integrity".into(),
                    passed: true,
                    details: None,
                },
                VerifyCheck {
                    check_name: "doc_count".into(),
                    passed: false,
                    details: Some("mismatch".into()),
                },
            ]
        );

        let json = serde_json::to_value(&report).expect("VerifyIndexReport serializes");
        assert_eq!(json["index"], "products_search_idx");
        assert_eq!(json["checks"][0]["passed"], true);
        assert_eq!(json["checks"][1]["details"], "mismatch");
    }

    #[tokio::test]
    async fn rejects_empty_or_whitespace_index_name() {
        let db = nest_rs_seaorm::sea_orm::DatabaseConnection::default();
        let err = super::verify_index_report(&db, "   ", Default::default())
            .await
            .expect_err("whitespace index name must fail");
        assert!(matches!(err, nest_rs_seaorm::ServiceError::Invalid { .. }));
        let ctrl_err = super::verify_index_report(&db, "idx\0name", Default::default())
            .await
            .expect_err("control chars in index name must fail");
        assert!(matches!(
            ctrl_err,
            nest_rs_seaorm::ServiceError::Invalid { .. }
        ));
    }

    #[test]
    fn all_passed_is_true_when_every_check_passes() {
        let report = VerifyIndexReport::from_results(
            "products_search_idx",
            vec![VerifyCheckResult {
                check_name: "heap_visibility".into(),
                passed: true,
                details: None,
            }],
        );
        assert!(report.all_passed());
    }
}
