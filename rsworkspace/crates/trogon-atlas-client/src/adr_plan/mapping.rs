use std::collections::BTreeMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use trogon_atlas_core::id_component::validate_id_component;
use trogon_atlas_proto as pb;

use crate::failure::invalid_input;

pub const MAPPING_VERSION: u32 = 1;

/// Reviewer inputs kept beside the source. Everything the Markdown cannot
/// say lives here, and a later run reuses it.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    pub version: u32,
    /// Logical repository name for the source `CodeRefAnnotation`. Defaults
    /// to the log name.
    #[serde(default)]
    pub repo: Option<String>,
    /// Default subjects for every record of the log.
    #[serde(default)]
    pub subjects: Vec<SubjectInput>,
    #[serde(default)]
    pub records: BTreeMap<String, RecordInput>,
    /// Name as written in the source (deciders, consulted and informed), to
    /// a Person or Team.
    #[serde(default)]
    pub people: BTreeMap<String, PersonInput>,
    /// Record identifier as written in a link, to a Decision that already
    /// exists outside this plan.
    #[serde(default)]
    pub external_records: BTreeMap<String, ExactId>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct RecordInput {
    #[serde(default)]
    pub subjects: Option<Vec<SubjectInput>>,
    /// Native status chosen by the reviewer: proposed, accepted, rejected,
    /// superseded, withdrawn or deprecated.
    #[serde(default)]
    pub status: Option<String>,
    /// One-based consequence position to `benefit`, `cost`, `risk` or
    /// `neutral`.
    #[serde(default)]
    pub consequences: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SubjectInput {
    pub kind: String,
    pub namespace: String,
    pub slug: String,
    pub version: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ExactId {
    pub namespace: String,
    pub slug: String,
    pub version: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PersonInput {
    #[serde(default)]
    pub person: Option<ExactId>,
    #[serde(default)]
    pub team: Option<ExactId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeStatus {
    Proposed,
    Accepted,
    Rejected,
    Superseded,
    Withdrawn,
    Deprecated,
}

impl NativeStatus {
    /// Exact, case-insensitive label match.
    pub fn from_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "proposed" | "draft" => Some(Self::Proposed),
            "accepted" => Some(Self::Accepted),
            "rejected" => Some(Self::Rejected),
            "superseded" => Some(Self::Superseded),
            "withdrawn" => Some(Self::Withdrawn),
            "deprecated" => Some(Self::Deprecated),
            _ => None,
        }
    }

    pub fn proto(self) -> pb::DecisionStatus {
        match self {
            Self::Proposed => pb::DecisionStatus::Proposed,
            Self::Accepted => pb::DecisionStatus::Accepted,
            Self::Rejected => pb::DecisionStatus::Rejected,
            Self::Superseded => pb::DecisionStatus::Superseded,
            Self::Withdrawn => pb::DecisionStatus::Withdrawn,
            Self::Deprecated => pb::DecisionStatus::Deprecated,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Superseded => "superseded",
            Self::Withdrawn => "withdrawn",
            Self::Deprecated => "deprecated",
        }
    }

    pub fn adopted(self) -> bool {
        matches!(self, Self::Accepted | Self::Superseded | Self::Deprecated)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsequenceKind {
    Benefit,
    Cost,
    Risk,
    Neutral,
}

impl ConsequenceKind {
    pub fn from_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "benefit" => Some(Self::Benefit),
            "cost" => Some(Self::Cost),
            "risk" => Some(Self::Risk),
            "neutral" => Some(Self::Neutral),
            _ => None,
        }
    }

    pub fn proto(self) -> pb::decision_consequence::Kind {
        match self {
            Self::Benefit => pb::decision_consequence::Kind::Benefit,
            Self::Cost => pb::decision_consequence::Kind::Cost,
            Self::Risk => pb::decision_consequence::Kind::Risk,
            Self::Neutral => pb::decision_consequence::Kind::Neutral,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Benefit => "benefit",
            Self::Cost => "cost",
            Self::Risk => "risk",
            Self::Neutral => "neutral",
        }
    }
}

impl ExactId {
    pub fn to_id(&self, what: &str) -> Result<pb::Id> {
        for (name, value) in [("namespace", &self.namespace), ("slug", &self.slug)] {
            validate_id_component(value)
                .map_err(|error| invalid_input(format!("{what}: {name} {value:?} {error}")))?;
        }
        if self.version == 0 {
            return Err(invalid_input(format!("{what}: version must be positive")));
        }
        Ok(pb::Id {
            namespace: self.namespace.clone(),
            slug: self.slug.clone(),
            version: self.version,
        })
    }
}

impl SubjectInput {
    pub fn to_subject(&self, what: &str) -> Result<pb::CatalogSubject> {
        let kind = pb::canonical::parse_kind(&self.kind)
            .filter(|kind| *kind != pb::EntityKind::Unspecified)
            .ok_or_else(|| invalid_input(format!("{what}: unknown entity kind {:?}", self.kind)))?;
        let id = ExactId {
            namespace: self.namespace.clone(),
            slug: self.slug.clone(),
            version: self.version,
        }
        .to_id(what)?;
        Ok(pb::CatalogSubject {
            selection: Some(pb::catalog_subject::Selection::Entity(pb::EntityRef {
                kind: kind as i32,
                id: Some(id),
            })),
        })
    }
}

impl PersonInput {
    pub fn to_maker(&self, what: &str) -> Result<pb::decision_maker::Assignee> {
        match (&self.person, &self.team) {
            (Some(person), None) => Ok(pb::decision_maker::Assignee::Person(pb::PersonRef {
                id: Some(person.to_id(what)?),
            })),
            (None, Some(team)) => Ok(pb::decision_maker::Assignee::Team(pb::TeamRef {
                id: Some(team.to_id(what)?),
            })),
            _ => Err(invalid_input(format!(
                "{what}: name exactly one of person or team"
            ))),
        }
    }
}

impl PersonInput {
    pub fn to_participant(&self, what: &str) -> Result<pb::record_participant::Assignee> {
        Ok(match self.to_maker(what)? {
            pb::decision_maker::Assignee::Person(person) => {
                pb::record_participant::Assignee::Person(person)
            }
            pb::decision_maker::Assignee::Team(team) => {
                pb::record_participant::Assignee::Team(team)
            }
        })
    }
}

fn check_subjects(subjects: &[SubjectInput], what: &str) -> Result<()> {
    let mut seen = Vec::new();
    for subject in subjects {
        let selection = subject.to_subject(what)?;
        if seen.contains(&selection) {
            return Err(invalid_input(format!("{what}: duplicate subject")));
        }
        seen.push(selection);
    }
    Ok(())
}

impl Mapping {
    pub fn empty() -> Self {
        Self {
            version: MAPPING_VERSION,
            repo: None,
            subjects: Vec::new(),
            records: BTreeMap::new(),
            people: BTreeMap::new(),
            external_records: BTreeMap::new(),
        }
    }

    /// Parse and fully validate the YAML text. Blank text is an empty
    /// mapping, so a log with no reviewer input needs no file.
    pub fn parse(text: &str) -> Result<Self> {
        if text.trim().is_empty() {
            return Ok(Self::empty());
        }
        let mapping: Self = serde_norway::from_str(text)
            .map_err(|error| invalid_input(format!("invalid mapping file: {error}")))?;
        mapping.validate()?;
        Ok(mapping)
    }

    pub fn validate(&self) -> Result<()> {
        if self.version != MAPPING_VERSION {
            return Err(invalid_input(format!(
                "unsupported mapping version {}; this planner reads version {MAPPING_VERSION}",
                self.version
            )));
        }
        if self
            .repo
            .as_deref()
            .is_some_and(|repo| repo.trim().is_empty())
        {
            return Err(invalid_input("mapping repo must not be blank"));
        }
        check_subjects(&self.subjects, "mapping subjects")?;
        for (record, input) in &self.records {
            let what = format!("mapping records[{record:?}]");
            if let Some(subjects) = &input.subjects {
                if subjects.is_empty() {
                    return Err(invalid_input(format!("{what}: subjects must not be empty")));
                }
                check_subjects(subjects, &what)?;
            }
            if let Some(status) = &input.status {
                if NativeStatus::from_label(status).is_none() {
                    return Err(invalid_input(format!(
                        "{what}: status {status:?} is not one of proposed, accepted, rejected, superseded, withdrawn, deprecated"
                    )));
                }
            }
            for (position, kind) in &input.consequences {
                if position.parse::<usize>().ok().is_none_or(|n| n == 0) {
                    return Err(invalid_input(format!(
                        "{what}: consequence position {position:?} is not a positive integer"
                    )));
                }
                if ConsequenceKind::from_label(kind).is_none() {
                    return Err(invalid_input(format!(
                        "{what}: consequence kind {kind:?} is not one of benefit, cost, risk, neutral"
                    )));
                }
            }
        }
        for (name, person) in &self.people {
            person.to_maker(&format!("mapping people[{name:?}]"))?;
        }
        for (key, id) in &self.external_records {
            id.to_id(&format!("mapping external_records[{key:?}]"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const FULL: &str = r#"
version: 1
repo: platform-docs
subjects:
  - {kind: component, namespace: platform, slug: api, version: 1}
records:
  "0007":
    status: accepted
    subjects:
      - {kind: event, namespace: platform, slug: receipt, version: 2}
    consequences: {"1": benefit, "2": cost, "3": risk, "4": neutral}
people:
  Ada Lovelace: {person: {namespace: people, slug: ada, version: 1}}
  Platform Team: {team: {namespace: people, slug: platform, version: 1}}
external_records:
  "0003": {namespace: platform-decisions, slug: platform-0003, version: 1}
"#;

    #[test]
    fn parses_the_full_schema() {
        let mapping = Mapping::parse(FULL).unwrap();
        assert_eq!(mapping.repo.as_deref(), Some("platform-docs"));
        assert_eq!(mapping.records["0007"].consequences.len(), 4);
        assert_eq!(
            ConsequenceKind::from_label(&mapping.records["0007"].consequences["4"]),
            Some(ConsequenceKind::Neutral)
        );
        assert_eq!(mapping.people.len(), 2);
        assert_eq!(mapping.external_records["0003"].version, 1);
    }

    #[test]
    fn unquoted_numeric_record_keys_keep_their_leading_zeros() {
        let mapping =
            Mapping::parse("version: 1\nrecords:\n  0007:\n    status: accepted\n").unwrap();
        assert!(mapping.records.contains_key("0007"));
    }

    #[test]
    fn blank_text_is_an_empty_mapping() {
        assert_eq!(Mapping::parse("  \n").unwrap(), Mapping::empty());
    }

    #[test]
    fn rejects_bad_mappings() {
        for (text, needle) in [
            ("version: 2\n", "unsupported mapping version"),
            ("records: {}\n", "invalid mapping file"),
            ("version: 1\nsurprise: 1\n", "invalid mapping file"),
            (
                "version: 1\nsubjects: [{kind: nothing, namespace: a, slug: b, version: 1}]\n",
                "unknown entity kind",
            ),
            (
                "version: 1\nsubjects: [{kind: event, namespace: a, slug: b, version: 0}]\n",
                "version must be positive",
            ),
            (
                "version: 1\nsubjects: [{kind: event, namespace: a/b, slug: b, version: 1}]\n",
                "namespace",
            ),
            (
                "version: 1\nsubjects: [{kind: event, namespace: a, slug: b, version: 1}, {kind: event, namespace: a, slug: b, version: 1}]\n",
                "duplicate subject",
            ),
            (
                "version: 1\nrecords: {\"1\": {status: obsolete}}\n",
                "not one of proposed",
            ),
            (
                "version: 1\nrecords: {\"1\": {consequences: {\"0\": cost}}}\n",
                "positive integer",
            ),
            (
                "version: 1\nrecords: {\"1\": {consequences: {\"1\": mixed}}}\n",
                "not one of benefit",
            ),
            (
                "version: 1\nrecords: {\"1\": {subjects: []}}\n",
                "must not be empty",
            ),
            (
                "version: 1\npeople: {Ada: {}}\n",
                "exactly one of person or team",
            ),
            (
                "version: 1\npeople: {Ada: {person: {namespace: a, slug: b, version: 1}, team: {namespace: a, slug: b, version: 1}}}\n",
                "exactly one of person or team",
            ),
            (
                "version: 1\nexternal_records: {\"3\": {namespace: a, slug: \"\", version: 1}}\n",
                "slug",
            ),
        ] {
            let error = Mapping::parse(text).unwrap_err().to_string();
            assert!(error.contains(needle), "{text}: {error}");
        }
    }

    #[test]
    fn status_labels_match_exactly_and_ignore_case() {
        for (label, expected) in [
            ("Proposed", Some(NativeStatus::Proposed)),
            ("DRAFT", Some(NativeStatus::Proposed)),
            ("accepted", Some(NativeStatus::Accepted)),
            ("Rejected", Some(NativeStatus::Rejected)),
            ("superseded", Some(NativeStatus::Superseded)),
            ("Withdrawn", Some(NativeStatus::Withdrawn)),
            ("Deprecated", Some(NativeStatus::Deprecated)),
            ("obsolete", None),
            ("accepted (2024)", None),
            ("", None),
        ] {
            assert_eq!(NativeStatus::from_label(label), expected, "{label}");
        }
    }
}
