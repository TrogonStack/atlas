use std::fmt::Write as _;

use serde::Serialize;

use super::{mapping::NativeStatus, parse::Template};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GapClass {
    Subjects,
    ConsequenceKinds,
    UnmappedStatus,
    UnresolvedLinks,
    MissingRequiredText,
    UnusableIdentifier,
    OversizedContent,
    InvalidContent,
    DependsOnLeftOut,
}

impl GapClass {
    pub fn name(self) -> &'static str {
        match self {
            Self::Subjects => "subjects",
            Self::ConsequenceKinds => "consequence_kinds",
            Self::UnmappedStatus => "unmapped_status",
            Self::UnresolvedLinks => "unresolved_links",
            Self::MissingRequiredText => "missing_required_text",
            Self::UnusableIdentifier => "unusable_identifier",
            Self::OversizedContent => "oversized_content",
            Self::InvalidContent => "invalid_content",
            Self::DependsOnLeftOut => "depends_on_left_out",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gap {
    pub class: GapClass,
    pub field: String,
    pub detail: String,
}

impl Gap {
    pub fn new(class: GapClass, field: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            class,
            field: field.into(),
            detail: detail.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    SourceDerived,
    ReviewerSupplied,
    PlannerStructured,
}

impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Self::SourceDerived => "source-derived",
            Self::ReviewerSupplied => "reviewer-supplied",
            Self::PlannerStructured => "planner-structured",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedValue {
    pub field: String,
    pub origin: Origin,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParsedNotPlanned {
    pub consulted: Vec<String>,
    pub informed: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlannedRecord {
    pub record_id: String,
    pub decision: String,
    pub document: String,
    pub source: String,
    pub template: Template,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_status: Option<String>,
    pub status: NativeStatus,
    pub values: Vec<PlannedValue>,
    pub parsed_not_planned: ParsedNotPlanned,
    pub unchecked_references: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LeftOutRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_id: Option<String>,
    pub source: String,
    pub gaps: Vec<Gap>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub log: String,
    pub namespace: String,
    pub offline: bool,
    pub planned: Vec<PlannedRecord>,
    pub left_out: Vec<LeftOutRecord>,
    pub unused_mapping: Vec<String>,
}

pub const OFFLINE_NOTICE: &str = "This plan was made offline. Nothing was checked against a server: replacements and amendments outside the plan, subjects, deciders and the replacement chain of external records are checked by admission at `apply --dry-run`.";

impl Report {
    pub fn render_text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Decision log {:?} in namespace {:?}: {} planned, {} left out.",
            self.log,
            self.namespace,
            self.planned.len(),
            self.left_out.len()
        );
        let _ = writeln!(out, "{OFFLINE_NOTICE}");
        if !self.planned.is_empty() {
            let _ = writeln!(out, "\nPlanned records");
            for record in &self.planned {
                let _ = writeln!(
                    out,
                    "\n  {} {:?} ({}, {})",
                    record.record_id,
                    record.title,
                    record.template.name(),
                    record.status.name()
                );
                let _ = writeln!(
                    out,
                    "    decision {}, document {}, source {}",
                    record.decision, record.document, record.source
                );
                if let Some(label) = &record.source_status {
                    let _ = writeln!(out, "    source status: {label}");
                }
                for value in &record.values {
                    match &value.detail {
                        Some(detail) => {
                            let _ = writeln!(
                                out,
                                "    {}: {} ({detail})",
                                value.field,
                                value.origin.name()
                            );
                        }
                        None => {
                            let _ = writeln!(out, "    {}: {}", value.field, value.origin.name());
                        }
                    }
                }
                let parsed = &record.parsed_not_planned;
                if !parsed.consulted.is_empty() {
                    let _ = writeln!(
                        out,
                        "    consulted: parsed, not planned ({})",
                        parsed.consulted.join(", ")
                    );
                }
                if !parsed.informed.is_empty() {
                    let _ = writeln!(
                        out,
                        "    informed: parsed, not planned ({})",
                        parsed.informed.join(", ")
                    );
                }
                for reference in &record.unchecked_references {
                    let _ = writeln!(out, "    unchecked until dry-run: {reference}");
                }
                for note in &record.notes {
                    let _ = writeln!(out, "    note: {note}");
                }
            }
        }
        let (dependents, direct): (Vec<_>, Vec<_>) = self.left_out.iter().partition(|record| {
            record
                .gaps
                .iter()
                .all(|gap| gap.class == GapClass::DependsOnLeftOut)
        });
        if !direct.is_empty() {
            let _ = writeln!(out, "\nLeft out");
            for record in direct {
                write_left_out(&mut out, record);
            }
        }
        if !dependents.is_empty() {
            let _ = writeln!(
                out,
                "\nLeft out because a record they depend on is left out"
            );
            for record in dependents {
                write_left_out(&mut out, record);
            }
        }
        if !self.unused_mapping.is_empty() {
            let _ = writeln!(out, "\nMapping entries that matched nothing");
            for entry in &self.unused_mapping {
                let _ = writeln!(out, "  {entry}");
            }
        }
        out
    }
}

fn write_left_out(out: &mut String, record: &LeftOutRecord) {
    let id = record.record_id.as_deref().unwrap_or("(no identifier)");
    let _ = writeln!(out, "\n  {id} from {}", record.source);
    for gap in &record.gaps {
        let _ = writeln!(
            out,
            "    {} {}: {}",
            gap.class.name(),
            gap.field,
            gap.detail
        );
    }
}
