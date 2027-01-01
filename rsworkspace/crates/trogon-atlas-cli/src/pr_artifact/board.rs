use std::{
    collections::HashMap,
    fmt::Write as _,
    fs::File,
    io::Read as _,
    path::{Path, PathBuf},
};

use anyhow::{ensure, Context as _, Result};
use clap::Args;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trogon_atlas_client::{branch_review::BOARD_PREFIX, failure::invalid_input, view};
use trogon_atlas_core::ContentHash;
use trogon_atlas_proto as pb;

use super::github::Document;

// Leave room for GitHub's response envelope, including the latest version.
const MAX_BOARD_BYTES: usize = 1800 * 1024;

#[derive(Args)]
pub(super) struct BoardOptions {
    /// Exact Domain for an interactive board, in namespace/slug@version form.
    #[arg(long)]
    domain: Option<String>,
    /// Exact Event Model in the domain, in namespace/slug@version form.
    #[arg(long)]
    event_model: Option<String>,
    /// Trusted directory containing Studio's built review.js and review.css.
    #[arg(long)]
    studio_runtime: Option<PathBuf>,
}

pub(super) struct Board {
    pub domain: pb::Id,
    pub model: pb::Id,
    script: String,
    style: String,
}

#[derive(Default, serde::Serialize)]
pub(super) struct Summary {
    domain: String,
    event_model: String,
    added: usize,
    changed: usize,
    deleted: usize,
    conflict: usize,
}

impl BoardOptions {
    pub(super) fn resolve(self) -> Result<Option<Board>> {
        match (self.domain, self.event_model, self.studio_runtime) {
            (None, None, None) => Ok(None),
            (Some(domain), Some(model), Some(dir)) => Ok(Some(Board {
                domain: pinned_id("domain", &domain)?,
                model: pinned_id("event_model", &model)?,
                script: asset(&dir, "review.js", "</script")?,
                style: asset(&dir, "review.css", "</style")?,
            })),
            _ => Err(invalid_input(
                "An interactive board requires --domain, --event-model and --studio-runtime together",
            )),
        }
    }
}

fn pinned_id(kind: &str, input: &str) -> Result<pb::Id> {
    let address = view::parse_address(&format!("{kind}/{input}"))?;
    let version = address
        .version
        .ok_or_else(|| invalid_input("Specify namespace/slug@version for each board selector"))?;
    Ok(pb::Id {
        namespace: address.namespace,
        slug: address.slug,
        version,
    })
}

fn label(id: &pb::Id) -> String {
    format!("{}/{}@{}", id.namespace, id.slug, id.version)
}

fn asset(dir: &Path, file: &str, end_tag: &str) -> Result<String> {
    let mut text = String::new();
    File::open(dir.join(file))
        .with_context(|| {
            format!("Missing {file}. Build the Studio review runtime with pnpm run build:review")
        })?
        .take(MAX_BOARD_BYTES as u64 + 1)
        .read_to_string(&mut text)?;
    ensure!(
        text.len() <= MAX_BOARD_BYTES
            && !text.trim().is_empty()
            && !text.to_ascii_lowercase().contains(end_tag)
            && !text.contains("<!--"),
        "Cannot inline {file} safely. Rebuild the Studio review runtime"
    );
    Ok(text)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// Native disclosure controls still work when the host disables scripts.
// Use the same projected entities as the canvas, including removed members.
fn summaries(entities: &Value) -> Result<HashMap<String, String>> {
    let mut result = HashMap::new();
    for entity in entities.as_array().context("Missing board revision")? {
        let (kind, body) = entity
            .as_object()
            .and_then(|obj| obj.iter().next())
            .context("Missing board entity")?;
        let id = &body["id"];
        let slug = id["slug"].as_str().context("Missing board slug")?;
        let key = format!(
            "{kind}:{}/{slug}@{}",
            id["namespace"]
                .as_str()
                .context("Missing board namespace")?,
            id["version"].as_str().context("Missing board version")?
        );
        let mut summary = escape(body["title"].as_str().unwrap_or(slug));
        if let Some(fields) = body["schema"]["fields"]
            .as_array()
            .or_else(|| body["state"].as_array())
        {
            let names = fields
                .iter()
                .filter_map(|field| field["name"].as_str())
                .collect::<Vec<_>>();
            if !names.is_empty() {
                write!(summary, " · <code>{}</code>", escape(&names.join(", ")))?;
            }
        }
        result.insert(key, summary);
    }
    Ok(result)
}

impl Board {
    pub(super) fn render(self, mut data: Value, base: &str, head: &str) -> Result<Document> {
        let mut summary = Summary {
            domain: label(&self.domain),
            event_model: label(&self.model),
            ..Default::default()
        };
        let domain = &summary.domain;
        let model = &summary.event_model;
        let scope = Sha256::digest(format!("{domain}/{model}").as_bytes());
        // Show the model in the PR's artifact list. The suffix disambiguates
        // truncated slugs and different domain, namespace or version choices.
        let name = format!(
            "{BOARD_PREFIX}{:.28}-{}",
            self.model.slug,
            &ContentHash::from_bytes(scope.into()).to_hex()[..16]
        );
        data["version"] = json!(1);
        data["domain"] = json!(domain);
        data["model"] = json!(model);
        data["base"] = json!(base);
        data["head"] = json!(head);
        let before = summaries(&data["before"])?;
        let after = summaries(&data["after"])?;
        let mut changes = String::new();
        for change in data["changes"]
            .as_array()
            .context("Missing board changes")?
        {
            let key = change["key"].as_str().context("Missing change key")?;
            let status = change["status"].as_str().context("Missing change status")?;
            match status {
                "added" => summary.added += 1,
                "changed" => summary.changed += 1,
                "deleted" => summary.deleted += 1,
                "conflict" => summary.conflict += 1,
                _ => anyhow::bail!("Unknown board change status"),
            }
            writeln!(
                changes,
                r#"<details style="padding:.6rem 0;border-bottom:1px solid #ddd">
<summary style="cursor:pointer"><strong>{}</strong> <code>{}</code></summary>
<p>Baseline · {}</p><p>Proposed · {}</p></details>"#,
                escape(status),
                escape(key),
                before.get(key).map_or("Outside this board", String::as_str),
                after.get(key).map_or("Outside this board", String::as_str),
            )?;
        }
        // HTML parsers recognize a closing script tag even inside a JSON string.
        let state = serde_json::to_string(&data)?.replace('<', "\\u003c");
        let html = format!(
            r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'">
<title>Atlas · {model}</title><style>{style}</style></head>
<body><div id="root">
<section style="padding:2rem;font:16px/1.6 system-ui;overflow-wrap:anywhere">
<h1>Event Model · {model}</h1><p>Domain · {domain}</p>
<p>Git base <code>{base}</code><br>Git head <code>{head}</code></p>
<p>This snapshot may be stale. Compare both revisions before relying on it.</p>
<p>Expand each change to compare titles and fields. The full canvas requires JavaScript.</p>
{changes}</section></div>
<script id="atlas-review" type="application/json">{state}</script>
<script>{script}</script></body></html>
"#,
            style = self.style,
            script = self.script
        );
        ensure!(
            serde_json::to_vec(&html)?.len() <= MAX_BOARD_BYTES,
            "Interactive board exceeds the CLI's GitHub readback budget. Select a smaller model"
        );
        Ok(Document::Board {
            name,
            html,
            summary,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_selection_never_defaults_to_latest_or_to_markdown() {
        for bad in [
            "shop/orders",
            "shop/orders@0",
            "shop/extra/orders@1",
            "../orders@1",
        ] {
            assert!(pinned_id("domain", bad).is_err());
        }
        assert!(BoardOptions {
            domain: Some("shop/orders@1".into()),
            event_model: None,
            studio_runtime: None,
        }
        .resolve()
        .is_err());
    }

    #[test]
    fn runtime_cannot_close_its_enclosing_tag() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("review.js"), "const x = '</ScRiPt>'")?;
        assert!(asset(dir.path(), "review.js", "</script").is_err());
        Ok(())
    }
}
