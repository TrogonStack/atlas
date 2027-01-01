//! Tool profiles: named task scopes that narrow the tools an MCP session is
//! offered and may call. A profile is derived from each tool's registry
//! annotations and its policy row's area, never from a hand-kept tool list,
//! so a new tool joins the profiles its area and effect imply.

use std::{fmt, str::FromStr};

use rmcp::model::Tool;

use crate::server::{policy_for, ToolArea};

pub const PROFILE_HEADER: &str = "x-trogon-atlas-profile";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ToolProfile {
    Authoring,
    Repair,
    Review,
    SourceIntegration,
    ReadOnly,
    EventModeling,
    Glossary,
    Decisions,
}

impl ToolProfile {
    pub const ALL: &'static [ToolProfile] = &[
        ToolProfile::Authoring,
        ToolProfile::Repair,
        ToolProfile::Review,
        ToolProfile::SourceIntegration,
        ToolProfile::ReadOnly,
        ToolProfile::EventModeling,
        ToolProfile::Glossary,
        ToolProfile::Decisions,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ToolProfile::Authoring => "authoring",
            ToolProfile::Repair => "repair",
            ToolProfile::Review => "review",
            ToolProfile::SourceIntegration => "source-integration",
            ToolProfile::ReadOnly => "read-only",
            ToolProfile::EventModeling => "event-modeling",
            ToolProfile::Glossary => "glossary",
            ToolProfile::Decisions => "decisions",
        }
    }

    /// Whether this profile offers `tool`. A tool without a policy row is in
    /// no profile, so an incomplete registry hides a tool instead of
    /// exposing it.
    pub fn admits(self, tool: &Tool) -> bool {
        policy_for(&tool.name)
            .is_some_and(|policy| self.admits_shape(policy.area, ToolEffect::of(tool)))
    }

    fn admits_shape(self, area: ToolArea, effect: ToolEffect) -> bool {
        use ToolArea::{Administration, Branch, Discovery, Source};
        let reads_the_model =
            effect == ToolEffect::Read && (area.is_model() || matches!(area, Discovery | Branch));
        let changes_the_model = area.is_model() || area == Branch;
        let authors = reads_the_model || (effect == ToolEffect::Write && changes_the_model);
        match self {
            ToolProfile::ReadOnly => effect == ToolEffect::Read && area != Administration,
            ToolProfile::Review => reads_the_model,
            ToolProfile::Authoring => authors,
            ToolProfile::Repair => {
                authors || (effect == ToolEffect::Destructive && changes_the_model)
            }
            ToolProfile::SourceIntegration => {
                area == Source
                    || (effect == ToolEffect::Read && (area.is_model() || area == Discovery))
            }
            ToolProfile::EventModeling => authors && in_focus(area, ToolArea::EventModel),
            ToolProfile::Glossary => authors && in_focus(area, ToolArea::Glossary),
            ToolProfile::Decisions => authors && in_focus(area, ToolArea::Decision),
        }
    }
}

/// Whether `area` is the one a focused profile is for, or one every authoring
/// task needs.
fn in_focus(area: ToolArea, focus: ToolArea) -> bool {
    use ToolArea::{Branch, Discovery, Entity};
    area == focus || matches!(area, Discovery | Entity | Branch)
}

impl fmt::Display for ToolProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown tool profile `{given}`; expected one of: {}", ToolProfile::ALL.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(", "))]
pub struct UnknownProfile {
    pub given: String,
}

impl FromStr for ToolProfile {
    type Err = UnknownProfile;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let given = s.trim();
        ToolProfile::ALL
            .iter()
            .copied()
            .find(|profile| profile.as_str() == given)
            .ok_or_else(|| UnknownProfile {
                given: given.to_owned(),
            })
    }
}

/// What a tool does to the model, read from its registry annotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolEffect {
    Read,
    Write,
    Destructive,
}

impl ToolEffect {
    pub fn of(tool: &Tool) -> Self {
        let annotations = tool.annotations.as_ref();
        if annotations.and_then(|a| a.read_only_hint).unwrap_or(false) {
            Self::Read
        } else if annotations.is_some_and(rmcp::model::ToolAnnotations::is_destructive) {
            Self::Destructive
        } else {
            Self::Write
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Destructive => "destructive",
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::server::{McpServer, TOOL_POLICIES};

    fn tool(name: &str) -> Tool {
        McpServer::registered_tools()
            .into_iter()
            .find(|t| t.name == name)
            .unwrap()
    }

    #[test]
    fn every_profile_name_round_trips() {
        for &profile in ToolProfile::ALL {
            assert_eq!(profile.as_str().parse::<ToolProfile>(), Ok(profile));
        }
    }

    #[test]
    fn an_unknown_profile_names_the_known_ones() {
        let err = "everything".parse::<ToolProfile>().unwrap_err();
        assert_eq!(err.given, "everything");
        assert!(err.to_string().contains("source-integration"), "{err}");
    }

    #[test]
    fn every_tool_outside_administration_has_a_profile_home() {
        for tool in McpServer::registered_tools() {
            let area = policy_for(&tool.name).unwrap().area;
            let homes = ToolProfile::ALL.iter().filter(|p| p.admits(&tool)).count();
            if area == ToolArea::Administration {
                assert_eq!(
                    homes, 0,
                    "{} is administration but has a profile",
                    tool.name
                );
            } else {
                assert!(homes > 0, "{} belongs to no profile", tool.name);
            }
        }
        assert!(TOOL_POLICIES
            .iter()
            .any(|p| p.area == ToolArea::Administration));
    }

    #[test]
    fn read_only_and_review_profiles_offer_no_mutation() {
        for tool in McpServer::registered_tools() {
            for profile in [ToolProfile::ReadOnly, ToolProfile::Review] {
                if profile.admits(&tool) {
                    assert_eq!(
                        ToolEffect::of(&tool),
                        ToolEffect::Read,
                        "{profile} offers {}",
                        tool.name
                    );
                }
            }
        }
    }

    #[test]
    fn profiles_keep_to_their_task() {
        assert!(ToolProfile::Authoring.admits(&tool("apply_manifests")));
        assert!(!ToolProfile::Authoring.admits(&tool("prune_manifests")));
        assert!(ToolProfile::Repair.admits(&tool("prune_manifests")));
        assert!(!ToolProfile::Authoring.admits(&tool("delete_entity")));
        assert!(ToolProfile::Repair.admits(&tool("delete_entity")));
        assert!(ToolProfile::Repair.admits(&tool("retarget_references")));
        assert!(ToolProfile::Repair.admits(&tool("merge_branch")));
        assert!(!ToolProfile::Authoring.admits(&tool("merge_branch")));
        assert!(!ToolProfile::Repair.admits(&tool("apply_source_run")));
        assert!(ToolProfile::SourceIntegration.admits(&tool("apply_source_run")));
        assert!(!ToolProfile::SourceIntegration.admits(&tool("put_entity")));
        assert!(ToolProfile::Review.admits(&tool("diff_branch")));
        assert!(!ToolProfile::Review.admits(&tool("list_source_runs")));
        assert!(ToolProfile::ReadOnly.admits(&tool("list_source_runs")));
        for &profile in ToolProfile::ALL {
            assert!(!profile.admits(&tool("delete_by_query")), "{profile}");
            assert!(profile.admits(&tool("who_am_i")), "{profile}");
        }
    }

    const FOCUSED: [ToolProfile; 3] = [
        ToolProfile::EventModeling,
        ToolProfile::Glossary,
        ToolProfile::Decisions,
    ];

    /// An agent picks worse from a longer list, so a focused profile that
    /// outgrows this needs its tools moved to a narrower area.
    const FOCUSED_TOOL_BUDGET: usize = 35;

    #[test]
    fn focused_profiles_stay_small_and_within_authoring() {
        for profile in FOCUSED {
            let offered: Vec<Tool> = McpServer::registered_tools()
                .into_iter()
                .filter(|t| profile.admits(t))
                .collect();
            assert!(
                offered.len() <= FOCUSED_TOOL_BUDGET,
                "{profile} offers {} tools",
                offered.len()
            );
            for tool in offered {
                assert!(
                    ToolProfile::Authoring.admits(&tool),
                    "{profile} offers {}, which authoring does not",
                    tool.name
                );
            }
        }
    }

    /// A tool's text sends the agent to other tools, which a narrow profile
    /// must then offer too.
    #[test]
    fn focused_profiles_offer_every_tool_their_tools_point_to() {
        let registered = McpServer::registered_tools();
        let mut hidden = Vec::new();
        for profile in FOCUSED {
            for offered in registered.iter().filter(|t| profile.admits(t)) {
                let text = format!(
                    "{} {}",
                    offered.description.as_deref().unwrap_or_default(),
                    serde_json::Value::Object((*offered.input_schema).clone()),
                );
                let named = crate::prompts::mentioned_tools(&text);
                hidden.extend(
                    registered
                        .iter()
                        .filter(|t| named.contains(&*t.name) && !profile.admits(t))
                        .map(|t| format!("{profile}: {} points to {}", offered.name, t.name)),
                );
            }
        }
        assert!(hidden.is_empty(), "{hidden:#?}");
    }

    #[test]
    fn focused_profiles_share_the_entity_tools_and_keep_to_their_subject() {
        for (own, name) in [
            (ToolProfile::EventModeling, "export_event_model_manifests"),
            (ToolProfile::EventModeling, "get_storyboard_projection"),
            (ToolProfile::Glossary, "review_glossary_term"),
            (ToolProfile::Decisions, "plan_decision_records"),
        ] {
            for profile in FOCUSED {
                assert_eq!(
                    profile.admits(&tool(name)),
                    profile == own,
                    "{profile}: {name}"
                );
            }
        }
        for profile in FOCUSED {
            for name in ["put_entity_json", "apply_manifests", "create_branch"] {
                assert!(profile.admits(&tool(name)), "{profile} hides {name}");
            }
            for name in ["merge_branch", "batch_get_entities", "list_source_runs"] {
                assert!(!profile.admits(&tool(name)), "{profile} offers {name}");
            }
        }
    }
}
