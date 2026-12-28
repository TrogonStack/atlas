use std::fmt;

use unicode_normalization::UnicodeNormalization as _;

const README: &str = "README.md";
const FOLDERS: [&str; 3] = ["assets", "references", "scripts"];

/// A file inside a record's folder: its `README.md`, or a file under
/// `assets`, `references` or `scripts`. It can never leave the folder.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecordPath(String);

impl RecordPath {
    pub fn readme() -> Self {
        Self(README.to_string())
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut parts = raw.split('/');
        let folder = parts.next().unwrap_or_default();
        let rest: Vec<&str> = parts.collect();
        if !FOLDERS.contains(&folder) || rest.is_empty() {
            return Err(format!(
                "{raw:?} is not a file under {}",
                FOLDERS.join(", ")
            ));
        }
        // Names starting with a dot cover `.` and `..`, and leave tools'
        // hidden files out of what the check compares.
        let unsafe_part = rest.iter().any(|part| {
            part.is_empty()
                || part.starts_with('.')
                || part.contains(|c: char| c.is_control() || c == '\\' || c == ':')
        });
        if unsafe_part {
            return Err(format!("{raw:?} is not a safe file path"));
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether both cannot exist in one folder: the same name to some file
    /// system, or a file where the other needs a directory.
    pub fn collides_with(&self, other: &Self) -> bool {
        let (a, b) = (collision_key(&self.0), collision_key(&other.0));
        a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
    }
}

/// Names with the same key are one name to a file system that ignores case and
/// the way an accent is encoded, as macOS does by default.
pub fn collision_key(name: &str) -> String {
    name.nfd().flat_map(char::to_lowercase).nfc().collect()
}

impl fmt::Display for RecordPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
