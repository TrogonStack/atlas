use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub(super) const ACTIVITY_PARTICIPATION: &[&str] =
    &["who ran", "carried out by", "performed by", "who performed"];

pub(super) fn normalize(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len() + 2);
    normalized.push(' ');
    for ch in text
        .nfd()
        .filter(|ch| !is_combining_mark(*ch))
        .flat_map(char::to_lowercase)
    {
        if ch.is_alphanumeric() || ch == '°' {
            normalized.push(ch);
        } else if !normalized.ends_with(' ') {
            normalized.push(' ');
        }
    }
    if !normalized.ends_with(' ') {
        normalized.push(' ');
    }
    normalized
}

pub(super) fn matches_keyword(normalized_text: &str, keyword: &str) -> bool {
    let spelling = normalize(keyword);
    let start = spelling.trim_end();
    if start.is_empty() {
        return false;
    }
    if normalized_text.match_indices(start).any(|(index, _)| {
        // Negated overlap describes disjoint intervals. A later positive occurrence can still match.
        if matches!(keyword, "overlap" | "overlaps" | "overlapping")
            && [" not", " no", " never", " non", " don t"]
                .iter()
                .any(|prefix| normalized_text[..index].ends_with(prefix))
        {
            return false;
        }
        let suffix = &normalized_text[index + start.len()..];
        suffix.starts_with(' ') || suffix.starts_with("s ") || suffix.starts_with("es ")
    }) {
        return true;
    }
    start
        .strip_suffix('y')
        .is_some_and(|stem| normalized_text.contains(&format!("{stem}ies ")))
}

pub(super) fn term_match(
    keywords: &'static [&'static str],
    normalized_text: &str,
) -> Option<&'static str> {
    keywords
        .iter()
        .copied()
        .find(|keyword| matches_keyword(normalized_text, keyword))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_catalog_keyword_wins_even_if_it_appears_later_in_the_description() {
        let text = normalize("Categories, then copies and street addresses.");
        assert_eq!(
            term_match(&["address", "copy", "category"], &text),
            Some("address")
        );
        assert_eq!(term_match(&["copy", "category"], &text), Some("copy"));
        assert_eq!(term_match(&["category"], &text), Some("category"));
    }

    #[test]
    fn punctuation_separates_tokens_and_plural_matching_respects_boundaries() {
        let text = normalize("Patiently checking BACK-to-BACK, data-portals and 20°C.");
        assert!(matches_keyword(&text, "data portal"));
        assert!(matches_keyword(&text, "back-to-back"));
        assert!(!matches_keyword(&text, "patient"));
        assert!(!matches_keyword(&text, "port"));
        assert!(!matches_keyword(&text, ""));
        assert!(matches_keyword(&text, "20°c"));
    }
}
