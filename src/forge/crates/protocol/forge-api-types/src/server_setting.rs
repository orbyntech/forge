//! Server settings: the bodies of setting the public address and of
//! sending a test system email.

use serde::{Deserialize, Serialize};

/// `PUT /server/public-address`: the address links and enrolment use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PublicAddressRequest {
    /// `https://forge.example.com`: scheme, host and optional port; no path.
    pub value: String,
}

/// `PUT /server/timezone`: the time zone emails show times in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TimezoneRequest {
    /// An IANA name, such as `Europe/Amsterdam`; `UTC` for UTC only.
    pub name: String,
}

/// `POST /server/system-email/test`: where to send a test message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SystemEmailTest {
    /// Where to send it; default: your own email address.
    #[serde(default)]
    pub to: Option<String>,
}

#[cfg(test)]
mod tests;
