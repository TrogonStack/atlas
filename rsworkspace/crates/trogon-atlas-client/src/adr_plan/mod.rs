//! Offline planner from architecture decision record Markdown to ordinary
//! Document and Decision manifests plus a mapping report. It never contacts a
//! server: loading the result is the existing guarded `apply --dry-run` then
//! `apply` path, where admission checks everything the planner cannot.

mod emit;
mod identity;
mod mapping;
mod parse;
mod plan;
mod report;
mod sources;

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context as _, Result};
pub use mapping::{
    ConsequenceKind, ExactId, Mapping, NativeStatus, PersonInput, RecordInput, SubjectInput,
    MAPPING_VERSION,
};
pub use parse::Template;
pub use report::{
    Gap, GapClass, LeftOutRecord, Origin, PlannedRecord, PlannedValue, Report, OFFLINE_NOTICE,
};
pub use sources::{read_sources, Sources};
use trogon_atlas_core::{
    id_component::validate_id_component, natural_order, transcode::TranscodePool,
};

use crate::{export, failure::invalid_input};

/// Most source files one plan accepts. A record is a Document and a Decision,
/// two operations in one atomic batch, and the server accepts 1024
/// operations per batch.
pub const MAX_FILES: usize = 500;
/// Most source bytes one plan accepts, all files together.
pub const MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_TITLE_BYTES: usize = 256;
pub const MAX_TEXT_BYTES: usize = 16_384;
pub const MAX_RETAINED_BYTES: usize = 262_144;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct PlanRequest<'a> {
    pub log: &'a str,
    pub namespace: &'a str,
    pub sources: &'a [SourceFile],
    /// Paths the source scan skipped, such as symbolic links. They are not
    /// planned; the report lists them so the skip is visible.
    pub skipped_sources: &'a [String],
    pub mapping: &'a Mapping,
}

#[derive(Debug, Clone)]
pub struct PlanOutput {
    /// Multi-document YAML: for each planned record, its Document and then
    /// its Decision, in natural record identifier order, so `9` comes before
    /// `10`.
    pub manifests: String,
    pub report: Report,
}

fn normalize_name(name: &str) -> String {
    let replaced = name.replace('\\', "/");
    let mut trimmed = replaced.as_str();
    while let Some(rest) = trimmed.strip_prefix("./") {
        trimmed = rest;
    }
    trimmed.to_string()
}

fn check_request(request: &PlanRequest<'_>) -> Result<Vec<(String, &'static str)>> {
    identity::check_log(request.log).map_err(invalid_input)?;
    validate_id_component(request.namespace)
        .map_err(|error| invalid_input(format!("namespace {:?} {error}", request.namespace)))?;
    request.mapping.validate()?;
    if request.sources.len() > MAX_FILES {
        return Err(invalid_input(format!(
            "{} source files, above the limit of {MAX_FILES}; split the log across runs",
            request.sources.len()
        )));
    }
    let total: usize = request.sources.iter().map(|file| file.content.len()).sum();
    if total > MAX_TOTAL_BYTES {
        return Err(invalid_input(format!(
            "{total} source bytes, above the limit of {MAX_TOTAL_BYTES}"
        )));
    }
    let mut seen = BTreeSet::new();
    for file in request.sources {
        let name = normalize_name(&file.name);
        if name.is_empty() {
            return Err(invalid_input("a source file has an empty name"));
        }
        if !seen.insert(name.clone()) {
            return Err(invalid_input(format!(
                "source file {name:?} is listed twice"
            )));
        }
    }
    Ok(Vec::new())
}

/// A file name number and a heading number that name different records
/// leave the record out: the planner cannot tell which one the author meant.
fn number_mismatch(record: &parse::ParsedRecord) -> Option<String> {
    match (&record.file_number, &record.heading_number) {
        (Some(file), Some(heading))
            if identity::number_value(file) != identity::number_value(heading) =>
        {
            Some(format!(
                "the file name number {file:?} and the heading number {heading:?} differ; change one so both name the same record"
            ))
        }
        _ => None,
    }
}

fn describe(id: &trogon_atlas_proto::Id) -> String {
    format!("{}/{}@{}", id.namespace, id.slug, id.version)
}

/// Plan the records. Errors only for a request that cannot be planned at all
/// (a bad log, namespace, mapping or limit). A record that cannot be planned
/// is reported in the result, never an error.
pub fn plan_records(request: &PlanRequest<'_>) -> Result<PlanOutput> {
    check_request(request)?;
    let log = request.log;
    let namespace = request.namespace;
    let mapping = request.mapping;
    let repo = mapping.repo.clone().unwrap_or_else(|| log.to_string());

    let files: Vec<(String, &str)> = request
        .sources
        .iter()
        .map(|file| (normalize_name(&file.name), file.content.as_str()))
        .collect();
    let parsed: Vec<_> = files
        .iter()
        .map(|(name, content)| parse::parse_record(name, content))
        .collect();

    let mut left_out: BTreeMap<(Option<String>, String), Vec<Gap>> = BTreeMap::new();
    let mut claims: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut usable = Vec::new();
    for (index, record) in parsed.iter().enumerate() {
        let problem = match &record.record_id {
            None => Some(
                "the file has no number at the start of its name or in its first heading"
                    .to_string(),
            ),
            Some(id) => identity::check_record_id(id)
                .err()
                .or_else(|| number_mismatch(record)),
        };
        if let Some(detail) = problem {
            left_out.insert(
                (record.record_id.clone(), record.file.clone()),
                vec![Gap::new(GapClass::UnusableIdentifier, "record_id", detail)],
            );
        } else {
            // Claims are keyed by numeric value, so `7` and `0007` collide:
            // two spellings of one number would read as one record.
            if let Some(id) = &record.record_id {
                claims
                    .entry(identity::number_value(id).to_string())
                    .or_default()
                    .push(index);
            }
            usable.push(index);
        }
    }
    let mut valid = Vec::new();
    for index in usable {
        let record = &parsed[index];
        let Some(id) = record.record_id.clone() else {
            continue;
        };
        let holders = &claims[identity::number_value(&id)];
        if holders.len() > 1 {
            let mut names: Vec<_> = holders.iter().map(|i| parsed[*i].file.as_str()).collect();
            names.sort_unstable();
            let mut spellings: Vec<_> = holders
                .iter()
                .filter_map(|i| parsed[*i].record_id.as_deref())
                .collect();
            spellings.sort_unstable();
            spellings.dedup();
            let detail = if spellings.len() > 1 {
                format!(
                    "identifiers {} name the same number and are claimed by several files: {}",
                    spellings.join(" and "),
                    names.join(", ")
                )
            } else {
                format!(
                    "identifier is claimed by several files: {}",
                    names.join(", ")
                )
            };
            left_out.insert(
                (Some(id), record.file.clone()),
                vec![Gap::new(GapClass::UnusableIdentifier, "record_id", detail)],
            );
        } else {
            valid.push((index, id));
        }
    }

    let pairs: Vec<_> = valid
        .iter()
        .map(|(index, id)| (&parsed[*index], id.as_str()))
        .collect();
    let resolver = plan::Resolver::new(&pairs, &mapping.external_records);
    let mut usage = plan::Usage {
        people: BTreeSet::new(),
        external: BTreeSet::new(),
    };
    let mut drafts = BTreeMap::new();
    let mut sources_by_id = BTreeMap::new();
    for (index, id) in &valid {
        let record = &parsed[*index];
        sources_by_id.insert(id.clone(), record.file.clone());
        match plan::draft(
            record,
            id,
            files[*index].1,
            log,
            mapping,
            &resolver,
            &mut usage,
        ) {
            Ok(draft) => {
                drafts.insert(id.clone(), draft);
            }
            Err(gaps) => {
                left_out.insert((Some(id.clone()), record.file.clone()), gaps);
            }
        }
    }
    for (id, gaps) in plan::exclude_dependents(&mut drafts) {
        let source = sources_by_id.get(&id).cloned().unwrap_or_default();
        left_out.insert((Some(id), source), gaps);
    }

    let pool = TranscodePool::builtin().context("loading the built-in message types")?;
    let mut ordered: Vec<_> = drafts.values().collect();
    ordered.sort_by(|a, b| natural_order::compare(&a.record_id, &b.record_id));
    let mut docs = Vec::new();
    let mut planned = Vec::new();
    for draft in ordered {
        let (document, decision) = emit::entities(draft, log, namespace, &repo);
        for entity in [&document, &decision] {
            let (_, _, value) = export::entity_to_manifest(entity, &pool)?;
            docs.push(value);
        }
        let mut unchecked = Vec::new();
        for target in draft.replacement.iter().chain(&draft.amends) {
            if let plan::Target::External(id) = target {
                unchecked.push(format!(
                    "{} is outside the plan; admission checks it at apply --dry-run",
                    describe(id)
                ));
            }
        }
        let mut notes = draft.notes.clone();
        if matches!(draft.replacement, Some(plan::Target::External(_))) {
            notes.push(
                "the replacement chain of the external record is not checked offline".to_string(),
            );
        }
        planned.push(PlannedRecord {
            record_id: draft.record_id.clone(),
            decision: draft.slug.clone(),
            document: draft.slug.clone(),
            source: draft.file.clone(),
            template: draft.template,
            title: draft.title.clone(),
            source_status: draft.source_status.clone(),
            status: draft.status,
            values: draft.values.clone(),
            unchecked_references: unchecked,
            notes,
        });
    }
    let manifests = export::render_docs(docs.iter())?;

    let ids: BTreeSet<&String> = valid.iter().map(|(_, id)| id).collect();
    let mut unused = Vec::new();
    for key in mapping.records.keys() {
        if !ids.contains(key) {
            unused.push(format!("records[{key:?}] matches no source record"));
        }
    }
    for (index, id) in &valid {
        let Some(input) = mapping.records.get(id) else {
            continue;
        };
        let count = parsed[*index].consequences.len();
        for position in input.consequences.keys() {
            if position.parse::<usize>().is_ok_and(|n| n > count) {
                unused.push(format!(
                    "records[{id:?}].consequences[{position:?}] matches no consequence"
                ));
            }
        }
    }
    for key in mapping.people.keys() {
        if !usage.people.contains(key) {
            unused.push(format!("people[{key:?}] is not named by any record"));
        }
    }
    for key in mapping.external_records.keys() {
        if !usage.external.contains(key) {
            unused.push(format!(
                "external_records[{key:?}] is not linked by any record"
            ));
        }
    }

    let mut skipped_sources: Vec<_> = request
        .skipped_sources
        .iter()
        .map(|name| normalize_name(name))
        .collect();
    skipped_sources.sort();
    skipped_sources.dedup();
    let mut left_out: Vec<_> = left_out
        .into_iter()
        .map(|((record_id, source), gaps)| LeftOutRecord {
            record_id,
            source,
            gaps,
        })
        .collect();
    left_out.sort_by(|a, b| {
        match (&a.record_id, &b.record_id) {
            (Some(left), Some(right)) => natural_order::compare(left, right),
            (left, right) => left.is_some().cmp(&right.is_some()),
        }
        .then_with(|| a.source.cmp(&b.source))
    });
    let report = Report {
        log: log.to_string(),
        namespace: namespace.to_string(),
        offline: true,
        planned,
        left_out,
        unused_mapping: unused,
        skipped_sources,
    };
    Ok(PlanOutput { manifests, report })
}

#[cfg(test)]
mod tests;
