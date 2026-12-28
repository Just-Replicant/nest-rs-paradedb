//! Snippet highlight tag allowlist validation and HTML body escaping.
//!
//! Wire snippets only permit the exact balanced highlight tags `<b>`, `<mark>`,
//! `<em>`, and `<i>`. Every other `<`, `>`, and `&` character in the snippet
//! body is HTML-escaped before the response leaves the service.

use sea_orm_paradedb::search::SnippetOptions;

use crate::error::SearchError;

/// Allowlisted `(start_tag, end_tag)` pairs permitted on wire snippets.
pub const ALLOWED_SNIPPET_TAG_PAIRS: [(&str, &str); 4] = [
    ("<b>", "</b>"),
    ("<mark>", "</mark>"),
    ("<em>", "</em>"),
    ("<i>", "</i>"),
];

/// Default ParadeDB opening highlight tag when `SnippetOptions::start_tag` is `None`.
pub const DEFAULT_START_TAG: &str = "<b>";

/// Default ParadeDB closing highlight tag when `SnippetOptions::end_tag` is `None`.
pub const DEFAULT_END_TAG: &str = "</b>";

/// Validates `SnippetOptions` against core ParadeDB limits and the wire HTML tag allowlist.
///
/// Returns the resolved `(start_tag, end_tag)` pair that will be preserved by
/// [`sanitize_snippet`].
pub fn validate_snippet_options(opts: &SnippetOptions) -> Result<(String, String), SearchError> {
    opts.validate()
        .map_err(|err| SearchError::InvalidSnippetOptions(err.to_string()))?;

    let start = opts.start_tag.as_deref().unwrap_or(DEFAULT_START_TAG);
    let end = opts.end_tag.as_deref().unwrap_or(DEFAULT_END_TAG);

    if let Some((allowed_start, allowed_end)) = ALLOWED_SNIPPET_TAG_PAIRS
        .iter()
        .copied()
        .find(|&(s, _)| s == start)
    {
        if end == allowed_end {
            return Ok((allowed_start.to_owned(), allowed_end.to_owned()));
        }
        return Err(SearchError::DisallowedSnippetTag {
            tag: end.to_owned(),
        });
    }

    Err(SearchError::DisallowedSnippetTag {
        tag: start.to_owned(),
    })
}

/// HTML-escapes a raw ParadeDB snippet body while preserving balanced occurrences
/// of the configured allowlisted `start_tag` / `end_tag` pair.
///
/// Every other `&`, `<`, and `>` — including disallowed tags (`<script>`,
/// `<img ...>`), attributed tags (`<b onclick=...>`), other allowlisted tags
/// not configured on this query, and unbalanced/stray tags — is escaped to
/// `&amp;`, `&lt;`, and `&gt;`.
pub fn sanitize_snippet(raw: &str, start_tag: &str, end_tag: &str) -> Result<String, SearchError> {
    if !ALLOWED_SNIPPET_TAG_PAIRS
        .iter()
        .any(|&(s, e)| s == start_tag && e == end_tag)
    {
        return Err(SearchError::DisallowedSnippetTag {
            tag: format!("{start_tag}{end_tag}"),
        });
    }

    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    let mut inside_highlight = false;

    while !rest.is_empty() {
        if !inside_highlight && rest.starts_with(start_tag) {
            let after_start = &rest[start_tag.len()..];
            let next_end = after_start.find(end_tag);
            let next_start = after_start.find(start_tag);
            let has_matching_end = match (next_end, next_start) {
                (Some(end_pos), Some(start_pos)) => end_pos < start_pos,
                (Some(_), None) => true,
                (None, _) => false,
            };

            if has_matching_end {
                out.push_str(start_tag);
                inside_highlight = true;
                rest = after_start;
                continue;
            }
        } else if inside_highlight && rest.starts_with(end_tag) {
            out.push_str(end_tag);
            inside_highlight = false;
            rest = &rest[end_tag.len()..];
            continue;
        }

        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push(ch),
            }
            rest = chars.as_str();
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use sea_orm_paradedb::search::SnippetOptions;

    use super::{sanitize_snippet, validate_snippet_options};
    use crate::error::SearchError;

    #[test]
    fn default_options_resolve_to_bold_pair() {
        let (start, end) = validate_snippet_options(&SnippetOptions::default())
            .expect("default SnippetOptions must be valid");
        assert_eq!(start, "<b>");
        assert_eq!(end, "</b>");
    }

    #[test]
    fn all_four_allowlisted_pairs_pass_validation() {
        for (start, end) in [
            ("<b>", "</b>"),
            ("<mark>", "</mark>"),
            ("<em>", "</em>"),
            ("<i>", "</i>"),
        ] {
            let opts = SnippetOptions::default().start_tag(start).end_tag(end);
            let resolved = validate_snippet_options(&opts).expect("allowlisted pair must pass");
            assert_eq!(resolved, (start.to_owned(), end.to_owned()));
        }
    }

    #[test]
    fn disallowed_and_mismatched_tags_are_rejected() {
        let script = SnippetOptions::default()
            .start_tag("<script>")
            .end_tag("</script>");
        assert!(matches!(
            validate_snippet_options(&script),
            Err(SearchError::DisallowedSnippetTag { .. })
        ));

        let attributed = SnippetOptions::default()
            .start_tag("<b onclick='x'>")
            .end_tag("</b>");
        assert!(matches!(
            validate_snippet_options(&attributed),
            Err(SearchError::DisallowedSnippetTag { .. })
        ));

        let mismatched = SnippetOptions::default()
            .start_tag("<mark>")
            .end_tag("</b>");
        assert!(matches!(
            validate_snippet_options(&mismatched),
            Err(SearchError::DisallowedSnippetTag { .. })
        ));

        let half_custom = SnippetOptions::default().start_tag("<mark>");
        assert!(matches!(
            validate_snippet_options(&half_custom),
            Err(SearchError::DisallowedSnippetTag { .. })
        ));
    }

    #[test]
    fn sanitize_preserves_balanced_configured_tags_and_escapes_everything_else() {
        let raw = "<b>running</b> & <script>alert(1)</script> <b onclick=x>bad</b> <i>other</i>";
        let clean = sanitize_snippet(raw, "<b>", "</b>").expect("sanitize must succeed");
        assert_eq!(
            clean,
            "<b>running</b> &amp; &lt;script&gt;alert(1)&lt;/script&gt; &lt;b onclick=x&gt;bad&lt;/b&gt; &lt;i&gt;other&lt;/i&gt;"
        );
    }

    #[test]
    fn sanitize_escapes_unbalanced_start_and_end_tags() {
        assert_eq!(
            sanitize_snippet("hello <b>world", "<b>", "</b>").unwrap(),
            "hello &lt;b&gt;world"
        );
        assert_eq!(
            sanitize_snippet("hello </b>world", "<b>", "</b>").unwrap(),
            "hello &lt;/b&gt;world"
        );
        assert_eq!(
            sanitize_snippet("<b>outer <b>inner</b>", "<b>", "</b>").unwrap(),
            "&lt;b&gt;outer <b>inner</b>"
        );
    }

    #[test]
    fn sanitize_handles_mark_tags_and_unicode() {
        let raw = "café <mark>naïve</mark> & résumé > 5";
        let clean = sanitize_snippet(raw, "<mark>", "</mark>").unwrap();
        assert_eq!(clean, "café <mark>naïve</mark> &amp; résumé &gt; 5");
    }
}
