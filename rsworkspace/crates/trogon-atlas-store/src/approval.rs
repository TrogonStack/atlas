use std::fmt;

use trogon_atlas_core::ContentHash;
use trogon_atlas_proto::{ChangesetApproval, ChangesetApprovalBypass};

use crate::error::{StoreError, StoreResult};

/// Why someone landed a record that requires approval without an approver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BypassReason(String);

impl BypassReason {
    pub const MAX_LEN: usize = 1024;

    /// # Errors
    ///
    /// `InvalidArgument` when the reason is blank or longer than
    /// [`Self::MAX_LEN`] bytes.
    pub fn parse(raw: &str) -> StoreResult<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(StoreError::InvalidArgument(
                "bypassing approval requires a reason".into(),
            ));
        }
        if trimmed.len() > Self::MAX_LEN {
            return Err(StoreError::InvalidArgument(format!(
                "approval bypass reason exceeds {} bytes",
                Self::MAX_LEN
            )));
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

/// How a changeset that lands records requiring approval was let through.
/// One value rather than two flags, so a bypass can never read as an approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LandingApproval {
    /// The author held the grant and named this digest of what lands.
    Approved { digest: ContentHash },
    /// The author's policy let it land without an approver.
    Bypassed {
        digest: ContentHash,
        reason: BypassReason,
    },
}

impl LandingApproval {
    #[must_use]
    pub fn digest(&self) -> ContentHash {
        match self {
            Self::Approved { digest } | Self::Bypassed { digest, .. } => *digest,
        }
    }

    #[must_use]
    pub fn bypass_reason(&self) -> Option<&BypassReason> {
        match self {
            Self::Approved { .. } => None,
            Self::Bypassed { reason, .. } => Some(reason),
        }
    }

    /// The two wire fields of a changeset, at most one of them set.
    #[must_use]
    pub fn to_proto(
        approval: Option<&Self>,
    ) -> (Option<ChangesetApproval>, Option<ChangesetApprovalBypass>) {
        match approval {
            None => (None, None),
            Some(Self::Approved { digest }) => (
                Some(ChangesetApproval {
                    digest: digest.to_hex(),
                }),
                None,
            ),
            Some(Self::Bypassed { digest, reason }) => (
                None,
                Some(ChangesetApprovalBypass {
                    digest: digest.to_hex(),
                    reason: reason.as_str().to_owned(),
                }),
            ),
        }
    }

    /// # Errors
    ///
    /// `Backend` when the stored fields are malformed or both are set.
    pub fn from_proto(
        approval: Option<ChangesetApproval>,
        bypass: Option<ChangesetApprovalBypass>,
    ) -> StoreResult<Option<Self>> {
        let corrupt = |e: String| StoreError::Backend(format!("decode changeset approval: {e}"));
        let digest = |raw: &str| {
            raw.parse::<ContentHash>()
                .map_err(|e| corrupt(e.to_string()))
        };
        match (approval, bypass) {
            (None, None) => Ok(None),
            (Some(approval), None) => Ok(Some(Self::Approved {
                digest: digest(&approval.digest)?,
            })),
            (None, Some(bypass)) => Ok(Some(Self::Bypassed {
                digest: digest(&bypass.digest)?,
                reason: BypassReason::parse(&bypass.reason).map_err(|e| corrupt(e.to_string()))?,
            })),
            (Some(_), Some(_)) => Err(corrupt("both approved and bypassed".into())),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_trimmed_bounded_and_required() {
        assert!(BypassReason::parse("  ").is_err());
        assert!(BypassReason::parse(&"x".repeat(BypassReason::MAX_LEN + 1)).is_err());
        assert_eq!(
            BypassReason::parse(" bulk load ").unwrap().as_str(),
            "bulk load"
        );
    }

    #[test]
    fn each_shape_round_trips_and_both_at_once_is_corrupt() {
        let digest = ContentHash::from_bytes([3; 32]);
        for approval in [
            None,
            Some(LandingApproval::Approved { digest }),
            Some(LandingApproval::Bypassed {
                digest,
                reason: BypassReason::parse("bulk load").unwrap(),
            }),
        ] {
            let (approved, bypassed) = LandingApproval::to_proto(approval.as_ref());
            assert!(approved.is_none() || bypassed.is_none());
            assert_eq!(
                LandingApproval::from_proto(approved, bypassed).unwrap(),
                approval
            );
        }
        let (approved, _) = LandingApproval::to_proto(Some(&LandingApproval::Approved { digest }));
        let bypassed = Some(ChangesetApprovalBypass {
            digest: digest.to_hex(),
            reason: "bulk load".into(),
        });
        assert!(LandingApproval::from_proto(approved, bypassed).is_err());
    }
}
