use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use serde::Serialize;

use super::{
    path::{collision_key, RecordPath},
    record::GENERATED_MARK,
    Layout, RenderedRecord,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Change nothing.
    Check,
    /// Write what differs. Files Atlas does not have stay, unless `prune`.
    Write { prune: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Written,
    Removed,
    /// The file is missing or is not what Atlas renders.
    Differs,
    /// Atlas has no such file for the record.
    NotInAtlas,
    /// The folder should have a record, and Atlas has none by that name.
    NoRecord,
}

impl Outcome {
    fn is_settled(self) -> bool {
        matches!(self, Self::Written | Self::Removed)
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Written => "written",
            Self::Removed => "removed",
            Self::Differs => "differs from Atlas",
            Self::NotInAtlas => "not in Atlas",
            Self::NoRecord => "no record in Atlas",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileOutcome {
    pub path: String,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub records: usize,
    pub files: Vec<FileOutcome>,
    /// Folders written by hand, whose records Atlas does not have yet.
    pub not_loaded: Vec<String>,
    /// Whether the repository now matches Atlas.
    pub matches: bool,
}

impl Report {
    /// What is wrong with one record's folder.
    pub(super) fn of_record<'a>(
        &'a self,
        layout: &Layout,
        record_id: &str,
    ) -> impl Iterator<Item = &'a FileOutcome> {
        let folder = layout.folder(record_id);
        self.files.iter().filter(move |file| {
            file.path
                .strip_prefix(&folder)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }

    pub fn render_text(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        for file in &self.files {
            let _ = writeln!(out, "{}: {}", file.outcome.describe(), file.path);
        }
        let verdict = match (self.matches, self.records) {
            (true, 1) => "record matches Atlas",
            (true, _) => "records match Atlas",
            (false, 1) => "record, and the files do not match Atlas",
            (false, _) => "records, and the files do not match Atlas",
        };
        let _ = writeln!(out, "{} {verdict}", self.records);
        match self.not_loaded.len() {
            0 => {}
            1 => out.push_str("1 folder is not in Atlas yet and was left alone\n"),
            count => {
                let _ = writeln!(
                    out,
                    "{count} folders are not in Atlas yet and were left alone"
                );
            }
        }
        out
    }
}

/// The directory of the record folders. It does not have to exist yet.
pub fn destination(repository: &Path, layout: &Layout) -> Result<PathBuf> {
    let mut directory = repository.to_path_buf();
    if !directory.is_dir() {
        return Err(not_a_directory(&directory));
    }
    for part in layout.directory.split('/') {
        directory.push(part);
        refuse_link(&directory)?;
        if directory.exists() && !directory.is_dir() {
            return Err(not_a_directory(&directory));
        }
    }
    Ok(directory)
}

/// Bring the repository in line with the rendered records, or say where it
/// is not.
pub fn sync(
    repository: &Path,
    layout: &Layout,
    records: &[RenderedRecord],
    mode: Mode,
) -> Result<Report> {
    let directory = destination(repository, layout)?;
    // Read every folder first, so a problem in one leaves all untouched.
    let folders = records
        .iter()
        .map(|record| files_under(&directory.join(&record.record_id)))
        .collect::<Result<Vec<_>>>()?;

    let mut not_loaded = Vec::new();
    let mut files = Vec::new();
    for name in folders_in(&directory)? {
        if records.iter().any(|record| record.record_id == name) {
            continue;
        }
        let taken = collision_key(&name);
        if let Some(record) = records
            .iter()
            .find(|record| collision_key(&record.record_id) == taken)
        {
            crate::invalid_input!(
                "{} and record {} differ only in case, and some file systems hold only one of them; rename or remove the folder",
                layout.folder(&name),
                record.record_id
            );
        }
        if layout.complete || is_generated(&directory.join(&name).join("README.md"))? {
            files.push(FileOutcome {
                path: layout.folder(&name),
                outcome: Outcome::NoRecord,
            });
        } else {
            not_loaded.push(name);
        }
    }

    for (record, present) in records.iter().zip(folders) {
        let folder = directory.join(&record.record_id);
        let mut push = |path: &str, outcome| {
            files.push(FileOutcome {
                path: format!("{}/{path}", layout.folder(&record.record_id)),
                outcome,
            });
        };
        let expected: BTreeMap<&str, &Vec<u8>> = record
            .files
            .iter()
            .map(|(path, content)| (RecordPath::as_str(path), content))
            .collect();
        for path in present
            .iter()
            .filter(|path| !expected.contains_key(path.as_str()))
        {
            if mode == (Mode::Write { prune: true }) {
                let target = folder.join(path);
                fs::remove_file(&target)
                    .with_context(|| format!("removing {}", target.display()))?;
                remove_empty_parents(&folder, &target);
                push(path, Outcome::Removed);
            } else {
                push(path, Outcome::NotInAtlas);
            }
        }
        for (path, content) in expected {
            let target = folder.join(path);
            if read(&target)?.as_ref() == Some(content) {
                continue;
            }
            if mode == Mode::Check {
                push(path, Outcome::Differs);
                continue;
            }
            replace(&target, content).with_context(|| format!("writing {}", target.display()))?;
            push(path, Outcome::Written);
        }
    }

    let matches = files.iter().all(|file| file.outcome.is_settled());
    Ok(Report {
        records: records.len(),
        files,
        not_loaded,
        matches,
    })
}

/// Put a whole new file at `target`. Writing into the one that is there could
/// change a file elsewhere that shares its content through a hard link.
pub(super) fn replace(target: &Path, content: &[u8]) -> io::Result<()> {
    let folder = target.parent().unwrap_or(target);
    fs::create_dir_all(folder)?;
    // Created like any other file, because the default for a temporary one is
    // readable by its owner only. The dot hides it if the run is interrupted.
    let mut file = tempfile::Builder::new()
        .prefix(".adr-render-")
        .make_in(folder, |path| fs::File::create_new(path))?;
    file.write_all(content)?;
    if let Ok(present) = fs::metadata(target) {
        file.as_file().set_permissions(present.permissions())?;
    }
    file.persist(target)?;
    Ok(())
}

/// A new file can need the name of a directory whose last file just went.
fn remove_empty_parents(folder: &Path, removed: &Path) {
    for parent in removed.ancestors().skip(1) {
        // Removing a directory that still holds something fails, which is the
        // sign to stop.
        if parent == folder || fs::remove_dir(parent).is_err() {
            break;
        }
    }
}

/// The file's content, or none when there is no file by that name, even if
/// something else is in its way.
pub(super) fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    use io::ErrorKind::{IsADirectory, NotADirectory, NotFound};
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if matches!(e.kind(), NotFound | IsADirectory | NotADirectory) => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

fn not_a_directory(path: &Path) -> anyhow::Error {
    crate::failure::invalid_input(format!("{} is not a directory", path.display()))
}

/// Writing through a link could change a file outside the repository.
pub(super) fn refuse_link(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_symlink() => {
            crate::invalid_input!(
                "{} is a symbolic link; replace it with real files",
                path.display()
            )
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Files below a record's folder, relative to it, hidden ones left out.
fn files_under(folder: &Path) -> Result<Vec<String>> {
    refuse_link(folder)?;
    let mut found = Vec::new();
    let mut open: Vec<(PathBuf, String)> = vec![(folder.to_path_buf(), String::new())];
    while let Some((directory, prefix)) = open.pop() {
        for (name, is_directory) in entries(&directory)? {
            let path = directory.join(&name);
            refuse_link(&path)?;
            if is_directory {
                open.push((path, format!("{prefix}{name}/")));
            } else {
                found.push(format!("{prefix}{name}"));
            }
        }
    }
    found.sort();
    Ok(found)
}

pub(super) fn folders_in(directory: &Path) -> Result<Vec<String>> {
    Ok(entries(directory)?
        .into_iter()
        .filter_map(|(name, is_directory)| is_directory.then_some(name))
        .collect())
}

/// Visible entries in name order; none when the directory does not exist.
fn entries(directory: &Path) -> Result<Vec<(String, bool)>> {
    let listing = match fs::read_dir(directory) {
        Ok(listing) => listing,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => {
            return Err(not_a_directory(directory))
        }
        Err(e) => return Err(e).with_context(|| format!("reading {}", directory.display())),
    };
    let mut found = Vec::new();
    for entry in listing {
        let entry = entry.with_context(|| format!("reading {}", directory.display()))?;
        let name = entry.file_name();
        if name.as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let name = name.into_string().or_else(|name| {
            crate::invalid_input!(
                "{} holds {name:?}, whose name is not UTF-8; rename or remove it",
                directory.display()
            )
        })?;
        found.push((name, entry.file_type()?.is_dir()));
    }
    found.sort();
    Ok(found)
}

fn is_generated(readme: &Path) -> Result<bool> {
    refuse_link(readme)?;
    let content = read(readme)?.unwrap_or_default();
    Ok(content.starts_with(format!("---\n{GENERATED_MARK}\n").as_bytes()))
}
