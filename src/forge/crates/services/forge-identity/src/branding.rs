//! The console's branding (D-299): its name, tagline, browser title,
//! sign-in message and logo, set by a platform administrator.
//!
//! One runtime setting ([`SETTING_KEY`]) holds what differs from Forge's own
//! values. It is kept in memory: the sign-in page and every page load read it
//! before anyone has signed in.

use std::sync::{Arc, PoisonError, RwLock};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use forge_core::image_data;
use forge_core::mail_brand::{FORGE_NAME, MailBrand, MailBranding, MailLogo, MailMark};
use forge_core::ports::SettingsRepository;
use forge_core::{DomainError, DomainResult, Timestamp};
use forge_secrets::crypto::sha256_hex;
use serde::{Deserialize, Serialize};

/// The instance setting. Under `server.`, so the generic settings editor
/// refuses it.
pub const SETTING_KEY: &str = "server.branding";
/// Audit action of a change.
pub const AUDIT_UPDATE: &str = "server.branding.update";
/// Audit action of going back to Forge's own values.
pub const AUDIT_RESET: &str = "server.branding.reset";
/// Largest logo, as a data URL.
pub const MAX_LOGO: usize = 256 * 1024;

const APP_NAME: &str = FORGE_NAME;
const TAGLINE: &str = "control plane";
const LOGIN_MESSAGE: &str = "Sign in to your control plane";

/// What is stored: `None` is Forge's own value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Stored {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    app_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tagline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    browser_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    login_message: Option<String>,
    /// A data URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    logo: Option<String>,
    /// `logo` as a PNG for emails, a data URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    email_logo: Option<String>,
}

/// The branding texts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct BrandingTexts {
    /// The name in the sidebar and on the sign-in page.
    pub app_name: String,
    /// The small line under the name in the sidebar.
    pub tagline: String,
    /// The browser tab's title; the name unless set.
    pub browser_title: String,
    /// The line under the name on the sign-in page.
    pub login_message: String,
}

/// The branding the console shows. Public.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct BrandingView {
    #[serde(flatten)]
    pub texts: BrandingTexts,
    /// Identifies the uploaded logo, for its URL; `null` for Forge's own.
    pub logo: Option<String>,
    /// Whether emails show the uploaded logo. `false`: mail clients do not
    /// show its type and there is no PNG of it.
    pub logo_in_email: bool,
    /// Whether anything differs from Forge's own values.
    pub custom: bool,
    /// Forge's own values.
    pub defaults: BrandingTexts,
}

/// A change. An empty text, or Forge's own, goes back to Forge's value.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BrandingInput {
    /// At most 40 characters.
    #[serde(default)]
    pub app_name: String,
    /// At most 60 characters.
    #[serde(default)]
    pub tagline: String,
    /// At most 60 characters. Empty follows `app_name`.
    #[serde(default)]
    pub browser_title: String,
    /// At most 120 characters.
    #[serde(default)]
    pub login_message: String,
    /// A new logo as a data URL (PNG, JPEG, WebP, GIF or SVG, at most
    /// 256 KB); an empty string removes it; absent keeps it.
    #[serde(default)]
    pub logo: Option<String>,
    /// The new `logo` as a PNG data URL, for emails: mail clients do not
    /// show SVG and not all show WebP. Only together with `logo`.
    #[serde(default)]
    pub email_logo: Option<String>,
}

/// Why a change was refused.
#[derive(Debug, thiserror::Error)]
pub enum BrandingError {
    #[error("{field}: at most {max} characters, on one line")]
    Text { field: &'static str, max: usize },
    #[error("logo: {0}")]
    Logo(#[from] image_data::ImageDataError),
    #[error("logo: the content does not match its image type")]
    LogoContent,
    #[error("email_logo: must be a PNG, sent together with a new logo")]
    EmailLogo,
    #[error(transparent)]
    Store(#[from] DomainError),
}

/// An uploaded logo as it is served.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logo {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// The branding in effect. Cheap to clone: clones share the value.
#[derive(Debug, Clone)]
pub struct Branding {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    settings: Arc<dyn SettingsRepository>,
    stored: RwLock<Stored>,
}

fn defaults() -> BrandingTexts {
    BrandingTexts {
        app_name: APP_NAME.into(),
        tagline: TAGLINE.into(),
        browser_title: APP_NAME.into(),
        login_message: LOGIN_MESSAGE.into(),
    }
}

/// A trimmed text to store; `None` when it is empty or `default`.
fn text(field: &'static str, value: &str, max: usize, default: &str) -> Result<Option<String>, BrandingError> {
    let value = value.trim();

    if value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(BrandingError::Text { field, max });
    }

    Ok((!value.is_empty() && value != default).then(|| value.to_owned()))
}

/// Decodes a logo and checks that the content is what its type says.
fn decode(url: &str) -> Result<Logo, BrandingError> {
    let image = image_data::parse(url, MAX_LOGO)?;
    let bytes = STANDARD.decode(image.base64).map_err(|_| BrandingError::LogoContent)?;

    let matches = match image.mime {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "image/gif" => bytes.starts_with(b"GIF8"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => std::str::from_utf8(&bytes).is_ok_and(|s| s.contains("<svg")),
    };

    if !matches {
        return Err(BrandingError::LogoContent);
    }

    Ok(Logo { mime: image.mime, bytes })
}

/// The picture emails show for these settings.
fn mail_mark(s: &Stored) -> MailMark {
    let Some(logo) = &s.logo else { return MailMark::Forge };

    // Checked when stored; one edited in the database is treated as absent.
    let shown = [s.email_logo.as_ref(), Some(logo)]
        .into_iter()
        .flatten()
        .filter_map(|url| decode(url).ok())
        .find(|l| matches!(l.mime, "image/png" | "image/jpeg" | "image/gif"));

    shown.map_or(MailMark::None, |l| MailMark::Own(MailLogo { mime: l.mime, bytes: l.bytes }))
}

/// The logo to store with its PNG for emails: `None` keeps `old`, an empty
/// one removes both.
fn logos(old: Stored, input: &BrandingInput) -> Result<(Option<String>, Option<String>), BrandingError> {
    let png = input.email_logo.as_deref().map(str::trim).filter(|p| !p.is_empty());

    let logo = match input.logo.as_deref().map(str::trim) {
        Some(url) if !url.is_empty() => url,
        _ if png.is_some() => return Err(BrandingError::EmailLogo),
        Some(_) => return Ok((None, None)),
        None => return Ok((old.logo, old.email_logo)),
    };

    decode(logo)?;

    if let Some(p) = png
        && decode(p)?.mime != "image/png"
    {
        return Err(BrandingError::EmailLogo);
    }

    Ok((Some(logo.to_owned()), png.map(str::to_owned)))
}

impl MailBranding for Branding {
    fn mail_brand(&self) -> MailBrand {
        let s = self.stored();
        let mark = mail_mark(&s);

        MailBrand { name: s.app_name.map_or(MailBrand::FORGE.name, Into::into), mark }
    }
}

impl Branding {
    /// Reads the stored branding. One that does not parse is ignored with a
    /// warning: Forge's own values apply.
    pub async fn load(settings: Arc<dyn SettingsRepository>) -> DomainResult<Self> {
        let stored = match settings.get_setting(SETTING_KEY).await?.map(|v| serde_json::from_str(&v)) {
            Some(Ok(s)) => s,
            Some(Err(e)) => {
                tracing::warn!(key = SETTING_KEY, error = %e, "ignoring the stored branding");
                Stored::default()
            }
            None => Stored::default(),
        };

        Ok(Self { inner: Arc::new(Inner { settings, stored: RwLock::new(stored) }) })
    }

    fn stored(&self) -> Stored {
        self.inner.stored.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The branding in effect.
    #[must_use]
    pub fn view(&self) -> BrandingView {
        let s = self.stored();
        let custom = s != Stored::default();
        let logo_in_email = matches!(mail_mark(&s), MailMark::Own(_));
        let own = defaults();
        let app_name = s.app_name.unwrap_or(own.app_name);

        BrandingView {
            texts: BrandingTexts {
                browser_title: s.browser_title.unwrap_or_else(|| app_name.clone()),
                app_name,
                tagline: s.tagline.unwrap_or(own.tagline),
                login_message: s.login_message.unwrap_or(own.login_message),
            },
            logo: s.logo.map(|l| sha256_hex(l.as_bytes()).chars().take(12).collect()),
            logo_in_email,
            custom,
            defaults: defaults(),
        }
    }

    /// The uploaded logo, if there is one.
    #[must_use]
    pub fn logo(&self) -> Option<Logo> {
        // It was checked when it was stored; one edited in the database that
        // no longer decodes is treated as absent.
        decode(&self.stored().logo?).ok()
    }

    /// Stores and applies a change. Store first, then memory: a failed write
    /// leaves both unchanged.
    pub async fn set(&self, input: &BrandingInput, now: Timestamp) -> Result<BrandingView, BrandingError> {
        let app_name = text("app_name", &input.app_name, 40, APP_NAME)?;
        let (logo, email_logo) = logos(self.stored(), input)?;

        let next = Stored {
            tagline: text("tagline", &input.tagline, 60, TAGLINE)?,
            browser_title: text("browser_title", &input.browser_title, 60, app_name.as_deref().unwrap_or(APP_NAME))?,
            login_message: text("login_message", &input.login_message, 120, LOGIN_MESSAGE)?,
            app_name,
            logo,
            email_logo,
        };

        self.save(next, now).await?;

        Ok(self.view())
    }

    /// Back to Forge's own values.
    pub async fn reset(&self, now: Timestamp) -> Result<BrandingView, BrandingError> {
        self.save(Stored::default(), now).await?;

        Ok(self.view())
    }

    async fn save(&self, next: Stored, now: Timestamp) -> DomainResult<()> {
        if next == Stored::default() {
            self.inner.settings.delete_setting(SETTING_KEY).await?;
        } else {
            let json = serde_json::to_string(&next).map_err(DomainError::internal)?;
            self.inner.settings.put_setting(SETTING_KEY, &json, now).await?;
        }

        *self.inner.stored.write().unwrap_or_else(PoisonError::into_inner) = next;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &str = "data:image/png;base64,iVBORw0KGgo=";

    async fn branding() -> (Branding, Arc<forge_store::Store>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(forge_store::Store::open_sqlite(&dir.path().join("b.db")).await.unwrap());

        (Branding::load(store.clone()).await.unwrap(), store, dir)
    }

    #[tokio::test]
    async fn texts_and_logo_are_kept_and_reset() {
        let (b, store, _dir) = branding().await;
        assert!(!b.view().custom && b.logo().is_none());

        let input =
            BrandingInput { app_name: " Acme Cloud ".into(), logo: Some(PNG.into()), ..BrandingInput::default() };
        let v = b.set(&input, Timestamp(1)).await.unwrap();
        assert_eq!((v.texts.app_name.as_str(), v.texts.browser_title.as_str()), ("Acme Cloud", "Acme Cloud"));
        assert_eq!(v.texts.tagline, TAGLINE, "an empty text is Forge's own");
        assert_eq!(b.logo().unwrap().mime, "image/png");

        // A change without a logo keeps it, also after a restart.
        let input = BrandingInput { app_name: "Acme".into(), browser_title: "Ops".into(), ..BrandingInput::default() };
        b.set(&input, Timestamp(2)).await.unwrap();
        let again = Branding::load(store.clone()).await.unwrap();
        assert_eq!(again.view(), b.view());
        assert_eq!((again.view().texts.browser_title.as_str(), again.logo().is_some()), ("Ops", true));

        let input = BrandingInput { logo: Some(String::new()), ..BrandingInput::default() };
        assert!(!b.set(&input, Timestamp(3)).await.unwrap().custom, "everything is Forge's own again");
        b.set(&BrandingInput { tagline: "x".into(), ..BrandingInput::default() }, Timestamp(4)).await.unwrap();
        assert!(!b.reset(Timestamp(5)).await.unwrap().custom);
        assert_eq!(store.get_setting(SETTING_KEY).await.unwrap(), None);
    }

    #[tokio::test]
    async fn bad_texts_and_logos_are_refused() {
        let (b, _store, _dir) = branding().await;

        for input in [
            BrandingInput { app_name: "x".repeat(41), ..BrandingInput::default() },
            BrandingInput { tagline: "a\nb".into(), ..BrandingInput::default() },
            BrandingInput { logo: Some("data:text/html;base64,PGI+".into()), ..BrandingInput::default() },
            BrandingInput { logo: Some("data:image/png;base64,PGI+".into()), ..BrandingInput::default() },
            BrandingInput { logo: Some(format!("{PNG}{}", "A".repeat(MAX_LOGO))), ..BrandingInput::default() },
        ] {
            assert!(b.set(&input, Timestamp(1)).await.is_err(), "{:?}", input.app_name);
        }

        assert!(!b.view().custom);
    }

    #[tokio::test]
    async fn emails_carry_the_name_and_a_logo_mail_clients_show() {
        const SVG: &str = "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=";
        let (b, _store, _dir) = branding().await;
        assert_eq!(b.mail_brand(), MailBrand::FORGE);

        let input = |logo: Option<&str>, email_logo: Option<&str>| BrandingInput {
            app_name: "Acme Cloud".into(),
            logo: logo.map(Into::into),
            email_logo: email_logo.map(Into::into),
            ..BrandingInput::default()
        };

        // A PNG is shown as it is; an SVG only through its PNG.
        assert!(b.set(&input(Some(PNG), None), Timestamp(1)).await.unwrap().logo_in_email);
        let v = b.set(&input(Some(SVG), None), Timestamp(2)).await.unwrap();
        assert_eq!((v.logo_in_email, b.mail_brand().mark), (false, MailMark::None));
        assert!(b.set(&input(Some(SVG), Some(PNG)), Timestamp(3)).await.unwrap().logo_in_email);
        assert!(b.set(&input(None, None), Timestamp(4)).await.unwrap().logo_in_email, "a change of texts keeps it");
        let brand = b.mail_brand();
        assert_eq!((brand.name.as_ref(), brand.short()), ("Acme Cloud", "Acme Cloud"));
        assert!(matches!(brand.mark, MailMark::Own(MailLogo { mime: "image/png", .. })));

        // Not on its own, and nothing but a PNG.
        for bad in [input(None, Some(PNG)), input(Some(SVG), Some(SVG))] {
            assert!(matches!(b.set(&bad, Timestamp(5)).await, Err(BrandingError::EmailLogo)));
        }

        b.set(&input(Some(""), None), Timestamp(6)).await.unwrap();
        assert_eq!(b.mail_brand().mark, MailMark::Forge, "without a logo of its own");
    }
}
