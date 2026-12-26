//! The few pieces of YAML and Markdown the renderer writes itself. They match
//! what Prettier would write, so a repository that formats its files does not
//! fight the generated ones.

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
/// `text` keeps its inline Markdown.
pub fn list_item(lead: &str, text: &str) -> String {
    let mut out = format!("- {lead}");
    let mut width = out.chars().count();
    for word in text.split_whitespace() {
        let length = word.chars().count();
        if width + 1 + length > WIDTH && !starts_block(word) {
            out.push_str("\n ");
            width = 1;
        }
        out.push(' ');
        out.push_str(word);
        width += 1 + length;
    }
    out.push('\n');
    out
}

/// Whether a line that starts with this word would open a list, a heading or a
/// quote instead of continuing the paragraph.
fn starts_block(word: &str) -> bool {
    let number = word.trim_end_matches(['.', ')']);
    word.starts_with(['>', '#', '|', '`', '~', '<'])
        || word.chars().all(|c| "-+*=_".contains(c))
        || (number.len() < word.len() && number.chars().all(|c| c.is_ascii_digit()))
}

/// Whether the text has this level-two heading, code blocks aside.
pub fn has_section(text: &str, title: &str) -> bool {
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        if line.starts_with("    ") {
            continue;
        }
        let line = line.trim();
        if let Some(open) = fence {
            if line.starts_with(open) && line.trim_start_matches(&open[..1]).is_empty() {
                fence = None;
            }
            continue;
        }
        fence = ["`", "~"]
            .into_iter()
            .map(|c| &line[..line.len() - line.trim_start_matches(c).len()])
            .find(|run| run.len() >= 3);
        let heading = line
            .strip_prefix("## ")
            .map(|heading| heading.trim_end_matches('#').trim());
        if heading.is_some_and(|heading| heading.eq_ignore_ascii_case(title)) {
            return true;
        }
    }
    false
}
