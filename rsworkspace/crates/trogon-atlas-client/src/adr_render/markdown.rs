//! The few pieces of YAML and Markdown the renderer writes itself. They match
//! what Prettier would write, so a repository that formats its files does not
//! fight the generated ones.

use std::{mem, ops::Range};

use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};

const WIDTH: usize = 80;

/// A front matter value on its own line.
pub fn scalar(value: &str) -> String {
    quote_unless(value, |c| c.is_alphanumeric() || " _./()-,'&+;".contains(c))
}

/// A front matter list on one line. Commas and brackets separate items there,
/// so fewer characters can go unquoted.
pub fn list(values: &[String]) -> String {
    let items: Vec<String> = values
        .iter()
        .map(|value| quote_unless(value, |c| c.is_alphanumeric() || " _./()-".contains(c)))
        .collect();
    format!("[{}]", items.join(", "))
}

fn quote_unless(value: &str, plain: impl Fn(char) -> bool) -> String {
    const RESERVED: [&str; 9] = ["true", "false", "null", "yes", "no", "on", "off", "y", "n"];
    let is_plain = value.starts_with(char::is_alphabetic)
        && !value.ends_with(' ')
        && value.chars().all(plain)
        && !RESERVED.contains(&value.to_ascii_lowercase().as_str());
    if is_plain {
        value.to_string()
    } else if value.contains(char::is_control) || (value.contains('\'') && !value.contains('"')) {
        serde_json::Value::from(value).to_string()
    } else {
        format!("'{}'", value.replace('\'', "''"))
    }
}

/// One list item, wrapped. `lead` stays on the first line however long it is;
/// `text` keeps its inline Markdown, and a line never breaks inside code.
pub fn list_item(lead: &str, text: &str) -> String {
    let mut out = format!("- {lead}");
    let mut width = out.chars().count();
    for word in words(lead, text) {
        let length = word.chars().count();
        if width + 1 + length > WIDTH && !starts_block(&word) {
            out.push_str("\n ");
            width = 1;
        }
        out.push(' ');
        out.push_str(&word);
        width += 1 + length;
    }
    out.push('\n');
    out
}

/// The words of `text` when it follows `lead`. Code counts as part of a word,
/// because the spaces inside it are shown.
fn words(lead: &str, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let line = format!("{lead} {}", lines.join(" "));
    let code: Vec<Range<usize>> = Parser::new(&line)
        .into_offset_iter()
        .filter(|(event, _)| matches!(event, Event::Code(_)))
        .map(|(_, range)| range)
        .collect();
    let mut words = Vec::new();
    let mut word = String::new();
    for (at, c) in line.char_indices().filter(|(at, _)| *at > lead.len()) {
        if c.is_whitespace() && !code.iter().any(|range| range.contains(&at)) {
            words.push(mem::take(&mut word));
        } else {
            word.push(c);
        }
    }
    words.push(word);
    words.retain(|word| !word.is_empty());
    words
}

/// Whether a line that starts with this word would open a list, a heading or a
/// quote instead of continuing the paragraph.
fn starts_block(word: &str) -> bool {
    let number = word.trim_end_matches(['.', ')']);
    word.starts_with(['>', '#', '|', '<'])
        || word.starts_with("```")
        || word.starts_with("~~~")
        || word.chars().all(|c| "-+*=_".contains(c))
        || (number.len() < word.len() && number.chars().all(|c| c.is_ascii_digit()))
}

/// The level-two headings of a text, leaving out the ones in quotes and lists.
pub fn sections(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut title = None;
    let mut depth = 0_usize;
    for event in Parser::new(text) {
        match event {
            Event::Start(tag) => {
                let level_two =
                    matches!(tag, Tag::Heading { level, .. } if level == HeadingLevel::H2);
                if level_two && depth == 0 {
                    title = Some(String::new());
                }
                depth += 1;
            }
            Event::End(end) => {
                depth -= 1;
                if matches!(end, TagEnd::Heading(_)) {
                    found.extend(title.take());
                }
            }
            Event::Text(part) | Event::Code(part) => {
                if let Some(title) = &mut title {
                    title.push_str(&part);
                }
            }
            _ => {}
        }
    }
    found
}
