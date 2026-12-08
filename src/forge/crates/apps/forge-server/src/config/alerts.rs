//! The `[alerts]` settings of `forge.toml` as the values alarm
//! notifications apply (D-110).

use std::time::Duration;

use forge_alerts::notify::NotifyConfig;
use forge_alerts::notify::target::TargetRules;
use forge_core::Backoff;
use forge_core::public_address::PublicAddress;

use super::AlertSettings;

impl AlertSettings {
    /// The target rules the operator configured.
    #[must_use]
    pub const fn target_rules(&self) -> TargetRules {
        TargetRules {
            allow_http: self.webhook_allow_http,
            allow_private: self.webhook_allow_private,
            allow_loopback: self.webhook_allow_loopback,
        }
    }

    /// Delivery settings; `lease` is how long one attempt holds a delivery.
    #[must_use]
    pub fn notify_config(&self, public_url: PublicAddress, lease: Duration) -> NotifyConfig {
        NotifyConfig {
            rules: self.target_rules(),
            max_attempts: self.delivery_attempts,
            retry: Backoff::new(
                Duration::from_secs(self.delivery_retry_base_secs),
                Duration::from_secs(self.delivery_retry_max_secs),
            ),
            lease,
            public_url,
            ..NotifyConfig::default()
        }
    }
}
