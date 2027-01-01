use std::path::PathBuf;

use anyhow::{Context as _, Result};

use crate::{export, manifest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Stdout,
    Write,
    Check,
}

pub struct FileOutcome {
    pub path: PathBuf,
    pub original: String,
    pub canonical: String,
}

impl FileOutcome {
    pub fn changed(&self) -> bool {
        self.original != self.canonical
    }
}

pub fn canonicalize(text: &str, source: &str) -> Result<String> {
    let manifests = manifest::parse_str(text, source)?;
    let types = trogon_atlas_core::transcode::TranscodePool::builtin()?;
    let mut out = String::new();
    for (i, loaded) in manifests.iter().enumerate() {
        if i > 0 {
            out.push_str("---\n");
        }
        let (_, _, doc) = export::entity_to_manifest(&loaded.entity, &types)?;
        out.push_str(&serde_norway::to_string(&doc).context("rendering canonical YAML")?);
    }
    Ok(out)
}

const COMMENT_WOULD_BE_LOST: &str = "contains a YAML comment; canonical formatting has no slot \
                                     to keep it, so it would be silently dropped.";

/// [`canonicalize`], refused when it would lose a comment, unless the caller
/// accepts that.
pub fn format_text(text: &str, source: &str, drop_comments: bool) -> Result<String> {
    if let Some(line) = find_comment(text).filter(|_| !drop_comments) {
        crate::invalid_input!(
            "{source}:{line}: {COMMENT_WOULD_BE_LOST} Set drop_comments to format anyway."
        );
    }
    canonicalize(text, source)
}

pub fn format_paths(paths: &[PathBuf], force: bool) -> Result<Vec<FileOutcome>> {
    let files = manifest::collect_yaml_files(paths)?;
    let mut outcomes = Vec::with_capacity(files.len());
    for path in files {
        let original = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        if !force {
            if let Some(line) = find_comment(&original) {
                crate::invalid_input!(
                    "{}:{line}: {COMMENT_WOULD_BE_LOST} Rerun with --force to format \
                     anyway, or keep the file hand-formatted.",
                    path.display()
                );
            }
        }
        let canonical = canonicalize(&original, &path.display().to_string())?;
        outcomes.push(FileOutcome {
            path,
            original,
            canonical,
        });
    }
    Ok(outcomes)
}

/// The line of the first comment. Every `#` gets a marker and the YAML parser
/// decides: a marker missing from the parsed values was inside a comment.
/// Anything else that hides one counts as a comment too, so the mistake left
/// is a false refusal, never a dropped comment.
fn find_comment(text: &str) -> Option<usize> {
    let first = text.find('#')?;
    let line_at = |offset: usize| text[..offset].matches('\n').count() + 1;
    let mut marker = "mark".to_owned();
    while text.contains(&marker) {
        marker.push('k');
    }
    let mut marked = String::with_capacity(text.len());
    let mut offsets = Vec::new();
    for (offset, c) in text.char_indices() {
        marked.push(c);
        if c == '#' {
            marked.push_str(&marker);
            marked.push_str(&offsets.len().to_string());
            marked.push('x');
            offsets.push(offset);
        }
    }
    let Some(values) = parsed_values(&marked) else {
        // Text that is invalid without the markers too is the parser's error
        // to report, not a comment.
        return parsed_values(text).map(|_| line_at(first));
    };
    let kept: std::collections::HashSet<usize> = values
        .split(&marker)
        .skip(1)
        .filter_map(|rest| rest.split('x').next()?.parse().ok())
        .collect();
    offsets
        .iter()
        .enumerate()
        .find(|(index, _)| !kept.contains(index))
        .map(|(_, offset)| line_at(*offset))
}

/// Every value of every document in `text`, as JSON, or `None` when it is not
/// valid YAML.
fn parsed_values(text: &str) -> Option<String> {
    use serde::Deserialize as _;
    let mut values = String::new();
    for document in serde_norway::Deserializer::from_str(text) {
        values.push_str(&serde_json::Value::deserialize(document).ok()?.to_string());
    }
    Some(values)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn finds_leading_comment() {
        assert_eq!(find_comment("# hello\nkey: value\n"), Some(1));
    }

    #[test]
    fn finds_trailing_comment_after_whitespace() {
        assert_eq!(find_comment("key: value  # trailing\n"), Some(1));
    }

    #[test]
    fn ignores_hash_inside_double_quotes() {
        assert_eq!(find_comment("key: \"a # b\"\n"), None);
    }

    #[test]
    fn ignores_hash_inside_single_quotes() {
        assert_eq!(find_comment("key: 'a # b'\n"), None);
    }

    #[test]
    fn ignores_hash_not_preceded_by_whitespace() {
        assert_eq!(find_comment("key: http://example.com#fragment\n"), None);
    }

    #[test]
    fn handles_escaped_quote_inside_double_quoted_string() {
        assert_eq!(find_comment("key: \"a \\\" # b\"\n"), None);
    }

    #[test]
    fn handles_doubled_single_quote_inside_single_quoted_string() {
        assert_eq!(find_comment("key: 'it''s # fine'\n"), None);
    }

    #[test]
    fn finds_comment_after_apostrophe_in_plain_scalar() {
        assert_eq!(find_comment("title: Fan's account  # note\n"), Some(1));
    }

    #[test]
    fn ignores_hash_inside_quoted_list_item() {
        assert_eq!(find_comment("- 'a # b'\n- [\"c # d\"]\n"), None);
    }

    #[test]
    fn finds_a_comment_after_a_quote_in_a_block_scalar() {
        assert_eq!(find_comment("doc: |\n  \"\n# real comment\n"), Some(3));
        assert_eq!(find_comment("doc: >-\n  - 'tis\nkey: v # note\n"), Some(3));
    }

    #[test]
    fn finds_a_comment_after_a_quote_inside_a_plain_scalar() {
        assert_eq!(find_comment("title: rock -'n roll # note\n"), Some(1));
        assert_eq!(find_comment("title: it is\n  'tis\n# note\n"), Some(3));
    }

    #[test]
    fn ignores_hash_inside_a_block_scalar() {
        assert_eq!(
            find_comment("doc: |\n  # Heading\n\n  text # more\nkey: v\n"),
            None
        );
        assert_eq!(
            find_comment("doc: |\n  # Heading\n# real\nkey: v\n"),
            Some(3)
        );
    }

    #[test]
    fn finds_a_comment_in_a_later_document() {
        assert_eq!(find_comment("a: '#'\n---\nb: 1 # note\n"), Some(3));
    }

    #[test]
    fn leaves_invalid_yaml_to_the_parser() {
        assert_eq!(find_comment("a: [\n# note\n"), None);
    }

    #[test]
    fn reports_line_number_of_comment() {
        assert_eq!(find_comment("key: value\nother: value\n# here\n"), Some(3));
    }

    #[test]
    fn canonicalize_rejects_unknown_kind_like_parse_does() {
        let err = canonicalize(
            "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1\nkind: Widget\nmetadata: {namespace: a, name: b}\n",
            "t",
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("unknown kind"));
    }

    #[test]
    fn canonicalize_is_idempotent_and_sorts_keys() {
        let text = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { name: order.placed, namespace: shop }
spec: { title: Order placed }
";
        let once = canonicalize(text, "t").expect("canonicalize");
        let twice = canonicalize(&once, "t").expect("canonicalize again");
        assert_eq!(once, twice);
        assert!(once.find("apiVersion").unwrap() < once.find("kind").unwrap());
    }

    #[test]
    fn canonicalize_keeps_multi_document_order() {
        let text = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: shop, name: a }
spec: { title: A }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Command
metadata: { namespace: shop, name: b }
spec: { title: B }
";
        let out = canonicalize(text, "t").expect("canonicalize");
        assert_eq!(out.matches("---").count(), 1);
        assert!(out.find("kind: Event").unwrap() < out.find("kind: Command").unwrap());
    }
}
