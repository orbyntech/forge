//! Where this control plane runs.

use serde::Deserialize;

#[cfg(test)]
use super::*;

/// Where this control plane runs. Shown in the console; whether MFA is
/// required is a separate choice (`[security] require_mfa`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DeploymentMode {
    #[default]
    Production,
    Staging,
    Development,
    Test,
}

impl DeploymentMode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::Staging => "staging",
            Self::Development => "development",
            Self::Test => "test",
        }
    }
}

impl std::fmt::Display for DeploymentMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for DeploymentMode {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> anyhow::Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "production" | "prod" => Ok(Self::Production),
            "staging" => Ok(Self::Staging),
            "development" | "dev" => Ok(Self::Development),
            "test" => Ok(Self::Test),
            other => anyhow::bail!(
                "FORGE_ENVIRONMENT: unknown environment {other:?} (production, staging, development, test)"
            ),
        }
    }
}

#[cfg(test)]
mod environment_tests {
    use super::*;

    #[test]
    fn mfa_is_the_operators_choice_in_any_environment() {
        assert!(!ServerConfig::default().configured_mfa_required(), "off by default: MFA is each user's choice");
        let on = ServerConfig {
            security: SecuritySettings { require_mfa: true, ..SecuritySettings::default() },
            ..ServerConfig::default()
        };
        assert!(on.configured_mfa_required(), "an operator can still require it");

        for environment in
            [DeploymentMode::Production, DeploymentMode::Staging, DeploymentMode::Development, DeploymentMode::Test]
        {
            let off = ServerConfig {
                environment,
                security: SecuritySettings { require_mfa: false, ..SecuritySettings::default() },
                ..ServerConfig::default()
            };
            assert!(off.validate().is_ok() && !off.configured_mfa_required(), "{environment}");
            let alias = ServerConfig { environment, dev_skip_mfa: true, ..ServerConfig::default() };
            assert!(alias.validate().is_ok() && !alias.configured_mfa_required(), "dev_skip_mfa is an alias for off");
        }

        assert_eq!("DEV".parse::<DeploymentMode>().ok(), Some(DeploymentMode::Development));
        assert!("prd2".parse::<DeploymentMode>().is_err());
    }
}
