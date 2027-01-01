use std::path::{Path, PathBuf};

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

    /// Where the request of the record in `folder` goes.
    pub(super) fn file_in(folder: &str) -> String {
        format!("{folder}/{FILE}")
    }

    pub(super) fn render(&self) -> String {
        format!(
            "{HEADER}branch: {}\ndigest: {}\n",
            markdown::scalar(&self.branch),
            markdown::scalar(&self.digest.to_hex())
        )
    }

    /// The request in a record's folder, if it has one.
    pub fn read(folder: &Path) -> Result<Option<Self>> {
        let path = Self::path(folder)?;
        let Some(content) = files::read(&path)? else {
            return Ok(None);
        };
        String::from_utf8(content)
            .map_err(|e| invalid_input(e.to_string()))
            .and_then(|text| Self::parse(&text))
            .with_context(|| path.display().to_string())
            .map(Some)
    }

    /// Where a record's request goes, refused when something that is not a file
    /// is there. A caller with other files to write asks before the first one.
    pub fn path(folder: &Path) -> Result<PathBuf> {
        files::refuse_link(folder)?;
        let path = folder.join(FILE);
        files::refuse_link(&path)?;
        if path.is_dir() {
            crate::invalid_input!("{} is a directory", path.display());
        }
        Ok(path)
    }

    pub fn write(&self, folder: &Path) -> Result<()> {
        let path = Self::path(folder)?;
        files::replace(&path, self.render().as_bytes())
            .with_context(|| format!("writing {}", path.display()))
    }
}
