use trogon_atlas_core::{BypassReason, ContentHash};
use trogon_atlas_proto::{ChangesetApproval, ChangesetApprovalBypass};

use crate::error::{StoreError, StoreResult};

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
