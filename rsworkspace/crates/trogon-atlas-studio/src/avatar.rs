use anyhow::{ensure, Context};
use url::Url;

pub(crate) const AVATAR_URL_ENV: &str = "TROGON_ATLAS_STUDIO_OIDC_AVATAR_URL";
const USERNAME: &str = "{preferred_username}";

/// Where to find a person's picture when the issuer does not send one.
#[derive(Debug)]
pub(crate) struct AvatarUrl {
    before: String,
    after: String,
    origin: String,
}

impl AvatarUrl {
    pub(crate) fn parse(template: &str) -> anyhow::Result<Self> {
        let (before, after) = template
            .split_once(USERNAME)
            .with_context(|| format!("{AVATAR_URL_ENV} must contain {USERNAME}"))?;
        ensure!(
            !after.contains(USERNAME),
            "{AVATAR_URL_ENV} must contain {USERNAME} once"
        );
        // A host without the username is what lets one CSP entry cover everyone.
        let base = Url::parse(before)
            .with_context(|| format!("{AVATAR_URL_ENV} must name a host before {USERNAME}"))?;
        let whole = Url::parse(&format!("{before}user{after}"))
            .with_context(|| format!("{AVATAR_URL_ENV} must be a URL"))?;
        ensure!(
            whole.scheme() == "https"
                && whole.username().is_empty()
                && whole.password().is_none()
                && whole.origin() == base.origin(),
            "{AVATAR_URL_ENV} must be an HTTPS URL with {USERNAME} after the host"
        );
        Ok(Self {
            before: before.to_owned(),
            after: after.to_owned(),
            origin: whole.origin().ascii_serialization(),
        })
    }

    pub(crate) fn origin(&self) -> &str {
        &self.origin
    }

    pub(crate) fn for_username(&self, username: &str) -> Option<String> {
        // Browsers resolve dot segments even when they are percent-encoded.
        if matches!(username, "." | "..") {
            return None;
        }
        // Form encoding writes a space as "+", which a URL path takes literally.
        let username = url::form_urlencoded::byte_serialize(username.as_bytes())
            .collect::<String>()
            .replace('+', "%20");
        Some(format!("{}{username}{}", self.before, self.after))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_username_cannot_leave_its_place_in_the_url() {
        let avatar =
            AvatarUrl::parse("https://avatars.example.org/{preferred_username}?s=64").unwrap();
        assert_eq!(avatar.origin(), "https://avatars.example.org");
        for (username, path) in [
            ("viewer", "viewer"),
            ("../a?b#c", "..%2Fa%3Fb%23c"),
            ("Ada Viewer+1", "Ada%20Viewer%2B1"),
        ] {
            assert_eq!(
                avatar.for_username(username).unwrap(),
                format!("https://avatars.example.org/{path}?s=64")
            );
        }
        assert_eq!(avatar.for_username("."), None);
        assert_eq!(avatar.for_username(".."), None);
    }

    #[test]
    fn templates_that_cannot_be_pinned_to_one_https_host_are_refused() {
        for template in [
            "",
            "https://avatars.example.org/",
            "http://avatars.example.org/{preferred_username}",
            "https://{preferred_username}.example.org/",
            "https://avatars{preferred_username}/",
            "https://avatars.example.org{preferred_username}/",
            "https://user@avatars.example.org/{preferred_username}",
            "https://avatars.example.org/{preferred_username}/{preferred_username}",
            "/{preferred_username}",
        ] {
            assert!(AvatarUrl::parse(template).is_err(), "{template}");
        }
    }
}
