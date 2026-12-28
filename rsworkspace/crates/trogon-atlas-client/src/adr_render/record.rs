use std::collections::BTreeMap;

use trogon_atlas_core::{
    agent_metadata, id_component::validate_id_component, refs::entity_id, schema,
    specification::content_digest,
};
use trogon_atlas_proto as pb;

use super::{
    catalog::{attachments, Catalog},
    markdown,
    path::RecordPath,
    Layout,
};

/// First line of every generated front matter. Also how a folder is
/// recognized as generated once its record is gone from Atlas.
pub const GENERATED_MARK: &str =
    "# Generated from Atlas. Change this ADR in Atlas, not in this file.";

const CODE_REF: &str = "trogonatlas.annotation.v1alpha1.CodeRefAnnotation";
const TAGS: &str = "trogonatlas.annotation.v1alpha1.TagAnnotation";
const REVISIONS: &str = "Revisions";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedRecord {
    pub record_id: String,
    pub revision: u64,
    /// Every Decision and Document the files come from.
    pub entities: Vec<pb::EntityRef>,
    pub files: BTreeMap<RecordPath, Vec<u8>>,
}

struct Revision<'a> {
    number: u64,
    decision: &'a pb::Decision,
}

/// The record a Decision family is, when its current version belongs to the
/// log.
pub fn record_of(
    layout: &Layout,
    current: &pb::Entity,
) -> Result<Option<pb::RecordAnnotation>, String> {
    let record = agent_metadata::record_profile(current)
        .map_err(|e| format!("its record profile cannot be read: {e}"))?;
    Ok(record.filter(|record| {
        record
            .log
            .as_ref()
            .is_some_and(|log| log.value == layout.log)
    }))
}

pub fn render(
    layout: &Layout,
    catalog: &Catalog,
    record: &pb::RecordAnnotation,
    versions: &[&pb::Entity],
) -> Result<RenderedRecord, String> {
    let record_id = record_id(record);
    validate_id_component(record_id)
        .map_err(|e| format!("its identifier cannot name a folder: it {e}"))?;
    let revisions = revisions(versions);
    let current = revisions.first().ok_or("it has no version")?;

    let source = agent_metadata::pinned_document(record)
        .ok_or("its record profile names no source Document")?;
    let document = catalog
        .document(source)
        .ok_or_else(|| format!("its text {} cannot be read", label(source)))?;
    let text = markdown_text(document)?;
    let pinned = record.source.as_ref().and_then(|s| s.digest.as_ref());
    if pinned.is_none_or(|digest| digest.value != content_digest(text).sha256) {
        return Err(format!(
            "its text {} changed after the record was pinned to it; update the digest in the record profile and approve both",
            label(source)
        ));
    }

    let mut readme = front_matter(layout, catalog, record, current)?;
    readme.push('\n');
    readme.push_str(text.trim_end());
    readme.push('\n');
    if revisions.len() > 1 {
        readme.push('\n');
        readme.push_str(&revisions_section(layout, record_id, &revisions)?);
    }

    let mut entities = vec![entity_ref(pb::EntityKind::Document, source)];
    entities.extend(
        versions
            .iter()
            .filter_map(|version| Some(entity_ref(pb::EntityKind::Decision, entity_id(version)?))),
    );
    let mut files = BTreeMap::from([(RecordPath::readme(), readme.into_bytes())]);
    for id in attachments(document) {
        entities.push(entity_ref(pb::EntityKind::Document, id));
        let attached = catalog
            .document(id)
            .ok_or_else(|| format!("its file {} cannot be read", label(id)))?;
        let content = match &attached.body {
            Some(pb::document::Body::Retained(text)) => text.content.clone().into_bytes(),
            Some(pb::document::Body::RetainedContent(bytes)) => bytes.content.clone(),
            Some(pb::document::Body::Link(_)) | None => continue,
        };
        let path = path_in(&layout.folder(record_id), attached)
            .map_err(|e| format!("its file {}: {e}", label(id)))?;
        if let Some(taken) = files.keys().find(|other| other.collides_with(&path)) {
            return Err(format!(
                "its file {} would be written to {path}, which {taken} already takes",
                label(id)
            ));
        }
        files.insert(path, content);
    }
    Ok(RenderedRecord {
        record_id: record_id.to_string(),
        revision: current.number,
        entities,
        files,
    })
}

fn entity_ref(kind: pb::EntityKind, id: &pb::Id) -> pb::EntityRef {
    pb::EntityRef {
        kind: kind as i32,
        id: Some(id.clone()),
    }
}

pub fn record_id(record: &pb::RecordAnnotation) -> &str {
    record.record_id.as_ref().map_or("", |id| id.value.as_str())
}

/// Newest first.
fn revisions<'a>(versions: &[&'a pb::Entity]) -> Vec<Revision<'a>> {
    versions
        .iter()
        .rev()
        .filter_map(|entity| match &entity.kind {
            Some(pb::entity::Kind::Decision(decision)) => Some(Revision {
                number: decision.id.as_ref()?.version,
                decision,
            }),
            _ => None,
        })
        .collect()
}

fn markdown_text(document: &pb::Document) -> Result<&str, String> {
    let Some(pb::document::Body::Retained(text)) = &document.body else {
        return Err("its source Document does not hold the text".into());
    };
    if text
        .media_type
        .as_ref()
        .is_none_or(|media| media.value != "text/markdown")
    {
        return Err("its text is not text/markdown".into());
    }
    if text.content.lines().next().map(str::trim_end) == Some("---") {
        return Err("its text starts with front matter, which Atlas writes itself".into());
    }
    let is_revisions = |title: &String| title.eq_ignore_ascii_case(REVISIONS);
    if markdown::sections(&text.content).iter().any(is_revisions) {
        return Err(format!(
            "its text has a \"{REVISIONS}\" section, which Atlas writes itself"
        ));
    }
    let followed = format!("{}\n\n## {REVISIONS}\n", text.content.trim_end());
    if !markdown::sections(&followed).iter().any(is_revisions) {
        return Err(format!(
            "its text ends in a code block or comment that is still open, which would hide the \"{REVISIONS}\" section"
        ));
    }
    Ok(&text.content)
}

fn front_matter(
    layout: &Layout,
    catalog: &Catalog,
    record: &pb::RecordAnnotation,
    current: &Revision,
) -> Result<String, String> {
    let decision = current.decision;
    let title = decision
        .title
        .as_ref()
        .map_or("", |title| title.value.as_str());
    let state = layout.state(
        decision.status(),
        record.source_status.as_ref().map(|l| l.value.as_str()),
    )?;
    let mut lines = vec![
        "---".to_string(),
        GENERATED_MARK.to_string(),
        format!("id: {}", markdown::scalar(record_id(record))),
        format!("title: {}", markdown::scalar(title)),
        format!("revision: {}", current.number),
        format!("state: {}", markdown::scalar(&state)),
    ];
    if let Some(date) = &decision.authored_on {
        lines.push(format!("created: {}", date.value));
    }
    if let Some(date) = &decision.decided_on {
        lines.push(format!("decided: {}", date.value));
    }
    let deciders: Vec<String> = decision
        .decision_makers
        .iter()
        .filter_map(decision_maker)
        .collect();
    if !deciders.is_empty() {
        lines.push(format!("deciders: {}", markdown::list(&deciders)));
    }
    let replaced_by = decision
        .replaced_by
        .as_ref()
        .and_then(|replaced| replaced.decision.as_ref()?.id.as_ref());
    if let Some(id) = replaced_by {
        let replacement = replacement(layout, catalog, id)?;
        lines.push(format!(
            "replaced_by: {}",
            markdown::scalar(record_id(&replacement))
        ));
    }
    let (fields, tags) = split_tags(layout, &decision.metadata)?;
    lines.push(format!("tags: {}", markdown::list(&tags)));
    for (field, value) in fields {
        lines.push(format!("{field}: {}", markdown::scalar(value.trim())));
    }
    lines.push("---\n".to_string());
    Ok(lines.join("\n"))
}

/// The record that replaced one of this log's. It must be in the same log,
/// because the front matter gives only its identifier. Every version of a
/// record has the same identifier, so the pinned version is enough even after
/// the replacement was revised.
fn replacement(
    layout: &Layout,
    catalog: &Catalog,
    id: &pb::Id,
) -> Result<pb::RecordAnnotation, String> {
    let foreign = || {
        format!(
            "it is replaced by {}, which is not a record of this log",
            label(id)
        )
    };
    if id.namespace != layout.namespace {
        return Err(foreign());
    }
    let decision = catalog
        .decision(id)
        .ok_or_else(|| format!("it is replaced by {}, which cannot be read", label(id)))?;
    record_of(layout, decision)
        .map_err(|e| format!("the record that replaced it: {e}"))?
        .ok_or_else(foreign)
}

fn decision_maker(maker: &pb::DecisionMaker) -> Option<String> {
    use pb::decision_maker::Assignee;
    let id = match maker.assignee.as_ref()? {
        Assignee::Person(person) => person.id.as_ref(),
        Assignee::Team(team) => team.id.as_ref(),
    }?;
    Some(id.slug.clone())
}

type TagFields<'a> = Vec<(&'a str, String)>;

fn split_tags<'a>(
    layout: &'a Layout,
    metadata: &[prost_types::Any],
) -> Result<(TagFields<'a>, Vec<String>), String> {
    let mut plain = Vec::new();
    let mut found = BTreeMap::new();
    for tag in annotations::<pb::TagAnnotation>(metadata, TAGS)?
        .into_iter()
        .flat_map(|annotation| annotation.tags)
    {
        let field = tag.split_once(':').and_then(|(prefix, value)| {
            let field = layout.tag_fields.iter().find(|field| *field == prefix)?;
            Some((field.as_str(), value.to_string()))
        });
        match field {
            None => plain.push(tag),
            Some((field, value)) => {
                if found.insert(field, value).is_some() {
                    return Err(format!("it has more than one {field} tag"));
                }
            }
        }
    }
    let fields = layout
        .tag_fields
        .iter()
        .filter_map(|field| found.remove_entry(field.as_str()))
        .collect();
    Ok((fields, plain))
}

fn annotations<T: prost::Message + Default>(
    metadata: &[prost_types::Any],
    name: &str,
) -> Result<Vec<T>, String> {
    metadata
        .iter()
        .filter(|any| schema::type_name(any) == name)
        .map(|any| {
            T::decode(any.value.as_slice()).map_err(|_| format!("its {name} cannot be read"))
        })
        .collect()
}

fn revisions_section(
    layout: &Layout,
    record_id: &str,
    revisions: &[Revision],
) -> Result<String, String> {
    let mut out = format!("## {REVISIONS}\n\n");
    for (index, revision) in revisions.iter().enumerate() {
        let number = revision.number;
        let date = revision
            .decision
            .decided_on
            .as_ref()
            .map_or("date unknown", |date| date.value.as_str());
        let change = revision.decision.doc.as_deref().map_or("", str::trim);
        let oldest = index + 1 == revisions.len();
        if change.is_empty() && !oldest {
            return Err(format!(
                "revision {number} does not say what changed; put it in the Decision's doc"
            ));
        }
        // The current revision's address may not exist until this lands.
        let link = (index > 0)
            .then(|| layout.revision_url(record_id, number))
            .flatten();
        let name = match link {
            Some(url) => format!("**[Revision {number}]({url})**"),
            None => format!("**Revision {number}**"),
        };
        let rest = if change.is_empty() {
            format!("({date})")
        } else {
            format!("({date}): {change}")
        };
        out.push_str(&markdown::list_item(&name, &rest));
    }
    Ok(out)
}

/// The one place in the record's folder that the Document's code references
/// name. Other references are left alone: a file can also say where it came
/// from.
fn path_in(folder: &str, document: &pb::Document) -> Result<RecordPath, String> {
    let mut paths = Vec::new();
    for reference in annotations::<pb::CodeRefAnnotation>(&document.metadata, CODE_REF)? {
        if let Some(rest) = reference
            .path
            .strip_prefix(folder)
            .and_then(|rest| rest.strip_prefix('/'))
        {
            paths.push(RecordPath::parse(rest)?);
        }
    }
    match paths.len() {
        1 => Ok(paths.remove(0)),
        0 => Err(format!(
            "no CodeRefAnnotation gives it a path inside {folder}"
        )),
        _ => Err(format!("it has several paths inside {folder}")),
    }
}

fn label(id: &pb::Id) -> String {
    format!("{}/{}@{}", id.namespace, id.slug, id.version)
}
