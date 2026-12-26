//! What a landing may do to the history of a decision record. A record's
//! revisions are the versions of its Decision, and the log can only say what
//! applied on a day while every landing keeps them in order. See
//! `docs/explanation/authoring-decision-records.md`.

use std::collections::BTreeMap;

use pb::{DecisionStatus, EntityKind};
use trogon_atlas_core::{agent_metadata, authored_date::AuthoredDate};
use trogon_atlas_proto as pb;

use crate::approval::{vouched_documents, ApprovalPolicy};

/// One write of a landing: the entity it stores, or none for a delete.
#[derive(Debug, Clone, Copy)]
pub struct Write<'a> {
    pub kind: EntityKind,
    pub id: &'a pb::Id,
    pub entity: Option<&'a pb::Entity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Only the newest revision may be in force.
    OneInForce,
    /// An approved revision states the day it was decided.
    DateMissing,
    /// A revision is not decided before the one it follows.
    DateOrder,
    /// What an older revision was approved with stays as it was.
    OlderRevisionInUse,
    /// An adopted revision stays in the history of its record.
    RevisionDeleted,
}

impl Rule {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::OneInForce => "one_in_force",
            Self::DateMissing => "date_missing",
            Self::DateOrder => "date_order",
            Self::OlderRevisionInUse => "older_revision_in_use",
            Self::RevisionDeleted => "revision_deleted",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    pub rule: Rule,
    pub kind: EntityKind,
    pub id: pb::Id,
    pub message: String,
    /// The revision that uses the Document at fault. The caller may not be
    /// allowed to see it, so the message does not name it.
    pub used_by: Option<pb::Id>,
}

type Name = (String, String);
type Exact = (String, String, u64);
/// The versions a landing writes, and whether each was already adopted with no
/// date. Marking such a revision superseded writes it again, and nobody can be
/// asked for a day that was never recorded.
type Written = BTreeMap<u64, bool>;

fn name(id: &pb::Id) -> Name {
    (id.namespace.clone(), id.slug.clone())
}

fn exact(id: &pb::Id) -> Exact {
    (id.namespace.clone(), id.slug.clone(), id.version)
}

fn label(id: &pb::Id) -> String {
    format!("{}/{}@{}", id.namespace, id.slug, id.version)
}

fn decision(entity: &pb::Entity) -> Option<&pb::Decision> {
    match &entity.kind {
        Some(pb::entity::Kind::Decision(decision)) => Some(decision),
        _ => None,
    }
}

fn adopted(entity: &pb::Entity) -> bool {
    decision(entity).is_some_and(|decision| {
        matches!(
            decision.status(),
            DecisionStatus::Accepted | DecisionStatus::Superseded | DecisionStatus::Deprecated
        )
    })
}

fn decided_on(entity: &pb::Entity) -> Option<AuthoredDate> {
    decision(entity)?.decided_on.as_ref()?.value.parse().ok()
}

fn is_record(entity: &pb::Entity) -> bool {
    agent_metadata::record_profile(entity).is_ok_and(|profile| profile.is_some())
}

/// Refuse a landing that would break the history of a record in a namespace
/// that requires approval. `stored` holds, as they are before the landing,
/// every version of the Decisions it writes and the Documents it writes. When
/// it changes one of those Documents, it holds every Decision that needs
/// approval, with its text, since any of them can use that Document. Dates are
/// required only of a landing someone approves: the day is then known, while a
/// bulk load can hold records whose day nobody wrote down.
///
/// # Errors
///
/// The first rule the landing breaks.
pub fn check<'a>(
    policy: &ApprovalPolicy,
    stored: impl IntoIterator<Item = &'a pb::Entity>,
    writes: &[Write<'a>],
    dates_required: bool,
) -> Result<(), Broken> {
    let mut families: BTreeMap<Name, BTreeMap<u64, &pb::Entity>> = BTreeMap::new();
    let mut documents: BTreeMap<Exact, &pb::Entity> = BTreeMap::new();
    for entity in stored {
        match &entity.kind {
            Some(pb::entity::Kind::Decision(value)) => {
                if let Some(id) = governed(policy, EntityKind::Decision, value.id.as_ref()) {
                    families
                        .entry(name(id))
                        .or_default()
                        .insert(id.version, entity);
                }
            }
            Some(pb::entity::Kind::Document(value)) => {
                if let Some(id) = governed(policy, EntityKind::Document, value.id.as_ref()) {
                    documents.insert(exact(id), entity);
                }
            }
            _ => {}
        }
    }

    let mut touched: BTreeMap<Name, Written> = BTreeMap::new();
    let mut replaced: Vec<(Write, &pb::Entity)> = Vec::new();
    for write in writes {
        if governed(policy, write.kind, Some(write.id)).is_none()
            || write.kind != EntityKind::Decision
        {
            continue;
        }
        let versions = families.entry(name(write.id)).or_default();
        let before = match write.entity {
            Some(entity) => versions.insert(write.id.version, entity),
            None => versions.remove(&write.id.version),
        };
        let undated = before.is_some_and(|before| adopted(before) && decided_on(before).is_none());
        touched
            .entry(name(write.id))
            .or_default()
            .insert(write.id.version, undated);
        if let Some(before) = before.filter(|before| adopted(before) && is_record(before)) {
            replaced.push((*write, before));
        }
    }

    for (write, before) in replaced {
        check_replaced(&families, write, before)?;
    }
    for (family, written) in &touched {
        if let Some(versions) = families.get(family) {
            check_family(versions, written, dates_required)?;
        }
    }
    check_older_revisions(&families, &documents, writes)
}

/// What may replace a revision that was adopted. `before` is what is stored.
fn check_replaced(
    families: &BTreeMap<Name, BTreeMap<u64, &pb::Entity>>,
    write: Write,
    before: &pb::Entity,
) -> Result<(), Broken> {
    let broken = |rule, message: &str| {
        Err(Broken {
            rule,
            kind: EntityKind::Decision,
            id: write.id.clone(),
            message: format!("{} {message}", label(write.id)),
            used_by: None,
        })
    };
    let newest = families
        .get(&name(write.id))
        .and_then(|versions| versions.keys().next_back());
    match write.entity {
        // Without any version left, the whole record goes.
        None if newest.is_none() => Ok(()),
        None => broken(
            Rule::RevisionDeleted,
            "was adopted, so it stays in the history of its record",
        ),
        Some(after) if !adopted(after) => broken(
            Rule::RevisionDeleted,
            "was adopted, and any other status would claim it never applied; mark it deprecated \
             to retire it",
        ),
        Some(after)
            if newest != Some(&write.id.version)
                && vouched_documents(before) != vouched_documents(after) =>
        {
            broken(
                Rule::OlderRevisionInUse,
                "is an older revision and was approved with another text; change the text in a new \
                 revision",
            )
        }
        Some(_) => Ok(()),
    }
}

fn governed<'a>(
    policy: &ApprovalPolicy,
    kind: EntityKind,
    id: Option<&'a pb::Id>,
) -> Option<&'a pb::Id> {
    id.filter(|id| policy.governs(kind, &id.namespace))
}

fn check_family(
    versions: &BTreeMap<u64, &pb::Entity>,
    written: &Written,
    dates_required: bool,
) -> Result<(), Broken> {
    if !versions.values().any(|entity| is_record(entity)) {
        return Ok(());
    }
    let broken = |rule, version: u64, message: String| {
        let id = versions
            .get(&version)
            .and_then(|entity| decision(entity)?.id.clone())
            .unwrap_or_default();
        Err(Broken {
            rule,
            kind: EntityKind::Decision,
            message: format!("{} {message}", label(&id)),
            id,
            used_by: None,
        })
    };
    let revisions: Vec<(u64, &pb::Entity)> = versions
        .iter()
        .filter(|(_, entity)| adopted(entity))
        .map(|(version, entity)| (*version, *entity))
        .collect();
    let (Some(newest), Some((latest, _))) = (versions.keys().next_back(), revisions.last()) else {
        return Ok(());
    };
    if newest != latest {
        return broken(
            Rule::OneInForce,
            *newest,
            format!(
                "is not adopted, and would hide revision {latest}, which is; keep it on its branch \
                 until it is"
            ),
        );
    }
    let in_force = revisions.iter().rev().skip(1).find(|(_, entity)| {
        decision(entity).is_some_and(|value| value.status() == DecisionStatus::Accepted)
    });
    if let Some((older, _)) = in_force {
        return broken(
            Rule::OneInForce,
            *older,
            format!("would still be in force beside revision {latest}; mark it superseded"),
        );
    }

    let mut previous: Option<(u64, AuthoredDate)> = None;
    for (version, entity) in revisions {
        let Some(day) = decided_on(entity) else {
            if dates_required && written.get(&version) == Some(&false) {
                return broken(
                    Rule::DateMissing,
                    version,
                    "does not state decided_on, the day it was decided".to_string(),
                );
            }
            continue;
        };
        if let Some((before, earlier)) = &previous {
            if day < *earlier && (written.contains_key(&version) || written.contains_key(before)) {
                return broken(
                    Rule::DateOrder,
                    version,
                    format!("was decided on {day}, before revision {before} on {earlier}"),
                );
            }
        }
        previous = Some((version, day));
    }
    Ok(())
}

/// A text or a file that an older revision was approved with can be corrected
/// only as a new version, so what the older revision says does not change.
fn check_older_revisions(
    families: &BTreeMap<Name, BTreeMap<u64, &pb::Entity>>,
    documents: &BTreeMap<Exact, &pb::Entity>,
    writes: &[Write],
) -> Result<(), Broken> {
    let changed: BTreeMap<Exact, &pb::Id> = writes
        .iter()
        .filter(|write| write.kind == EntityKind::Document)
        .filter(|write| {
            documents
                .get(&exact(write.id))
                .is_some_and(|before| changes_content(before, write.entity))
        })
        .map(|write| (exact(write.id), write.id))
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    for versions in families.values() {
        for entity in versions.values().rev().skip(1) {
            if !adopted(entity) {
                continue;
            }
            let texts = vouched_documents(entity).unwrap_or_default();
            let files = texts
                .iter()
                .filter_map(|text| documents.get(&exact(text)))
                .flat_map(|text| vouched_documents(text).unwrap_or_default());
            let used = texts
                .iter()
                .cloned()
                .chain(files)
                .find_map(|document| changed.get(&exact(&document)));
            if let Some(id) = used {
                return Err(Broken {
                    rule: Rule::OlderRevisionInUse,
                    kind: EntityKind::Document,
                    id: (*id).clone(),
                    message: format!(
                        "{} is what an older revision was approved with; change it as a new version",
                        label(id)
                    ),
                    used_by: decision(entity).and_then(|value| value.id.clone()),
                });
            }
        }
    }
    Ok(())
}

/// Whether a write changes a Document's bytes or the files it lists, or
/// deletes it. A title, a subject or an annotation can change without changing
/// what was approved.
#[must_use]
pub fn changes_content(before: &pb::Entity, after: Option<&pb::Entity>) -> bool {
    let body = |entity: &pb::Entity| match &entity.kind {
        Some(pb::entity::Kind::Document(document)) => document.body.clone(),
        _ => None,
    };
    after.is_none_or(|after| {
        body(before) != body(after) || vouched_documents(before) != vouched_documents(after)
    })
}

#[cfg(test)]
mod tests;
