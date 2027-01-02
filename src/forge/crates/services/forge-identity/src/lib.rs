//! Identity: who the caller is. Authorization (what they may do) lives in
//! `forge-authz`.
//!
//! * [`password`] — Argon2id hashing.
//! * [`totp`] — RFC 6238 one-time codes (MFA).
//! * [`IdentityService`] — login, sessions (web cookie + CSRF, bearer),
//!   OAuth 2.1 authorization code + PKCE for the desktop/mobile apps.
//! * [`oidc`] — SSO against an external OpenID Connect provider.
//! * [`passkeys`] — passkeys (WebAuthn) for sign-in and step-up, verified
//!   in-house by [`webauthn`] with ring (see DECISIONS.md D-055).
//! * Sign-in protection: [`throttle`], [`challenge`] (proof of work) and
//!   [`captcha`]; [`password_recovery`] and the [`system_email`] it sends
//!   through; [`mfa_config`], [`mfa_policy`], [`mfa_methods`], [`access`] and [`console_access`] (S5).
//! * [`accounts`] — person accounts as an administrator manages them.
//! * [`webhook_run_as`] — the service accounts deploy webhooks run as.

pub mod access;
pub mod accounts;
pub mod admin_mail;
pub mod branding;
pub mod captcha;
pub mod cbor;
pub mod challenge;
mod connectors;
pub mod console_access;
mod device;
pub mod mfa_config;
pub mod mfa_methods;
pub mod mfa_policy;
pub mod oidc;
pub mod once_per_window;
pub mod passkeys;
pub mod password;
mod password_login;
pub mod password_recovery;
pub mod pkce;
mod service;
pub mod session_activity;
pub mod system_email;
pub mod throttle;
pub mod timezone;
pub mod totp;
pub mod webauthn;
pub mod webhook_run_as;

pub use connectors::{
    Grant, MAX_REDIRECT_URIS, MetadataClient, check_metadata_url, is_metadata_client_id, parse_metadata_document,
    redirect_host, validate_redirect_uri,
};
pub use device::device_code_hash;
pub use password_login::FactorProof;
pub use service::{
    AuthenticatedSession, IdentityConfig, IdentityError, IdentityService, LoginOutcome, OAuthClient, TokenPair,
    WebSessionTokens, same_resource, sign_in_names,
};
