use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{SourceFile, MAX_FILES, MAX_TOTAL_BYTES};
use crate::failure::invalid_input;

fn io_error(path: &Path, error: &std::io::Error) -> anyhow::Error {
    invalid_input(format!("{}: {error}", path.display()))
}

/// The files read for a plan, and the paths left unread because they are
/// symbolic links.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources {
    pub files: Vec<SourceFile>,
    /// Symbolic links met in the scan, in name order. They are never
    /// followed, so a link cannot pull a file from outside the named paths
    /// into a plan. The plan report lists them so the skip is visible.
    pub skipped: Vec<String>,
}

fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Expand files and directories into source files. A directory contributes
/// its `*.md` files, not recursively, in name order. Files given directly
/// are taken as they are, in the order given. A symbolic link, given
/// directly or found in a directory, is skipped and listed in
/// [`Sources::skipped`].
pub fn read_sources(paths: &[PathBuf]) -> Result<Sources> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut skipped = Vec::new();
    for path in paths {
        // `link/` and `link/.` resolve through the link, so test the link
        // itself by dropping trailing separators and `.` components.
        let named: PathBuf = path.components().collect();
        let metadata = std::fs::symlink_metadata(&named).map_err(|error| io_error(path, &error))?;
        if metadata.file_type().is_symlink() {
            skipped.push(display(path));
        } else if metadata.is_dir() {
            let mut found = Vec::new();
            for entry in std::fs::read_dir(path).map_err(|error| io_error(path, &error))? {
                let entry = entry.map_err(|error| io_error(path, &error))?;
                let candidate = entry.path();
                let is_markdown = candidate
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
                if !is_markdown {
                    continue;
                }
                let kind = entry
                    .file_type()
                    .map_err(|error| io_error(&candidate, &error))?;
                if kind.is_symlink() {
                    skipped.push(display(&candidate));
                } else if kind.is_file() {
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
        let len = std::fs::symlink_metadata(&file)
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
            name: display(&file),
            content,
        });
    }
    skipped.sort();
    skipped.dedup();
    Ok(Sources {
        files: sources,
        skipped,
    })
}
