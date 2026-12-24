//! The web console compiled into the binary (see `build.rs`).

use std::borrow::Cow;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, Response, StatusCode, Uri, header};
use forge_identity::branding::BrandingView;

use crate::api::areas::AdminState;

/// The icon in the built `index.html` (`src/console/index.html`).
const ICON: &str = r#"<link rel="icon" type="image/svg+xml" href="/favicon.svg" />"#;

include!(concat!(env!("OUT_DIR"), "/ui_files.rs"));

/// Whether this binary carries the console.
#[must_use]
pub fn available() -> bool {
    UI_FILES.iter().any(|(p, _, _)| *p == "index.html")
}

fn find(path: &str) -> Option<&'static (&'static str, &'static str, &'static [u8])> {
    UI_FILES.iter().find(|(p, _, _)| *p == path)
}

/// The page with the console's own title and icon (D-299), so a tab or a
/// bookmark shows them before any script runs.
fn branded(page: &'static str, b: &BrandingView) -> Cow<'static, str> {
    if !b.custom {
        return Cow::Borrowed(page);
    }

    let title = b.texts.browser_title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let page =
        page.replacen(&format!("<title>{}</title>", b.defaults.browser_title), &format!("<title>{title}</title>"), 1);

    match &b.logo {
        Some(id) => {
            let icon = format!(r#"<link rel="icon" href="/api/v1/branding/logo?v={id}" />"#);
            Cow::Owned(page.replacen(ICON, &icon, 1))
        }
        None => Cow::Owned(page),
    }
}

/// Serves an embedded file; unknown paths get `index.html` (client-side
/// routes). Hashed assets are cached for a year, everything else revalidated.
pub async fn serve(State(admin): State<AdminState>, uri: Uri) -> Response<Body> {
    let path = uri.path().trim_start_matches('/');

    // Unknown API, agent and OAuth paths are 404s, never the console page.
    let reserved = ["api/", "agent/", "oauth/", "install.sh"].iter().any(|p| path.starts_with(p));

    let (file, immutable) = match find(path) {
        _ if reserved => (None, false),
        Some(f) if !path.is_empty() => (Some(f), path.starts_with("assets/")),
        _ if path.starts_with("assets/") => (None, false),
        _ => (find("index.html"), false),
    };

    let Some((name, mime, bytes)) = file else {
        let mut r = Response::new(Body::from("not found"));
        *r.status_mut() = StatusCode::NOT_FOUND;

        return r;
    };

    let body = match std::str::from_utf8(bytes) {
        Ok(page) if *name == "index.html" => Body::from(branded(page, &admin.branding.view())),
        _ => Body::from(*bytes),
    };

    let mut r = Response::new(body);
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(if immutable { "public, max-age=31536000, immutable" } else { "no-cache" }),
    );

    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guards the exact texts [`branded`] replaces against an edit of the page.
    #[test]
    fn the_console_page_has_the_title_and_icon_that_branding_replaces() {
        let page = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../console/index.html"));
        assert!(page.contains(ICON) && page.contains("<title>Orbyn Forge</title>"));
        let texts = |t: &str| forge_identity::branding::BrandingTexts {
            app_name: t.into(),
            tagline: String::new(),
            browser_title: t.into(),
            login_message: String::new(),
        };
        let mut b = BrandingView {
            texts: texts("A <b> & C"),
            logo: Some("abc".into()),
            logo_in_email: true,
            custom: true,
            defaults: texts("Orbyn Forge"),
        };
        let out = branded(page, &b);
        assert!(out.contains("<title>A &lt;b&gt; &amp; C</title>"), "{out}");
        assert!(out.contains("/api/v1/branding/logo?v=abc") && !out.contains("favicon.svg"), "{out}");
        b.custom = false;
        assert_eq!(branded(page, &b), page);
    }
}
