use std::collections::{BTreeMap, BTreeSet};

use trogon_atlas_core::{agent_metadata::MAX_PARTICIPANTS, authored_date::AuthoredDate};
use trogon_atlas_proto as pb;

use super::{
    identity,
    mapping::{ConsequenceKind, ExactId, Mapping, NativeStatus},
    parse::{LinkRef, ParsedRecord, Template},
    report::{Gap, GapClass, Origin, PlannedValue},
    MAX_RETAINED_BYTES, MAX_TEXT_BYTES, MAX_TITLE_BYTES,
};

const MAX_OPTIONS: usize = 64;
const MAX_CONSEQUENCES: usize = 64;
const MAX_RELATIONS: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    InPlan(String),
    External(pb::Id),
}

#[derive(Debug, Clone)]
pub struct Draft {
    pub record_id: String,
    pub slug: String,
    pub file: String,
    pub content: String,
    pub template: Template,
    pub title: String,
    pub source_status: Option<String>,
    pub status: NativeStatus,
    pub subjects: Vec<pb::CatalogSubject>,
    pub context: String,
    pub rationale: String,
    pub options: Vec<(String, String)>,
    pub selected: Option<usize>,
    pub consequences: Vec<(ConsequenceKind, String)>,
    pub decided_on: Option<String>,
    pub makers: Vec<pb::decision_maker::Assignee>,
    pub replacement: Option<Target>,
    pub amends: Vec<Target>,
    pub values: Vec<PlannedValue>,
    pub participants: Vec<pb::RecordParticipant>,
    pub notes: Vec<String>,
}

pub struct Resolver<'a> {
    by_file: BTreeMap<String, Option<String>>,
    ids: BTreeSet<String>,
    external: &'a BTreeMap<String, ExactId>,
}

pub struct Usage {
    pub people: BTreeSet<String>,
    pub external: BTreeSet<String>,
}

impl<'a> Resolver<'a> {
    pub fn new(records: &[(&ParsedRecord, &str)], external: &'a BTreeMap<String, ExactId>) -> Self {
        let mut by_file: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut ids = BTreeSet::new();
        for (parsed, id) in records {
            ids.insert((*id).to_string());
            let base = parsed
                .file
                .rsplit('/')
                .next()
                .unwrap_or(&parsed.file)
                .to_string();
            by_file
                .entry(base)
                .and_modify(|entry| *entry = None)
                .or_insert_with(|| Some((*id).to_string()));
        }
        Self {
            by_file,
            ids,
            external,
        }
    }

    fn lookup(&self, id: &str) -> Option<Target> {
        if self.ids.contains(id) {
            return Some(Target::InPlan(id.to_string()));
        }
        None
    }

    /// The linked file decides when it can: by file in the plan, else by
    /// its leading number. Only a link without a numbered file falls back to
    /// the numbers in its label or text, and only when they name one record.
    fn resolve(&self, link: &LinkRef, own: &str, usage: &mut Usage) -> Result<Target, String> {
        let by_file = link
            .file
            .as_ref()
            .and_then(|file| self.by_file.get(file))
            .and_then(Clone::clone);
        let candidates: Vec<String> = match (&by_file, &link.file_id) {
            (Some(id), _) | (None, Some(id)) => vec![id.clone()],
            (None, None) => {
                let mut ids = link.ids.clone();
                ids.sort();
                ids.dedup();
                ids
            }
        };
        let mut found: Vec<(String, Target)> = Vec::new();
        for id in &candidates {
            if let Some(target) = self.lookup(id) {
                found.push((id.clone(), target));
            } else if let Some(external) = self.external.get(id) {
                let exact = external
                    .to_id("external_records")
                    .map_err(|error| error.to_string())?;
                found.push((id.clone(), Target::External(exact)));
            }
        }
        match found.len() {
            0 => Err(format!(
                "{:?} names no record in the plan and has no external_records entry (looked for {})",
                link.display,
                if candidates.is_empty() {
                    "no identifier".to_string()
                } else {
                    candidates.join(", ")
                }
            )),
            1 => {
                let (id, target) = found.remove(0);
                match target {
                    Target::InPlan(planned) if planned == own => {
                        Err(format!("{:?} refers to the record itself", link.display))
                    }
                    Target::External(_) => {
                        usage.external.insert(id);
                        Ok(target)
                    }
                    target @ Target::InPlan(_) => Ok(target),
                }
            }
            _ => Err(format!(
                "{:?} could name several records ({}); link the record file by its numbered file name",
                link.display,
                found
                    .iter()
                    .map(|(id, _)| id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }
}

fn text_field(
    gaps: &mut Vec<Gap>,
    field: &str,
    value: Option<&str>,
    limit: usize,
) -> Option<String> {
    match value {
        None => {
            gaps.push(Gap::new(
                GapClass::MissingRequiredText,
                field,
                "the source has no such section or it is blank",
            ));
            None
        }
        Some(text) if text.trim().is_empty() => {
            gaps.push(Gap::new(
                GapClass::MissingRequiredText,
                field,
                "the source text is blank",
            ));
            None
        }
        Some(text) if text.len() > limit => {
            gaps.push(Gap::new(
                GapClass::OversizedContent,
                field,
                format!(
                    "{} bytes, above the {limit} byte limit; nothing is truncated",
                    text.len()
                ),
            ));
            None
        }
        Some(text) => Some(text.to_string()),
    }
}

fn excerpt(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > 60 {
        format!("{}...", flat.chars().take(60).collect::<String>())
    } else {
        flat
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draft(
    parsed: &ParsedRecord,
    record_id: &str,
    content: &str,
    log: &str,
    mapping: &Mapping,
    resolver: &Resolver<'_>,
    usage: &mut Usage,
) -> Result<Draft, Vec<Gap>> {
    let mut gaps = Vec::new();
    let mut values = vec![PlannedValue {
        field: "record_id".into(),
        origin: Origin::SourceDerived,
        detail: Some(if parsed.file_number.is_some() {
            format!("file name number {record_id:?} kept verbatim")
        } else {
            format!("heading number {record_id:?} kept verbatim")
        }),
    }];
    let mut notes = Vec::new();
    let input = mapping.records.get(record_id);

    for problem in &parsed.problems {
        gaps.push(Gap::new(
            GapClass::InvalidContent,
            problem.field,
            problem.detail.clone(),
        ));
    }

    if content.is_empty() {
        gaps.push(Gap::new(
            GapClass::MissingRequiredText,
            "source file",
            "the file is empty",
        ));
    } else if content.len() > MAX_RETAINED_BYTES {
        gaps.push(Gap::new(
            GapClass::OversizedContent,
            "source file",
            format!(
                "{} bytes, above the {MAX_RETAINED_BYTES} byte retained content limit",
                content.len()
            ),
        ));
    }

    let title = text_field(&mut gaps, "title", parsed.title.as_deref(), MAX_TITLE_BYTES);
    if title.is_some() {
        values.push(PlannedValue {
            field: "title".into(),
            origin: Origin::SourceDerived,
            detail: None,
        });
    }

    if let Some(label) = &parsed.source_status {
        if label.len() > 256 || label.chars().any(char::is_control) {
            gaps.push(Gap::new(
                GapClass::InvalidContent,
                "source_status",
                "the status label is above 256 bytes or holds a control character",
            ));
        }
    }

    let status_override = input.and_then(|input| input.status.as_deref());
    let status = if let Some(label) = status_override {
        NativeStatus::from_label(label).inspect(|_| {
            values.push(PlannedValue {
                field: "status".into(),
                origin: Origin::ReviewerSupplied,
                detail: Some(format!("mapping records[{record_id:?}].status")),
            });
        })
    } else {
        match &parsed.status_keyword {
            None => {
                gaps.push(Gap::new(
                    GapClass::UnmappedStatus,
                    "status",
                    format!(
                        "the source states no status; choose one with records[{record_id:?}].status"
                    ),
                ));
                None
            }
            Some(label) => match NativeStatus::from_label(label) {
                Some(NativeStatus::Deprecated) if !parsed.replacements.is_empty() => {
                    gaps.push(Gap::new(
                        GapClass::UnmappedStatus,
                        "status",
                        format!(
                            "source status {label:?} is deprecated but the source names a replacement; choose superseded or deprecated with records[{record_id:?}].status"
                        ),
                    ));
                    None
                }
                Some(status) => {
                    values.push(PlannedValue {
                        field: "status".into(),
                        origin: Origin::SourceDerived,
                        detail: Some(format!("{label:?} maps to {}", status.name())),
                    });
                    Some(status)
                }
                None => {
                    gaps.push(Gap::new(
                        GapClass::UnmappedStatus,
                        "status",
                        format!(
                            "source status {label:?} is not in the status table; choose one with records[{record_id:?}].status"
                        ),
                    ));
                    None
                }
            },
        }
    };
    if let Some(label) = &parsed.source_status {
        values.push(PlannedValue {
            field: "source_status".into(),
            origin: Origin::SourceDerived,
            detail: Some(format!("{label:?} kept verbatim")),
        });
    }

    let subject_inputs = input
        .and_then(|input| input.subjects.as_ref())
        .map(|subjects| ("records subjects", subjects))
        .or_else(|| {
            (!mapping.subjects.is_empty()).then_some(("default subjects", &mapping.subjects))
        });
    let subjects = match subject_inputs {
        None => {
            gaps.push(Gap::new(
                GapClass::Subjects,
                "subjects",
                format!(
                    "Decision and Document need a subject; set records[{record_id:?}].subjects or a default subjects list"
                ),
            ));
            Vec::new()
        }
        Some((origin, inputs)) => {
            values.push(PlannedValue {
                field: "subjects".into(),
                origin: Origin::ReviewerSupplied,
                detail: Some(format!("mapping {origin}")),
            });
            inputs
                .iter()
                .filter_map(|subject| subject.to_subject("subject").ok())
                .collect()
        }
    };

    let context = text_field(
        &mut gaps,
        "context",
        parsed.context.as_deref(),
        MAX_TEXT_BYTES,
    );
    if context.is_some() {
        values.push(PlannedValue {
            field: "context".into(),
            origin: Origin::SourceDerived,
            detail: None,
        });
    }
    let rationale = text_field(
        &mut gaps,
        "rationale",
        parsed.rationale.as_deref(),
        MAX_TEXT_BYTES,
    );
    if rationale.is_some() {
        values.push(PlannedValue {
            field: "rationale".into(),
            origin: Origin::SourceDerived,
            detail: None,
        });
    }

    let mut options: Vec<(String, String)> = Vec::new();
    let mut selected = None;
    if parsed.options.is_empty() {
        if let (Some(title), Some(rationale)) = (&title, &rationale) {
            options.push((title.clone(), rationale.clone()));
            values.push(PlannedValue {
                field: "options".into(),
                origin: Origin::PlannerStructured,
                detail: Some(
                    "no options are listed; one option titled with the record title holds the decision text"
                        .into(),
                ),
            });
            selected = Some(0);
        }
    } else {
        if parsed.options.len() > MAX_OPTIONS {
            gaps.push(Gap::new(
                GapClass::OversizedContent,
                "options",
                format!(
                    "{} options, above the limit of {MAX_OPTIONS}",
                    parsed.options.len()
                ),
            ));
        } else {
            let mut structured = 0;
            for (index, option) in parsed.options.iter().enumerate() {
                let field = format!("options[{}]", index + 1);
                let title = text_field(
                    &mut gaps,
                    &format!("{field} title"),
                    Some(&option.title),
                    MAX_TITLE_BYTES,
                );
                let description = if let Some(text) = &option.description {
                    text_field(
                        &mut gaps,
                        &format!("{field} description"),
                        Some(text),
                        MAX_TEXT_BYTES,
                    )
                } else {
                    structured += 1;
                    title.clone()
                };
                if let (Some(title), Some(description)) = (title, description) {
                    options.push((title, description));
                }
            }
            values.push(PlannedValue {
                field: "options".into(),
                origin: Origin::SourceDerived,
                detail: (structured > 0).then(|| {
                    format!("{structured} option(s) have no description in the source; the title is used")
                }),
            });
        }
        if status.is_some_and(NativeStatus::adopted) && options.len() == parsed.options.len() {
            match &parsed.chosen_option {
                None => gaps.push(Gap::new(
                    GapClass::MissingRequiredText,
                    "selected_option",
                    "the decision names no `Chosen option: \"...\"`",
                )),
                Some(name) => match options.iter().position(|(title, _)| title == name) {
                    Some(index) => {
                        selected = Some(index);
                        values.push(PlannedValue {
                            field: "selected_option".into(),
                            origin: Origin::SourceDerived,
                            detail: Some(format!("chosen option {name:?}")),
                        });
                    }
                    None => gaps.push(Gap::new(
                        GapClass::MissingRequiredText,
                        "selected_option",
                        format!("chosen option {name:?} matches none of the considered options"),
                    )),
                },
            }
        }
    }
    if parsed.options.is_empty() && selected.is_some() {
        values.push(PlannedValue {
            field: "selected_option".into(),
            origin: Origin::PlannerStructured,
            detail: Some("the single planner-structured option".into()),
        });
    }
    if !status.is_some_and(NativeStatus::adopted) {
        selected = None;
    }

    let mut consequences = Vec::new();
    if parsed.consequences.len() > MAX_CONSEQUENCES {
        gaps.push(Gap::new(
            GapClass::OversizedContent,
            "consequences",
            format!(
                "{} consequences, above the limit of {MAX_CONSEQUENCES}",
                parsed.consequences.len()
            ),
        ));
    } else {
        let mut unclassified = Vec::new();
        for (index, item) in parsed.consequences.iter().enumerate() {
            let position = index + 1;
            let field = format!("consequences[{position}]");
            let reviewer = input
                .and_then(|input| input.consequences.get(&position.to_string()))
                .and_then(|label| ConsequenceKind::from_label(label));
            let kind = reviewer.or(item.kind);
            let text = text_field(&mut gaps, &field, Some(&item.text), MAX_TEXT_BYTES);
            match (kind, text) {
                (Some(kind), Some(text)) => {
                    values.push(PlannedValue {
                        field,
                        origin: if reviewer.is_some() {
                            Origin::ReviewerSupplied
                        } else {
                            Origin::SourceDerived
                        },
                        detail: Some(format!("kind {}", kind.name())),
                    });
                    if consequences.contains(&(kind, text.clone())) {
                        gaps.push(Gap::new(
                            GapClass::InvalidContent,
                            format!("consequences[{position}]"),
                            "duplicates an earlier consequence of the same kind",
                        ));
                    } else {
                        consequences.push((kind, text));
                    }
                }
                (None, Some(_)) => {
                    unclassified.push(format!("{position} ({:?})", excerpt(&item.text)));
                }
                _ => {}
            }
        }
        if !unclassified.is_empty() {
            gaps.push(Gap::new(
                GapClass::ConsequenceKinds,
                "consequences",
                format!(
                    "no benefit, cost, risk or neutral kind for consequence {}; set records[{record_id:?}].consequences",
                    unclassified.join(", ")
                ),
            ));
        }
        if status.is_some_and(NativeStatus::adopted) && parsed.consequences.is_empty() {
            gaps.push(Gap::new(
                GapClass::MissingRequiredText,
                "consequences",
                "an accepted, superseded or deprecated decision needs at least one consequence",
            ));
        }
    }

    let decided_on = match &parsed.date {
        None => None,
        Some(date) => match date.parse::<AuthoredDate>() {
            Ok(date) => {
                values.push(PlannedValue {
                    field: "decided_on".into(),
                    origin: Origin::SourceDerived,
                    detail: Some(date.to_string()),
                });
                Some(date.to_string())
            }
            Err(error) => {
                gaps.push(Gap::new(
                    GapClass::InvalidContent,
                    "decided_on",
                    format!("{date:?}: {error}"),
                ));
                None
            }
        },
    };

    let mut makers: Vec<pb::decision_maker::Assignee> = Vec::new();
    if parsed.deciders.len() > MAX_RELATIONS {
        gaps.push(Gap::new(
            GapClass::OversizedContent,
            "decision_makers",
            format!(
                "{} deciders, above the limit of {MAX_RELATIONS}",
                parsed.deciders.len()
            ),
        ));
    } else {
        for name in &parsed.deciders {
            match mapping.people.get(name) {
                None => gaps.push(Gap::new(
                    GapClass::UnresolvedLinks,
                    "decision_makers",
                    format!("decider {name:?} has no mapping people entry"),
                )),
                Some(decider) => match decider.to_maker("decider") {
                    Ok(assignee) => {
                        usage.people.insert(name.clone());
                        if !makers.contains(&assignee) {
                            makers.push(assignee);
                        }
                        values.push(PlannedValue {
                            field: "decision_makers".into(),
                            origin: Origin::ReviewerSupplied,
                            detail: Some(format!("{name:?} resolved by the mapping")),
                        });
                    }
                    Err(error) => gaps.push(Gap::new(
                        GapClass::UnresolvedLinks,
                        "decision_makers",
                        error.to_string(),
                    )),
                },
            }
        }
    }

    let mut participants: Vec<pb::RecordParticipant> = Vec::new();
    for (names, role, label) in [
        (
            &parsed.consulted,
            pb::ParticipantRole::Consulted,
            "consulted",
        ),
        (&parsed.informed, pb::ParticipantRole::Informed, "informed"),
    ] {
        for name in names {
            let Some(person) = mapping.people.get(name) else {
                gaps.push(Gap::new(
                    GapClass::UnresolvedLinks,
                    "participants",
                    format!("{label} {name:?} has no mapping people entry"),
                ));
                continue;
            };
            match person.to_participant(label) {
                Ok(assignee) => {
                    usage.people.insert(name.clone());
                    let participant = pb::RecordParticipant {
                        assignee: Some(assignee),
                        role: role as i32,
                        verdict: pb::ReviewVerdict::Unspecified as i32,
                        verdict_on: None,
                    };
                    if !participants.contains(&participant) {
                        participants.push(participant);
                        values.push(PlannedValue {
                            field: "participants".into(),
                            origin: Origin::ReviewerSupplied,
                            detail: Some(format!("{label} {name:?} resolved by the mapping")),
                        });
                    }
                }
                Err(error) => gaps.push(Gap::new(
                    GapClass::UnresolvedLinks,
                    "participants",
                    error.to_string(),
                )),
            }
        }
    }
    if participants.len() > MAX_PARTICIPANTS {
        gaps.push(Gap::new(
            GapClass::OversizedContent,
            "participants",
            format!(
                "{} participants, above the limit of {MAX_PARTICIPANTS}",
                participants.len()
            ),
        ));
    }

    let mut replacement = None;
    if status == Some(NativeStatus::Superseded) {
        match parsed.replacements.as_slice() {
            [] => gaps.push(Gap::new(
                GapClass::UnresolvedLinks,
                "replaced_by",
                "a superseded record must name its replacement; the source names none",
            )),
            [link] => match resolver.resolve(link, record_id, usage) {
                Ok(target) => {
                    values.push(PlannedValue {
                        field: "replaced_by".into(),
                        origin: match target {
                            Target::InPlan(_) => Origin::SourceDerived,
                            Target::External(_) => Origin::ReviewerSupplied,
                        },
                        detail: Some(link.display.clone()),
                    });
                    replacement = Some(target);
                }
                Err(detail) => {
                    gaps.push(Gap::new(GapClass::UnresolvedLinks, "replaced_by", detail));
                }
            },
            _ => gaps.push(Gap::new(
                GapClass::UnresolvedLinks,
                "replaced_by",
                "the source names several replacements; a record has exactly one",
            )),
        }
    } else if !parsed.replacements.is_empty() {
        notes.push(
            "the source names a replacement but the native status is not superseded; replaced_by is not planned"
                .to_string(),
        );
    }

    let mut amends: Vec<Target> = Vec::new();
    if parsed.amends.len() > MAX_RELATIONS {
        gaps.push(Gap::new(
            GapClass::OversizedContent,
            "amends",
            format!(
                "{} amendments, above the limit of {MAX_RELATIONS}",
                parsed.amends.len()
            ),
        ));
    } else {
        for link in &parsed.amends {
            match resolver.resolve(link, record_id, usage) {
                Ok(target) => {
                    if !amends.contains(&target) {
                        values.push(PlannedValue {
                            field: "amends".into(),
                            origin: match target {
                                Target::InPlan(_) => Origin::SourceDerived,
                                Target::External(_) => Origin::ReviewerSupplied,
                            },
                            detail: Some(link.display.clone()),
                        });
                        amends.push(target);
                    }
                }
                Err(detail) => gaps.push(Gap::new(GapClass::UnresolvedLinks, "amends", detail)),
            }
        }
    }

    if !gaps.is_empty() {
        return Err(gaps);
    }
    let (Some(title), Some(context), Some(rationale), Some(status)) =
        (title, context, rationale, status)
    else {
        return Err(gaps);
    };
    Ok(Draft {
        record_id: record_id.to_string(),
        slug: identity::record_slug(log, record_id),
        file: parsed.file.clone(),
        content: content.to_string(),
        template: parsed.template,
        title,
        source_status: parsed.source_status.clone(),
        status,
        subjects,
        context,
        rationale,
        options,
        selected,
        consequences,
        decided_on,
        makers,
        replacement,
        amends,
        values,
        participants,
        notes,
    })
}

/// Remove, until nothing changes, every draft that depends on a record that
/// is not planned or whose replacement chain does not end at an accepted or
/// deprecated record. Returns the removed records with their gaps.
pub fn exclude_dependents(drafts: &mut BTreeMap<String, Draft>) -> BTreeMap<String, Vec<Gap>> {
    let mut removed: BTreeMap<String, Vec<Gap>> = BTreeMap::new();
    loop {
        let mut round: BTreeMap<String, Vec<Gap>> = BTreeMap::new();
        for (id, draft) in drafts.iter() {
            let mut gaps = Vec::new();
            let targets = draft.replacement.iter().chain(draft.amends.iter());
            for target in targets {
                if let Target::InPlan(other) = target {
                    if !drafts.contains_key(other) {
                        gaps.push(Gap::new(
                            GapClass::DependsOnLeftOut,
                            "dependencies",
                            format!("record {other} is left out of the plan"),
                        ));
                    }
                }
            }
            if gaps.is_empty() {
                if let Some(detail) = broken_chain(drafts, draft) {
                    gaps.push(Gap::new(GapClass::UnresolvedLinks, "replaced_by", detail));
                }
            }
            if !gaps.is_empty() {
                round.insert(id.clone(), gaps);
            }
        }
        if round.is_empty() {
            return removed;
        }
        for id in round.keys() {
            drafts.remove(id);
        }
        removed.extend(round);
    }
}

fn broken_chain(drafts: &BTreeMap<String, Draft>, start: &Draft) -> Option<String> {
    let mut current = match &start.replacement {
        Some(Target::InPlan(id)) => id.clone(),
        _ => return None,
    };
    let mut seen = BTreeSet::from([start.record_id.clone()]);
    loop {
        if !seen.insert(current.clone()) {
            return Some(format!(
                "the replacement chain loops back through record {current}"
            ));
        }
        let next = drafts.get(&current)?;
        match (next.status, &next.replacement) {
            (NativeStatus::Superseded, Some(Target::InPlan(id))) => current = id.clone(),
            (NativeStatus::Accepted | NativeStatus::Deprecated, _)
            | (NativeStatus::Superseded, Some(Target::External(_))) => return None,
            (status, _) => {
                return Some(format!(
                    "the replacement chain ends at record {current}, which is {}, not accepted or deprecated",
                    status.name()
                ))
            }
        }
    }
}
