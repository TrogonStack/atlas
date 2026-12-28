use std::path::Path;

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize, Serializer};
use trogon_atlas_core::ContentHash;

use super::{files, markdown};
use crate::{branch::validate_branch_name, failure::invalid_input};

/// Kept in the record's folder, so two drafts of different records never
/// change the same file. The dot leaves it out of what a render compares.
const FILE: &str = ".approval.yaml";
const HEADER: &str = "# Written by `trogon-atlas adr render --request-approval`.
# Merging this file approves the Atlas branch below, as it was when this was written.
";

/// What merging a pull request approves: one Atlas branch, and the digest of
/// everything it would land.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct ApprovalRequest {
    pub branch: String,
    #[serde(serialize_with = "as_hex")]
    pub digest: ContentHash,
}

fn as_hex<S: Serializer>(digest: &ContentHash, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(digest)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestFile {
    branch: String,
    digest: String,
}

impl ApprovalRequest {
    pub fn new(branch: &str, digest: &str) -> Result<Self> {
        validate_branch_name(branch)?;
        let digest = digest
            .parse()
            .map_err(|e| invalid_input(format!("approval digest: {e}")))?;
        Ok(Self {
            branch: branch.to_string(),
            digest,
        })
    }

    fn parse(text: &str) -> Result<Self> {
        let file: RequestFile =
            serde_norway::from_str(text).map_err(|e| invalid_input(e.to_string()))?;
        Self::new(&file.branch, &file.digest)
    }

    fn render(&self) -> String {
        format!(
            "{HEADER}branch: {}\ndigest: {}\n",
            markdown::scalar(&self.branch),
            markdown::scalar(&self.digest.to_hex())
        )
    }

    /// The request in a record's folder, if it has one.
    pub fn read(folder: &Path) -> Result<Option<Self>> {
        let path = folder.join(FILE);
        files::refuse_link(&path)?;
        let Some(content) = files::read(&path)? else {
            return Ok(None);
        };
        String::from_utf8(content)
            .map_err(|e| invalid_input(e.to_string()))
            .and_then(|text| Self::parse(&text))
            .with_context(|| path.display().to_string())
            .map(Some)
    }

    /// Whether [`Self::write`] would refuse, for a caller that has other files
    /// to write first.
    pub fn refuse_unwritable(folder: &Path) -> Result<()> {
        files::refuse_link(folder)?;
        files::refuse_link(&folder.join(FILE))
    }

    pub fn write(&self, folder: &Path) -> Result<()> {
        Self::refuse_unwritable(folder)?;
        let path = folder.join(FILE);
        files::replace(&path, self.render().as_bytes())
            .with_context(|| format!("writing {}", path.display()))
    }
}
