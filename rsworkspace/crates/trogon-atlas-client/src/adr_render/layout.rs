use std::collections::BTreeMap;

use anyhow::Result;
use serde::Deserialize;
use trogon_atlas_core::id_component::validate_id_component;
use trogon_atlas_proto as pb;

use crate::{adr_plan::NativeStatus, failure::invalid_input};

pub const LAYOUT_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LayoutFile {
    version: u32,
    log: String,
    namespace: String,
    directory: String,
    #[serde(default)]
    revision_url: Option<String>,
    #[serde(default)]
    states: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    tag_fields: Vec<String>,
    #[serde(default)]
    complete: bool,
}

/// How one repository presents a decision log. It lives in that repository,
/// so writing the files and checking them always agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub log: String,
    pub namespace: String,
    /// Repository-relative directory that holds one folder per record.
    pub directory: String,
    revision_url: Option<RevisionUrl>,
    states: BTreeMap<&'static str, Vec<String>>,
    /// Tag prefixes that become fields of their own: with `category`, the tag
    /// `category:Platform` is written as `category: Platform`.
    pub tag_fields: Vec<String>,
    /// Every record of the log is in Atlas, so a folder without one is wrong
    /// instead of waiting to be loaded.
    pub complete: bool,
}

impl Layout {
    pub fn parse(text: &str) -> Result<Self> {
        let file: LayoutFile = serde_norway::from_str(text)
            .map_err(|e| invalid_input(format!("invalid ADR layout: {e}")))?;
        if file.version != LAYOUT_VERSION {
            crate::invalid_input!(
                "ADR layout version {} is not supported; expected {LAYOUT_VERSION}",
                file.version
            );
        }
        if file.log.trim().is_empty() {
            crate::invalid_input!("ADR layout: log must not be empty");
        }
        validate_id_component(&file.namespace)
            .map_err(|e| invalid_input(format!("ADR layout: namespace {e}")))?;
        for component in file.directory.split('/') {
            validate_id_component(component)
                .map_err(|e| invalid_input(format!("ADR layout: directory part {e}")))?;
        }
        for field in &file.tag_fields {
            if !is_field_name(field) || WRITTEN_FIELDS.contains(&field.as_str()) {
                crate::invalid_input!(
                    "ADR layout: {field:?} cannot be a tag field; use a lowercase name the front matter does not already have"
                );
            }
        }
        Ok(Self {
            log: file.log,
            namespace: file.namespace,
            directory: file.directory,
            revision_url: file.revision_url.map(RevisionUrl::parse).transpose()?,
            states: parse_states(file.states)?,
            tag_fields: file.tag_fields,
            complete: file.complete,
        })
    }

    /// Where a record's folder is, relative to the repository root.
    pub fn folder(&self, record_id: &str) -> String {
        format!("{}/{record_id}", self.directory)
    }

    pub fn revision_url(&self, record_id: &str, revision: u64) -> Option<String> {
        self.revision_url
            .as_ref()
            .map(|url| url.expand(record_id, revision))
    }

    /// The state to print. The native status always decides; the record's own
    /// label only picks among the names the layout lists for that status.
    pub fn state(&self, status: pb::DecisionStatus, label: Option<&str>) -> Result<String, String> {
        let status = STATUSES
            .into_iter()
            .find(|native| native.proto() == status)
            .ok_or_else(|| "it has no status".to_string())?
            .name();
        if self.states.is_empty() {
            return Ok(status.to_string());
        }
        let names = self
            .states
            .get(status)
            .ok_or_else(|| format!("the layout names no state for status {status}"))?;
        match label {
            None => Ok(names[0].clone()),
            Some(label) if names.iter().any(|name| name == label) => Ok(label.to_string()),
            Some(label) => Err(format!(
                "its label {label:?} is not a state the layout lists for status {status}"
            )),
        }
    }
}

const STATUSES: [NativeStatus; 6] = [
    NativeStatus::Proposed,
    NativeStatus::Accepted,
    NativeStatus::Rejected,
    NativeStatus::Superseded,
    NativeStatus::Withdrawn,
    NativeStatus::Deprecated,
];

const WRITTEN_FIELDS: [&str; 9] = [
    "id",
    "title",
    "revision",
    "state",
    "created",
    "decided",
    "deciders",
    "replaced_by",
    "tags",
];

fn is_field_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn parse_states(raw: BTreeMap<String, Vec<String>>) -> Result<BTreeMap<&'static str, Vec<String>>> {
    let mut states = BTreeMap::new();
    for (key, names) in raw {
        let Some(status) = STATUSES.into_iter().find(|status| status.name() == key) else {
            crate::invalid_input!("ADR layout: {key:?} is not a decision status");
        };
        if names.is_empty() || names.iter().any(|name| name.trim().is_empty()) {
            crate::invalid_input!("ADR layout: status {key} needs at least one state name");
        }
        states.insert(status.name(), names);
    }
    Ok(states)
}

/// Address of one revision, with `{revision}` and `{record_id}` filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RevisionUrl(String);

impl RevisionUrl {
    fn parse(template: String) -> Result<Self> {
        let rest = template
            .replace("{record_id}", "")
            .replace("{revision}", "");
        if !template.starts_with("https://")
            || !template.contains("{revision}")
            || rest.contains(|c: char| c.is_whitespace() || "{}<>()".contains(c))
        {
            crate::invalid_input!(
                "ADR layout: revision_url must be an https:// address with {{revision}}, and only {{record_id}} besides it"
            );
        }
        Ok(Self(template))
    }

    fn expand(&self, record_id: &str, revision: u64) -> String {
        self.0
            .replace("{record_id}", record_id)
            .replace("{revision}", &revision.to_string())
    }
}
