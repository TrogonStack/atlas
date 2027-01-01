//! Writes the decision records Atlas holds into a repository as Markdown, and
//! checks that the files there still are what Atlas would write.
//!
//! Reading, rendering and writing are separate steps. Rendering touches
//! neither the server nor the disk, so the same records always give the same
//! bytes. See `docs/how-to/generate-decision-record-files.md`.

mod catalog;
mod files;
mod landing;
mod layout;
mod markdown;
mod path;
mod record;
mod request;

use std::collections::BTreeMap;

use anyhow::Result;
pub use catalog::{fetch, Catalog};
pub use files::{destination, sync, FileOutcome, Mode, Outcome, Report};
pub use landing::{approval_of, land, request_approval, LandReport, Landing, Refusal, Requested};
pub use layout::{Layout, LAYOUT_VERSION};
pub use path::RecordPath;
pub use record::RenderedRecord;
pub use request::ApprovalRequest;

use crate::export::entity_label;

/// Render every record of the log, in identifier order. One record that
/// cannot be rendered fails the whole log, and the error names every such
/// record: a partial set of files would read as the whole log.
pub fn render_log(layout: &Layout, catalog: &Catalog) -> Result<Vec<RenderedRecord>> {
    let records = render_records(layout, catalog)?;
    if records.is_empty() {
        crate::invalid_input!(
            "decision log {:?} has no records in namespace {:?}, or this credential cannot see them",
            layout.log,
            layout.namespace
        );
    }
    Ok(records)
}

/// [`render_log`], for a caller that expects a log to start out empty.
fn render_records(layout: &Layout, catalog: &Catalog) -> Result<Vec<RenderedRecord>> {
    let mut rendered = BTreeMap::new();
    let mut folders = BTreeMap::new();
    let mut problems = Vec::new();
    for versions in catalog.families(&layout.namespace) {
        let Some(current) = versions.last() else {
            continue;
        };
        let outcome = record::record_of(layout, current).and_then(|record| {
            record
                .map(|record| record::render(layout, catalog, &record, &versions))
                .transpose()
        });
        match outcome {
            Ok(None) => {}
            Ok(Some(record)) => {
                let folder = path::collision_key(&record.record_id);
                if let Some(taken) = folders.insert(folder, record.record_id.clone()) {
                    problems.push(format!(
                        "{}: its folder {} collides with {taken}",
                        entity_label(current),
                        record.record_id
                    ));
                }
                rendered.insert(record.record_id.clone(), record);
            }
            Err(problem) => problems.push(format!("{}: {problem}", entity_label(current))),
        }
    }
    if !problems.is_empty() {
        crate::invalid_input!(
            "nothing was written, because these records cannot be rendered:\n  {}",
            problems.join("\n  ")
        );
    }
    Ok(rendered.into_values().collect())
}

#[cfg(test)]
mod tests;
