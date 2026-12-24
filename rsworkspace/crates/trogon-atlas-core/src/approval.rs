//! Approval primitives shared by the server, which enforces them, and by its
//! clients, which check the same rule before they connect.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BypassReasonError {
    #[error("bypassing approval needs a reason")]
    Blank,
    #[error("approval bypass reason exceeds {} bytes", BypassReason::MAX_LEN)]
    TooLong,
}

/// Why someone landed a record that requires approval without an approver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BypassReason(String);

impl BypassReason {
    /// Longest reason in bytes, surrounding whitespace aside.
    pub const MAX_LEN: usize = 1024;

    /// # Errors
    ///
    /// When the reason is blank or longer than [`Self::MAX_LEN`] bytes.
    pub fn parse(raw: &str) -> Result<Self, BypassReasonError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(BypassReasonError::Blank);
        }
        if trimmed.len() > Self::MAX_LEN {
            return Err(BypassReasonError::TooLong);
        }
        Ok(Self(trimmed.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BypassReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_trimmed_bounded_and_required() {
        let longest = "x".repeat(BypassReason::MAX_LEN);
        assert_eq!(BypassReason::parse("  "), Err(BypassReasonError::Blank));
        assert_eq!(
            BypassReason::parse(&format!("{longest}x")),
            Err(BypassReasonError::TooLong)
        );
        assert_eq!(
            BypassReason::parse(&format!(" {longest} "))
                .unwrap()
                .as_str(),
            longest
        );
    }
}
