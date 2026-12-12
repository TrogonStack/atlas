use std::path::PathBuf;

use anyhow::Result;

use super::{SourceFile, MAX_FILES, MAX_TOTAL_BYTES};
use crate::failure::invalid_input;

fn io_error(path: &std::path::Path, error: &std::io::Error) -> anyhow::Error {
    invalid_input(format!("{}: {error}", path.display()))
}

/// Expand files and directories into source files. A directory contributes
/// its `*.md` files, not recursively, in name order. Files given directly
/// are taken as they are, in the order given.
pub fn read_sources(paths: &[PathBuf]) -> Result<Vec<SourceFile>> {
    let mut files: Vec<PathBuf> = Vec::new();
    for path in paths {
        let metadata = std::fs::metadata(path).map_err(|error| io_error(path, &error))?;
        if metadata.is_dir() {
            let mut found = Vec::new();
            for entry in std::fs::read_dir(path).map_err(|error| io_error(path, &error))? {
                let candidate = entry.map_err(|error| io_error(path, &error))?.path();
                let is_markdown = candidate
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
                if is_markdown && candidate.is_file() {
                    found.push(candidate);
                }
            }
            found.sort();
            files.extend(found);
        } else {
            files.push(path.clone());
        }
        if files.len() > MAX_FILES {
            return Err(invalid_input(format!(
                "more than {MAX_FILES} source files; split the log across runs"
            )));
        }
    }
    let mut total = 0usize;
    let mut sources = Vec::with_capacity(files.len());
    for file in files {
        let len = std::fs::metadata(&file)
            .map_err(|error| io_error(&file, &error))?
            .len();
        total = total.saturating_add(usize::try_from(len).unwrap_or(usize::MAX));
        if total > MAX_TOTAL_BYTES {
            return Err(invalid_input(format!(
                "source files exceed {MAX_TOTAL_BYTES} bytes"
            )));
        }
        let content = std::fs::read_to_string(&file).map_err(|error| io_error(&file, &error))?;
        sources.push(SourceFile {
            name: file.to_string_lossy().into_owned(),
            content,
        });
    }
    Ok(sources)
}
