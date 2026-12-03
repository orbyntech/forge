//! Redirects from a domain or a path.

use serde::{Deserialize, Serialize};

use super::*;

/// A redirect from one of the endpoint's domains, or from a path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedirectRule {
    /// `www.example.com` (one of the endpoint's domains) or `/old-path`.
    pub from: String,
    pub to: String,
    #[serde(default = "moved")]
    pub code: u16,
    #[serde(default = "yes")]
    pub keep_path: bool,
}

impl RedirectRule {
    /// Whether the redirect matches a path rather than a domain.
    #[must_use]
    pub fn is_path(&self) -> bool {
        self.from.starts_with('/')
    }

    pub(crate) fn validate(&self, domains: &[String]) -> Result<(), String> {
        valid_code(self.code)?;
        valid_url(&self.to)?;

        if self.is_path() {
            valid_path(&self.from, MatchKind::Exact)
        } else if domains.iter().any(|d| *d == self.from && !d.starts_with("*.")) {
            Ok(())
        } else {
            Err(format!("redirect from `{}`: add it to the endpoint's domains first", self.from))
        }
    }

    /// The `return` statement (path redirects keep the query string).
    pub(crate) fn ret(&self) -> String {
        let to = RedirectTo { to: self.to.clone(), code: self.code, keep_path: self.keep_path };

        if self.is_path() {
            let t = if self.keep_path { format!("{}$is_args$args", self.to) } else { self.to.clone() };
            format!("return {} {t};", self.code)
        } else {
            format!("return {} {};", self.code, to.target("$request_uri"))
        }
    }
}

pub(crate) fn redirect_return(r: &RedirectTo) -> String {
    format!("return {} {};", r.code, r.target("$request_uri"))
}
