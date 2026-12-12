use serde::Serialize;
use serde_json::Value;

use super::mapping::ConsequenceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Template {
    Nygard,
    Madr,
    Other,
}

impl Template {
    pub fn name(self) -> &'static str {
        match self {
            Self::Nygard => "nygard",
            Self::Madr => "madr",
            Self::Other => "other",
        }
    }
}

/// A reference to another record as the source wrote it: the file a link
/// points at, the number that file name starts with, and every number the
/// label or text names. Resolution happens against the plan, never here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRef {
    pub display: String,
    pub file: Option<String>,
    pub file_id: Option<String>,
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedOption {
    pub title: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedConsequence {
    pub text: String,
    pub kind: Option<ConsequenceKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub field: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct ParsedRecord {
    pub file: String,
    pub template: Template,
    /// The number at the start of the file name, else the number of the
    /// first heading.
    pub record_id: Option<String>,
    /// The number at the start of the file name, if any.
    pub file_number: Option<String>,
    /// The number of the first heading, if any, such as `5` in `# 5. Title`.
    pub heading_number: Option<String>,
    pub title: Option<String>,
    pub source_status: Option<String>,
    pub status_keyword: Option<String>,
    pub replacements: Vec<LinkRef>,
    pub amends: Vec<LinkRef>,
    pub context: Option<String>,
    pub rationale: Option<String>,
    pub options: Vec<ParsedOption>,
    pub chosen_option: Option<String>,
    pub consequences: Vec<ParsedConsequence>,
    pub date: Option<String>,
    pub deciders: Vec<String>,
    pub consulted: Vec<String>,
    pub informed: Vec<String>,
    pub problems: Vec<Problem>,
}

struct Heading {
    level: usize,
    text: String,
    line: usize,
}

struct Section {
    intro: String,
    full: String,
    subs: Vec<(String, String)>,
}

struct Document<'a> {
    lines: Vec<&'a str>,
    headings: Vec<Heading>,
}

fn is_fence(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

fn heading_of(line: &str) -> Option<(usize, String)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &line[hashes..];
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let text = rest.trim();
    let open = text.trim_end_matches('#');
    // A closing run of `#` counts only after a space or tab, or when the
    // content is nothing but `#`s.
    let text = if open.is_empty() || open.ends_with([' ', '\t']) {
        open.trim()
    } else {
        text
    };
    Some((hashes, text.to_string()))
}

impl<'a> Document<'a> {
    fn new(body: &'a str) -> Self {
        let lines: Vec<&str> = body.lines().collect();
        let mut headings = Vec::new();
        let mut fenced = false;
        for (index, line) in lines.iter().enumerate() {
            if is_fence(line) {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            if let Some((level, text)) = heading_of(line) {
                headings.push(Heading {
                    level,
                    text,
                    line: index,
                });
            }
        }
        Self { lines, headings }
    }

    fn slice(&self, from: usize, to: usize) -> String {
        self.lines[from..to].join("\n").trim().to_string()
    }

    fn end_of(&self, position: usize, max_level: usize) -> usize {
        self.headings[position + 1..]
            .iter()
            .find(|h| h.level <= max_level)
            .map_or(self.lines.len(), |h| h.line)
    }

    fn title_heading(&self) -> Option<&str> {
        self.headings
            .iter()
            .find(|h| h.level == 1)
            .map(|h| h.text.as_str())
    }

    fn section(&self, names: &[&str]) -> Option<Section> {
        let position = self
            .headings
            .iter()
            .position(|h| h.level == 2 && names.contains(&h.text.to_ascii_lowercase().as_str()))?;
        let start = self.headings[position].line + 1;
        let end = self.end_of(position, 2);
        let first_inner = self.headings[position + 1..]
            .iter()
            .find(|h| h.line < end)
            .map_or(end, |h| h.line);
        let mut subs = Vec::new();
        for (offset, heading) in self.headings[position + 1..].iter().enumerate() {
            if heading.line >= end {
                break;
            }
            if heading.level == 3 {
                let sub_end = self.end_of(position + 1 + offset, 3).min(end);
                subs.push((heading.text.clone(), self.slice(heading.line + 1, sub_end)));
            }
        }
        Some(Section {
            intro: self.slice(start, first_inner),
            full: self.slice(start, end),
            subs,
        })
    }
}

fn split_front_matter(text: &str) -> (Option<&str>, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return (None, text);
    };
    if first.trim_end() != "---" {
        return (None, text);
    }
    let mut offset = first.len();
    for line in lines {
        let trimmed = line.trim_end();
        if trimmed == "---" || trimmed == "..." {
            return (
                Some(&text[first.len()..offset]),
                &text[offset + line.len()..],
            );
        }
        offset += line.len();
    }
    (None, text)
}

/// A list marker line: how far the marker is indented, the column where the
/// item content starts, and that content.
fn strip_marker(line: &str) -> Option<(usize, usize, &str)> {
    let trimmed = line.trim_start_matches(' ');
    let indent = line.len() - trimmed.len();
    if indent > 3 {
        return None;
    }
    let width = if ["* ", "- ", "+ "]
        .iter()
        .any(|marker| trimmed.starts_with(marker))
    {
        1
    } else {
        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || digits >= trimmed.len() {
            return None;
        }
        let after = &trimmed[digits..];
        if !(after.starts_with(". ") || after.starts_with(") ")) {
            return None;
        }
        digits + 1
    };
    let after = &trimmed[width..];
    let spaces = after.bytes().take_while(|b| *b == b' ').count();
    // Five or more spaces make the content an indented code block, so the
    // content column sits one space after the marker.
    let gap = if spaces > 4 { 1 } else { spaces };
    Some((indent, indent + width + gap, &after[spaces..]))
}

/// Top-level list items: a marker at the list's own indentation opens an
/// item. A marker indented to the current item's content column is nested
/// in it, and every line that opens no item continues it.
fn list_items(text: &str) -> Vec<String> {
    let mut items: Vec<Vec<&str>> = Vec::new();
    let mut content_column = 0;
    let mut fenced = false;
    for line in text.lines() {
        if is_fence(line) {
            fenced = !fenced;
        }
        if !fenced {
            if let Some((indent, column, rest)) = strip_marker(line) {
                if items.is_empty() || indent < content_column {
                    content_column = column;
                    items.push(vec![rest.trim()]);
                    continue;
                }
            }
        }
        if let Some(last) = items.last_mut() {
            last.push(line.trim());
        }
    }
    items
        .into_iter()
        .map(|lines| lines.join("\n").trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

fn paragraphs(text: &str) -> Vec<String> {
    text.split("\n\n")
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

fn consequence_kind(text: &str) -> Option<ConsequenceKind> {
    let lower = text.trim_start().to_ascii_lowercase();
    if lower.starts_with("good, because") {
        Some(ConsequenceKind::Benefit)
    } else if lower.starts_with("bad, because") {
        Some(ConsequenceKind::Cost)
    } else if lower.starts_with("neutral, because") {
        Some(ConsequenceKind::Neutral)
    } else {
        None
    }
}

fn digit_runs(text: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            current.push(ch);
        } else if !current.is_empty() {
            runs.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        runs.push(current);
    }
    runs
}

/// A URL with a scheme or a network location names a document elsewhere,
/// not a file next to the source.
fn is_absolute_url(url: &str) -> bool {
    let url = url.trim();
    if url.starts_with("//") {
        return true;
    }
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn basename(url: &str) -> Option<String> {
    if is_absolute_url(url) {
        return None;
    }
    let path = url.split(['#', '?']).next().unwrap_or(url);
    let name = path.rsplit('/').next().unwrap_or(path).trim();
    (name.to_ascii_lowercase().ends_with(".md")).then(|| name.to_string())
}

fn links_in(text: &str) -> Vec<LinkRef> {
    let mut found = Vec::new();
    let mut rest = text;
    let mut cursor_text = String::new();
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find("](") else {
            break;
        };
        let label = &after[..close];
        let tail = &after[close + 2..];
        let Some(end) = tail.find(')') else {
            break;
        };
        let url = &tail[..end];
        let file = basename(url);
        found.push(LinkRef {
            display: label.trim().to_string(),
            file_id: file.as_deref().and_then(leading_digits),
            file,
            ids: digit_runs(label),
        });
        cursor_text.push_str(&rest[..open]);
        rest = &tail[end + 1..];
    }
    if !found.is_empty() {
        return found;
    }
    text.split([',', ';'])
        .flat_map(|piece| piece.split(" and "))
        .filter_map(|piece| {
            let piece = piece.trim().trim_end_matches('.');
            let ids = digit_runs(piece);
            if ids.is_empty() {
                return None;
            }
            let file = piece.split_whitespace().find_map(basename);
            Some(LinkRef {
                display: piece.to_string(),
                file_id: file.as_deref().and_then(leading_digits),
                file,
                ids,
            })
        })
        .collect()
}

struct StatusLines {
    label: Option<String>,
    replacements: Vec<LinkRef>,
    amends: Vec<LinkRef>,
}

fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let head = line.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        let rest = &line[prefix.len()..];
        if rest.is_empty() || rest.starts_with([' ', ':', '\t']) {
            return Some(rest.trim_start_matches([':', ' ', '\t']));
        }
    }
    None
}

fn status_lines<'a>(lines: impl Iterator<Item = &'a str>) -> StatusLines {
    let mut label = None;
    let mut replacements = Vec::new();
    let mut amends = Vec::new();
    for raw in lines {
        let line = raw.trim().trim_start_matches(['*', '-', '+']).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(line, "superseded by") {
            replacements.extend(links_in(rest));
        } else if let Some(rest) = strip_prefix_ci(line, "amends") {
            amends.extend(links_in(rest));
            continue;
        } else if strip_prefix_ci(line, "amended by").is_some()
            || strip_prefix_ci(line, "supersedes").is_some()
        {
            continue;
        }
        if label.is_none() {
            label = Some(line.to_string());
        }
    }
    StatusLines {
        label,
        replacements,
        amends,
    }
}

fn names(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(text)) => text
            .split(',')
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .collect(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn chosen_option(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let start = lower.find("chosen option:")? + "chosen option:".len();
    let rest = text[start..].trim_start();
    let mut chars = rest.chars();
    let open = chars.next()?;
    let close = match open {
        '"' => '"',
        '\u{201c}' => '\u{201d}',
        _ => return None,
    };
    let body: String = chars.take_while(|c| *c != close).collect();
    let body = body.trim();
    (!body.is_empty()).then(|| body.to_string())
}

fn leading_digits(text: &str) -> Option<String> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

pub fn file_stem_number(name: &str) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    leading_digits(base)
}

pub fn parse_record(file: &str, text: &str) -> ParsedRecord {
    let mut problems = Vec::new();
    let (front_text, body) = split_front_matter(text);
    let front: Option<serde_json::Map<String, Value>> = match front_text {
        None => None,
        Some(yaml) => match serde_norway::from_str::<Value>(yaml) {
            Ok(Value::Object(map)) => Some(map),
            Ok(Value::Null) => None,
            _ => {
                problems.push(Problem {
                    field: "front matter",
                    detail: "the front matter is not a YAML mapping".into(),
                });
                None
            }
        },
    };
    let document = Document::new(body);

    let heading = document.title_heading();
    let (heading_number, title) = match heading {
        Some(text) => {
            let digits = leading_digits(text);
            match digits {
                Some(digits) if text[digits.len()..].starts_with('.') => (
                    Some(digits.clone()),
                    text[digits.len() + 1..].trim().to_string(),
                ),
                _ => (None, text.to_string()),
            }
        }
        None => (None, String::new()),
    };
    let title = (!title.is_empty()).then_some(title);

    let status_section = document.section(&["status"]);
    let context = document.section(&["context", "context and problem statement"]);
    let decision = document.section(&["decision"]);
    let outcome = document.section(&["decision outcome"]);
    let options_section = document.section(&["considered options"]);
    let pros_cons = document.section(&["pros and cons of the options"]);
    let consequence_section = document.section(&["consequences"]);

    let madr_headings =
        context_is_madr(&document) || outcome.is_some() || options_section.is_some();
    let template = if madr_headings {
        Template::Madr
    } else if heading_number.is_some() && status_section.is_some() {
        Template::Nygard
    } else {
        Template::Other
    };

    // The file name decides: tools name files by record number, and the
    // heading is free text a person may renumber by hand. The planner reports
    // a heading whose number differs.
    let file_number = file_stem_number(file);
    let record_id = file_number.clone().or_else(|| heading_number.clone());

    let status_source = match front.as_ref().and_then(|map| map.get("status")) {
        Some(Value::String(label)) => status_lines(std::iter::once(label.as_str())),
        Some(_) => {
            problems.push(Problem {
                field: "status",
                detail: "the front matter status is not text".into(),
            });
            StatusLines {
                label: None,
                replacements: Vec::new(),
                amends: Vec::new(),
            }
        }
        None => status_section.as_ref().map_or(
            StatusLines {
                label: None,
                replacements: Vec::new(),
                amends: Vec::new(),
            },
            |section| status_lines(section.full.lines()),
        ),
    };
    let status_keyword = status_source.label.as_ref().map(|label| {
        if strip_prefix_ci(label, "superseded by").is_some() {
            "superseded".to_string()
        } else {
            label.clone()
        }
    });

    let rationale = decision
        .as_ref()
        .map(|section| section.full.clone())
        .or_else(|| outcome.as_ref().map(|section| section.intro.clone()))
        .filter(|text| !text.is_empty());

    let consequence_text = consequence_section.map(|s| s.full).or_else(|| {
        outcome.as_ref().and_then(|section| {
            section
                .subs
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("consequences"))
                .map(|(_, text)| text.clone())
        })
    });
    let consequences = consequence_text
        .map(|text| {
            let items = list_items(&text);
            let items = if items.is_empty() {
                paragraphs(&text)
            } else {
                items
            };
            items
                .into_iter()
                .map(|text| ParsedConsequence {
                    kind: consequence_kind(&text),
                    text,
                })
                .collect()
        })
        .unwrap_or_default();

    let options = options_section
        .map(|section| {
            let described = pros_cons.as_ref();
            list_items(&section.full)
                .into_iter()
                .map(|item| {
                    let mut lines = item.lines();
                    let title = lines.next().unwrap_or_default().trim().to_string();
                    let rest = lines.collect::<Vec<_>>().join("\n").trim().to_string();
                    let description = if rest.is_empty() {
                        described.and_then(|section| {
                            section
                                .subs
                                .iter()
                                .find(|(name, _)| name.trim() == title)
                                .map(|(_, text)| text.clone())
                                .filter(|text| !text.is_empty())
                        })
                    } else {
                        Some(rest)
                    };
                    ParsedOption { title, description }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let chosen = rationale.as_deref().and_then(chosen_option);

    let date = match front.as_ref().and_then(|map| map.get("date")) {
        Some(Value::String(date)) => Some(date.trim().to_string()),
        Some(_) => {
            problems.push(Problem {
                field: "decided_on",
                detail: "the front matter date is not text".into(),
            });
            None
        }
        None => None,
    };
    let lookup = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| front.as_ref().and_then(|map| map.get(*key)))
    };

    ParsedRecord {
        file: file.to_string(),
        template,
        record_id,
        file_number,
        heading_number,
        title,
        source_status: status_source.label,
        status_keyword,
        replacements: status_source.replacements,
        amends: status_source.amends,
        context: context
            .map(|section| section.full)
            .filter(|text| !text.is_empty()),
        rationale,
        options,
        chosen_option: chosen,
        consequences,
        date,
        deciders: names(lookup(&["decision-makers", "deciders", "decision_makers"])),
        consulted: names(lookup(&["consulted"])),
        informed: names(lookup(&["informed"])),
        problems,
    }
}

fn context_is_madr(document: &Document<'_>) -> bool {
    document
        .headings
        .iter()
        .any(|h| h.level == 2 && h.text.eq_ignore_ascii_case("context and problem statement"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const NYGARD: &str = "# 5. Use event sourcing\n\n## Status\n\nAccepted\n\nAmends [2. Store data](0002-store-data.md)\n\n## Context\n\nWe need history.\n\n## Decision\n\nWe will record events.\n\n## Consequences\n\n- Good, because audits are free.\n- Bad, because storage grows.\n- Neutral note.\n";

    const MADR: &str = "---\nstatus: \"accepted\"\ndate: 2024-03-01\ndecision-makers: Ada Lovelace, Platform Team\nconsulted: Grace Hopper\ninformed: [Everyone]\n---\n# Choose a queue\n\n## Context and Problem Statement\n\nWe need a queue.\n\n## Considered Options\n\n* Kafka\n* NATS\n\n## Decision Outcome\n\nChosen option: \"NATS\", because it is small.\n\n### Consequences\n\n* Good, because it is fast.\n* Bad, because it is new.\n\n## Pros and Cons of the Options\n\n### Kafka\n\n* Good, because durable.\n\n### NATS\n\n* Good, because simple.\n";

    #[test]
    fn parses_the_nygard_template() {
        let record = parse_record("docs/adr/0005-use-event-sourcing.md", NYGARD);
        assert_eq!(record.template, Template::Nygard);
        assert_eq!(record.record_id.as_deref(), Some("0005"));
        assert_eq!(record.file_number.as_deref(), Some("0005"));
        assert_eq!(record.heading_number.as_deref(), Some("5"));
        assert_eq!(record.title.as_deref(), Some("Use event sourcing"));
        assert_eq!(record.source_status.as_deref(), Some("Accepted"));
        assert_eq!(record.status_keyword.as_deref(), Some("Accepted"));
        assert_eq!(record.context.as_deref(), Some("We need history."));
        assert_eq!(record.rationale.as_deref(), Some("We will record events."));
        assert_eq!(record.options.len(), 0);
        assert_eq!(record.amends.len(), 1);
        assert_eq!(record.amends[0].file.as_deref(), Some("0002-store-data.md"));
        assert_eq!(record.amends[0].file_id.as_deref(), Some("0002"));
        assert_eq!(record.amends[0].ids, ["2"]);
        let kinds: Vec<_> = record.consequences.iter().map(|c| c.kind).collect();
        assert_eq!(
            kinds,
            [
                Some(ConsequenceKind::Benefit),
                Some(ConsequenceKind::Cost),
                None
            ]
        );
        assert_eq!(record.problems.len(), 0);
    }

    #[test]
    fn parses_the_madr_template() {
        let record = parse_record("0007-choose-a-queue.md", MADR);
        assert_eq!(record.template, Template::Madr);
        assert_eq!(record.record_id.as_deref(), Some("0007"));
        assert_eq!(record.title.as_deref(), Some("Choose a queue"));
        assert_eq!(record.source_status.as_deref(), Some("accepted"));
        assert_eq!(record.date.as_deref(), Some("2024-03-01"));
        assert_eq!(record.deciders, ["Ada Lovelace", "Platform Team"]);
        assert_eq!(record.consulted, ["Grace Hopper"]);
        assert_eq!(record.informed, ["Everyone"]);
        assert_eq!(record.context.as_deref(), Some("We need a queue."));
        assert_eq!(
            record.rationale.as_deref(),
            Some("Chosen option: \"NATS\", because it is small.")
        );
        assert_eq!(record.chosen_option.as_deref(), Some("NATS"));
        let titles: Vec<_> = record.options.iter().map(|o| o.title.as_str()).collect();
        assert_eq!(titles, ["Kafka", "NATS"]);
        assert_eq!(
            record.options[1].description.as_deref(),
            Some("* Good, because simple.")
        );
        assert_eq!(record.consequences.len(), 2);
        assert_eq!(record.consequences[1].kind, Some(ConsequenceKind::Cost));
    }

    #[test]
    fn a_file_without_a_number_takes_the_heading_number() {
        let record = parse_record(
            "use-x.md",
            "# 12. Use X\n\n## Status\n\nAccepted\n\n## Context\n\nc\n",
        );
        assert_eq!(record.record_id.as_deref(), Some("12"));
        assert_eq!(record.file_number, None);
        assert_eq!(record.heading_number.as_deref(), Some("12"));
    }

    #[test]
    fn an_unrecognized_shape_is_the_other_template() {
        let record = parse_record("notes.md", "# Just notes\n\nNothing here.\n");
        assert_eq!(record.template, Template::Other);
        assert_eq!(record.record_id, None);
    }

    #[test]
    fn superseded_by_in_a_status_names_the_replacement() {
        let text = "# 3. Old\n\n## Status\n\nSuperseded by [5. New](0005-new.md)\n\nAmends [1. Base](0001-base.md)\n\n## Context\n\nc\n\n## Decision\n\nd\n";
        let record = parse_record("0003-old.md", text);
        assert_eq!(record.status_keyword.as_deref(), Some("superseded"));
        assert_eq!(
            record.source_status.as_deref(),
            Some("Superseded by [5. New](0005-new.md)")
        );
        assert_eq!(record.replacements.len(), 1);
        assert_eq!(record.replacements[0].file.as_deref(), Some("0005-new.md"));
        assert_eq!(record.amends.len(), 1);
    }

    #[test]
    fn a_madr_front_matter_status_can_name_a_bare_replacement() {
        let text = "---\nstatus: superseded by ADR-0009\n---\n# Old\n\n## Context and Problem Statement\n\nc\n";
        let record = parse_record("0004-old.md", text);
        assert_eq!(record.status_keyword.as_deref(), Some("superseded"));
        assert_eq!(record.replacements[0].ids, ["0009"]);
    }

    #[test]
    fn headings_inside_code_fences_are_not_sections() {
        let text = "# 1. T\n\n## Status\n\nProposed\n\n## Context\n\n```\n## Decision\n```\n\n## Decision\n\nreal\n";
        let record = parse_record("0001-t.md", text);
        assert_eq!(record.rationale.as_deref(), Some("real"));
        assert!(record.context.as_deref().unwrap().contains("## Decision"));
    }

    #[test]
    fn invalid_front_matter_is_a_problem_not_a_panic() {
        let record = parse_record("0001-x.md", "---\n- a\n- b\n---\n# X\n");
        assert_eq!(record.problems.len(), 1);
        assert_eq!(record.problems[0].field, "front matter");
    }

    #[test]
    fn crlf_line_endings_parse_like_lf() {
        let record = parse_record("0005-x.md", &NYGARD.replace('\n', "\r\n"));
        assert_eq!(record.context.as_deref(), Some("We need history."));
        assert_eq!(record.consequences.len(), 3);
    }

    #[test]
    fn madr_neutral_bullets_are_neutral_and_unlabeled_prose_is_not() {
        let text = "---\nstatus: accepted\n---\n# Choice\n\n## Context and Problem Statement\n\nQ.\n\n## Decision Outcome\n\nChosen option: \"A\", because it is best.\n\n### Consequences\n\n* Neutral, because logs move to a new index.\n* neutral, because the team renames a dashboard.\n* Neutral note.\n* Neutrally, nothing changes.\n";
        let record = parse_record("0009-choice.md", text);
        let kinds: Vec<_> = record.consequences.iter().map(|c| c.kind).collect();
        assert_eq!(
            kinds,
            [
                Some(ConsequenceKind::Neutral),
                Some(ConsequenceKind::Neutral),
                None,
                None
            ]
        );
    }

    #[test]
    fn consequence_paragraphs_split_when_there_is_no_list() {
        let text = "# 2. T\n\n## Status\n\nAccepted\n\n## Context\n\nc\n\n## Decision\n\nd\n\n## Consequences\n\nFirst thing.\n\nSecond thing.\n";
        let record = parse_record("0002-t.md", text);
        let texts: Vec<_> = record
            .consequences
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(texts, ["First thing.", "Second thing."]);
    }

    #[test]
    fn a_closing_hash_run_needs_a_space_before_it() {
        assert_eq!(heading_of("# Title ##"), Some((1, "Title".to_string())));
        assert_eq!(heading_of("## #"), Some((2, String::new())));
        let record = parse_record("0007-c.md", "# 7. Adopt C#\n\n## Status\n\nAccepted\n");
        assert_eq!(record.title.as_deref(), Some("Adopt C#"));
    }

    fn items_of(text: &str) -> Vec<String> {
        list_items(text)
    }

    #[test]
    fn nested_lists_continue_the_current_item() {
        let nested = items_of("- Kafka\n  - high throughput\n- NATS\n    - small\n");
        assert_eq!(nested.len(), 2);
        assert!(nested[0].starts_with("Kafka\n- high throughput"));
        let ordered = items_of("1. Kafka\n   - high throughput\n   1. deep\n2. NATS\n");
        assert_eq!(ordered.len(), 2);
        assert!(ordered[0].contains("high throughput") && ordered[0].contains("deep"));
        let four = items_of("1. Kafka\n    - fast\n2. NATS\n");
        assert_eq!(four.len(), 2);
    }

    #[test]
    fn flat_lists_and_continuation_lines_are_unchanged() {
        assert_eq!(items_of("- a\n- b\n * c\n"), ["a", "b", "c"]);
        assert_eq!(items_of("- a\n  more\n- b\n"), ["a\nmore", "b"]);
        assert_eq!(items_of("10. a\n11. b\n"), ["a", "b"]);
    }

    #[test]
    fn links_to_absolute_urls_carry_no_file() {
        let record = parse_record(
            "0004-old.md",
            "---\nstatus: superseded by [x](https://h/docs/0005-a.md)\n---\n# Old\n",
        );
        assert_eq!(record.replacements[0].file, None);
        assert_eq!(record.replacements[0].file_id, None);
    }
}
