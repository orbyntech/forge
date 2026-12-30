//! What an endpoint adds to its answers and what it shows when the app
//! cannot answer: security headers, the page for a stopped app, and access
//! rules for one path.

use serde::{Deserialize, Serialize};

use super::*;

/// Directory of the managed pages shown when an app does not answer.
pub const PAGES_DIR: &str = "/etc/nginx/forge/pages";

/// The internal path of that page. A request for it from outside gets 404.
const PAGE_PATH: &str = "/.forge-unavailable";

/// Why one of these settings is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProtectError {
    Policy,
    PageText,
    PageHtml,
    TooManyAddresses,
    Address(String),
    /// The path whose list of refused addresses would let everybody else in.
    OpensPath(String),
}

impl std::fmt::Display for ProtectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Policy => {
                f.write_str("content security policy: one line of at most 4096 characters without `\"`, `\\` and `$`")
            }
            Self::PageText => {
                f.write_str("page for a stopped app: a title of at most 120 and a message of at most 1000 characters")
            }
            Self::PageHtml => f.write_str("page for a stopped app: at most 64 KiB of HTML"),
            Self::TooManyAddresses => f.write_str("at most 500 allow and deny entries"),
            Self::Address(a) => write!(f, "`{a}` is not an IP address or CIDR"),
            Self::OpensPath(path) => write!(
                f,
                "rule `{path}`: its addresses replace those of the endpoint, so refusing some lets everybody else in; \
                 list who may use the path under \"Allow only\" too (0.0.0.0/0 and ::/0 for everybody)"
            ),
        }
    }
}

impl std::error::Error for ProtectError {}

/// The site checks report plain messages.
impl From<ProtectError> for String {
    fn from(e: ProtectError) -> Self {
        e.to_string()
    }
}

/// Who may show the endpoint inside a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameOptions {
    /// Nobody.
    Deny,
    /// Only pages of the endpoint itself.
    SameOrigin,
}

/// What the browser tells other sites about where a visitor came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReferrerPolicy {
    NoReferrer,
    SameOrigin,
    StrictOrigin,
    StrictOriginWhenCrossOrigin,
}

impl ReferrerPolicy {
    const fn value(self) -> &'static str {
        match self {
            Self::NoReferrer => "no-referrer",
            Self::SameOrigin => "same-origin",
            Self::StrictOrigin => "strict-origin",
            Self::StrictOriginWhenCrossOrigin => "strict-origin-when-cross-origin",
        }
    }
}

/// Security headers of an endpoint. One that is set replaces the app's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SecurityHeaders {
    /// `X-Content-Type-Options: nosniff`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nosniff: bool,
    /// `X-Frame-Options`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<FrameOptions>,
    /// `Referrer-Policy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer: Option<ReferrerPolicy>,
    /// `Content-Security-Policy`; empty sends none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub csp: String,
}

impl SecurityHeaders {
    /// Whether every option has its default value.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn validate(&self) -> Result<(), ProtectError> {
        // The value stands between quotes in the Nginx file, where `$` would
        // start a variable.
        if self.csp.len() > 4096 || self.csp.contains(['"', '\\', '$']) || self.csp.chars().any(char::is_control) {
            return Err(ProtectError::Policy);
        }

        Ok(())
    }

    /// The `server` lines that send the headers.
    pub(crate) fn lines(&self) -> String {
        let frame = self.frame.map(|f| match f {
            FrameOptions::Deny => "DENY",
            FrameOptions::SameOrigin => "SAMEORIGIN",
        });

        [
            ("X-Content-Type-Options", self.nosniff.then_some("nosniff")),
            ("X-Frame-Options", frame),
            ("Referrer-Policy", self.referrer.map(ReferrerPolicy::value)),
            ("Content-Security-Policy", Some(self.csp.trim()).filter(|c| !c.is_empty())),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some(header(name, value?)))
        .collect()
    }
}

/// The lines that send `name` once, whatever the app sends.
pub(crate) fn header(name: &str, value: &str) -> String {
    format!("    proxy_hide_header {name};\n    add_header {name} \"{value}\" always;\n")
}

/// The page visitors get when the app does not answer (502, 503 and 504 from
/// Nginx itself) and during maintenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct UnavailablePage {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    /// A whole page of your own; replaces title and message.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub html: String,
}

/// `text` as HTML text.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());

    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }

    out
}

impl UnavailablePage {
    pub(crate) fn validate(&self) -> Result<(), ProtectError> {
        if self.title.chars().count() > 120 || self.message.chars().count() > 1000 {
            return Err(ProtectError::PageText);
        }

        if self.html.len() > 64 * 1024 || self.html.contains('\0') {
            return Err(ProtectError::PageHtml);
        }

        Ok(())
    }

    /// The page as a file.
    pub(crate) fn render(&self) -> String {
        if !self.html.trim().is_empty() {
            return self.html.clone();
        }

        let or = |text: &str, default: &str| escape(if text.trim().is_empty() { default } else { text.trim() });
        let title = or(&self.title, "We will be right back");
        let message = or(&self.message, "This site is not available at the moment. Please try again in a few minutes.");

        format!(
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>{title}</title>\n<style>\n\
             body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#f5f7fa;color:#1c2733;\
             font:16px/1.6 system-ui,sans-serif}}\nmain{{max-width:32rem;padding:2rem;text-align:center}}\n\
             h1{{font-size:1.6rem;margin:0 0 .5rem}}\np{{margin:0;white-space:pre-line}}\n\
             @media (prefers-color-scheme:dark){{body{{background:#12161c;color:#e4e9ef}}}}\n</style>\n</head>\n\
             <body><main><h1>{title}</h1><p>{message}</p></main></body>\n</html>\n"
        )
    }
}

/// The `server` lines that show the page at `file`; `open` lifts the
/// endpoint's access rules, as everybody turned away may read it.
pub(crate) fn page_lines(file: &str, open: &str) -> String {
    format!(
        "    error_page 502 503 504 {PAGE_PATH};\n    location = {PAGE_PATH} {{\n        internal;\n{open}\
         \x20       default_type text/html;\n        charset utf-8;\n        alias {file};\n    }}\n"
    )
}

/// Who may reach one path. Replaces the endpoint's own addresses there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PathAccess {
    /// Addresses or CIDRs refused first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deny: Vec<String>,
    /// When not empty, only these addresses or CIDRs are served; empty lets
    /// everybody in. On input, `private` stands for [`PRIVATE_RANGES`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow: Vec<String>,
}

impl PathAccess {
    pub(crate) fn validate(&self) -> Result<(), ProtectError> {
        if self.deny.len() + self.allow.len() > 500 {
            return Err(ProtectError::TooManyAddresses);
        }

        match self.deny.iter().chain(&self.allow).find(|a| !valid_ip_or_cidr(a)) {
            Some(a) => Err(ProtectError::Address(a.clone())),
            None => Ok(()),
        }
    }

    /// Whether it turns anybody away.
    pub(crate) fn restricts(&self) -> bool {
        !self.deny.is_empty() || !self.allow.is_empty()
    }

    /// Refuses a list for `path` that only names refused addresses while the
    /// endpoint itself lets only some in (`limited`): it would open the path.
    pub(crate) fn check_opens(&self, path: &str, limited: bool) -> Result<(), ProtectError> {
        if limited && self.allow.is_empty() && !self.deny.is_empty() {
            return Err(ProtectError::OpensPath(path.to_owned()));
        }

        Ok(())
    }

    /// The `location` lines.
    pub(crate) fn lines(&self) -> String {
        let deny = self.deny.iter().map(|d| format!("        deny {d};\n"));
        let allow = self.allow.iter().map(|a| format!("        allow {a};\n"));
        let rest = if self.allow.is_empty() { "        allow all;\n" } else { "        deny all;\n" };

        deny.chain(allow).chain([rest.to_owned()]).collect()
    }
}
