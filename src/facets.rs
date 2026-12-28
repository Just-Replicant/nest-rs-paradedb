//! Mapping ParadeDB `pdb.agg` terms window JSON into wire `FacetResult` DTOs.

use serde::Deserialize;
use serde_json::Value as JsonValue;

use crate::dto::{FacetBucket, FacetResult};
use crate::error::SearchError;

/// Minimum bucket count permitted on `with_terms_facet`.
pub const MIN_FACET_SIZE: u32 = 1;

/// Maximum bucket count permitted on `with_terms_facet`.
pub const MAX_FACET_SIZE: u32 = 50;

#[derive(Debug, Deserialize)]
struct RawTermsAgg {
    #[serde(default)]
    buckets: Vec<RawTermsBucket>,
    #[serde(default)]
    sum_other_doc_count: u64,
}

#[derive(Debug, Deserialize)]
struct RawTermsBucket {
    key: JsonValue,
    doc_count: u64,
}

/// Validates that a requested terms-facet bucket size lies within `1..=50`.
pub(crate) fn validate_facet_size(size: u32) -> Result<(), SearchError> {
    if (MIN_FACET_SIZE..=MAX_FACET_SIZE).contains(&size) {
        Ok(())
    } else {
        Err(SearchError::InvalidFacetSize { size })
    }
}

/// Maps a `pdb.agg` terms aggregation JSON object into a wire [`FacetResult`].
///
/// String, numeric, and boolean `key` values are stringified without extra JSON
/// quotes. Internal keys such as `doc_count_error_upper_bound` are ignored so
/// they stay off the wire.
pub fn parse_terms_facet(field: &str, raw: &JsonValue) -> Result<FacetResult, SearchError> {
    let parsed: RawTermsAgg = serde_json::from_value(raw.clone())
        .map_err(|err| SearchError::InvalidFacetPayload(err.to_string()))?;

    let mut buckets = Vec::with_capacity(parsed.buckets.len());
    for bucket in parsed.buckets {
        let value = stringify_facet_key(&bucket.key)?;
        buckets.push(FacetBucket {
            value,
            count: bucket.doc_count,
        });
    }

    Ok(FacetResult {
        field: field.to_owned(),
        buckets,
        sum_other_doc_count: parsed.sum_other_doc_count,
    })
}

fn stringify_facet_key(key: &JsonValue) -> Result<String, SearchError> {
    match key {
        JsonValue::String(s) => Ok(s.clone()),
        JsonValue::Number(n) => Ok(n.to_string()),
        JsonValue::Bool(b) => Ok(b.to_string()),
        other => Err(SearchError::InvalidFacetPayload(format!(
            "unsupported terms facet key type: {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{parse_terms_facet, validate_facet_size};
    use crate::dto::{FacetBucket, FacetResult};
    use crate::error::SearchError;

    #[test]
    fn maps_string_and_numeric_keys_and_ignores_internal_fields() {
        let payload = json!({
            "buckets": [
                { "key": "footwear", "doc_count": 12 },
                { "key": 4, "doc_count": 3 },
                { "key": 2.5, "doc_count": 1 },
                { "key": true, "doc_count": 7 }
            ],
            "doc_count_error_upper_bound": 0,
            "sum_other_doc_count": 1
        });

        let result = parse_terms_facet("category", &payload).expect("valid terms agg JSON");
        assert_eq!(
            result,
            FacetResult {
                field: "category".into(),
                buckets: vec![
                    FacetBucket {
                        value: "footwear".into(),
                        count: 12
                    },
                    FacetBucket {
                        value: "4".into(),
                        count: 3
                    },
                    FacetBucket {
                        value: "2.5".into(),
                        count: 1
                    },
                    FacetBucket {
                        value: "true".into(),
                        count: 7
                    },
                ],
                sum_other_doc_count: 1,
            }
        );
    }

    #[test]
    fn rejects_non_scalar_keys_and_invalid_sizes() {
        let bad = json!({ "buckets": [{ "key": {"nested": 1}, "doc_count": 1 }] });
        assert!(matches!(
            parse_terms_facet("category", &bad),
            Err(SearchError::InvalidFacetPayload(_))
        ));
        assert!(validate_facet_size(1).is_ok());
        assert!(validate_facet_size(50).is_ok());
        assert!(matches!(
            validate_facet_size(0),
            Err(SearchError::InvalidFacetSize { size: 0 })
        ));
        assert!(matches!(
            validate_facet_size(51),
            Err(SearchError::InvalidFacetSize { size: 51 })
        ));
    }
}
