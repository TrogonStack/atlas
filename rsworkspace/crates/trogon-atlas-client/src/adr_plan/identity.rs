use std::fmt::Write as _;

use sha2::{Digest, Sha256};
use trogon_atlas_core::id_component::validate_id_component;

pub const MAX_RECORD_ID_BYTES: usize = 64;
const MAX_SLUG_BYTES: usize = 200;

/// A record identifier is usable when it is one or more ASCII digits, at
/// most [`MAX_RECORD_ID_BYTES`] long. Leading zeros are significant: `0007`
/// and `7` have different slugs. One plan still refuses both, because they
/// name the same number; see [`number_value`].
pub fn check_record_id(record_id: &str) -> Result<(), String> {
    if record_id.is_empty() {
        return Err("the identifier is empty".into());
    }
    if !record_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "identifier {record_id:?} is not made of ASCII digits only"
        ));
    }
    if record_id.len() > MAX_RECORD_ID_BYTES {
        return Err(format!(
            "identifier is {} bytes, above the {MAX_RECORD_ID_BYTES} byte limit",
            record_id.len()
        ));
    }
    Ok(())
}

/// The log name must itself be a valid slug component, so the Decision and
/// Document slug `{log}-{record_id}` is valid and cannot collide across
/// logs: a record id holds no `-`, so the last `-` always separates them.
pub fn check_log(log: &str) -> Result<(), String> {
    validate_id_component(log).map_err(|error| format!("log name {log:?} {error}"))?;
    if log.len() + 1 + MAX_RECORD_ID_BYTES > MAX_SLUG_BYTES {
        return Err(format!(
            "log name is {} bytes, above the {} byte limit that leaves room for a record id",
            log.len(),
            MAX_SLUG_BYTES - 1 - MAX_RECORD_ID_BYTES
        ));
    }
    Ok(())
}

/// The numeric value of a digit-only identifier, spelled without leading
/// zeros, so `7` and `0007` share one value. All zeros is `0`.
pub fn number_value(record_id: &str) -> &str {
    let trimmed = record_id.trim_start_matches('0');
    if trimmed.is_empty() && !record_id.is_empty() {
        "0"
    } else {
        trimmed
    }
}

pub fn record_slug(log: &str, record_id: &str) -> String {
    format!("{log}-{record_id}")
}

/// A lowercase hyphenated UUID derived from the owner and a position, never
/// from content, so an edited record keeps the same ids. The bytes come from
/// SHA-256, with the version nibble set to 8 (custom) and the RFC 4122
/// variant bits, so the value is never nil.
pub fn derived_uuid(purpose: &str, namespace: &str, slug: &str, index: usize) -> String {
    let mut hasher = Sha256::new();
    for part in [
        "trogonatlas.adr.plan/v1",
        purpose,
        namespace,
        slug,
        &index.to_string(),
    ] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    });
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

pub fn option_id(namespace: &str, slug: &str, index: usize) -> String {
    derived_uuid("option", namespace, slug, index)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn record_ids_are_digits_with_significant_zeros() {
        assert!(check_record_id("0007").is_ok());
        assert!(check_record_id("7").is_ok());
        assert_ne!(
            record_slug("platform", "0007"),
            record_slug("platform", "7")
        );
        for bad in ["", "7a", "-7", "1.2", " 7", "\u{663}"] {
            assert!(check_record_id(bad).is_err(), "{bad:?}");
        }
        assert!(check_record_id(&"1".repeat(MAX_RECORD_ID_BYTES)).is_ok());
        assert!(check_record_id(&"1".repeat(MAX_RECORD_ID_BYTES + 1)).is_err());
    }

    #[test]
    fn number_value_ignores_leading_zeros() {
        assert_eq!(number_value("0007"), "7");
        assert_eq!(number_value("7"), "7");
        assert_eq!(number_value("0010"), "10");
        assert_eq!(number_value("000"), "0");
        assert_eq!(number_value("0"), "0");
    }

    #[test]
    fn the_slug_passes_the_repository_slug_validation() {
        let slug = record_slug("platform", "0007");
        assert_eq!(slug, "platform-0007");
        assert!(validate_id_component(&slug).is_ok());
        let longest = "a".repeat(200 - 1 - MAX_RECORD_ID_BYTES);
        assert!(check_log(&longest).is_ok());
        assert!(
            validate_id_component(&record_slug(&longest, &"9".repeat(MAX_RECORD_ID_BYTES))).is_ok()
        );
        assert!(check_log(&format!("{longest}a")).is_err());
        for bad in ["", ".hidden", "a/b", "a b", ".."] {
            assert!(check_log(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn derived_uuids_are_stable_distinct_and_valid() {
        let a = option_id("ns", "platform-1", 0);
        assert_eq!(a, option_id("ns", "platform-1", 0));
        assert_ne!(a, option_id("ns", "platform-1", 1));
        assert_ne!(a, option_id("ns", "platform-2", 0));
        assert_ne!(a, option_id("other", "platform-1", 0));
        let parts: Vec<_> = a.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(a
            .bytes()
            .all(|b| b == b'-' || b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        assert_eq!(&a[14..15], "8");
        assert_ne!(a, "00000000-0000-0000-0000-000000000000");
    }
}
