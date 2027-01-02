//! The notification service.

use std::sync::Arc;

use forge_core::Clock;
use forge_core::alerts::AlertRepository;
use forge_core::mail_brand::MailBranding;
use forge_core::notifications::NotificationRepository;
use forge_core::shown_time::ShownTime;

use self::background::Sources;
use self::people::People;
use crate::silence::Silences;

use super::*;

/// Channels, policies and delivery.
#[derive(Debug, Clone)]
pub struct Notifier {
    pub store: Arc<dyn NotificationRepository>,
    pub alerts: Arc<dyn AlertRepository>,
    pub transport: Arc<dyn Transport>,
    /// Sends email channels' messages (D-113).
    pub mail: Arc<dyn MailTransport>,
    pub secrets: Arc<dyn ChannelSecrets>,
    pub names: Arc<dyn ResourceNames>,
    /// What an alert email says around the alarm (D-354).
    pub sources: Sources,
    pub clock: Arc<dyn Clock>,
    /// Writes the times in emails (D-304).
    pub times: Arc<dyn ShownTime>,
    /// The name and picture emails carry (D-305).
    pub brand: Arc<dyn MailBranding>,
    pub config: NotifyConfig,
    pub pauses: ChannelPauses,
    pub silences: Silences,
    /// Users, roles and access, for the people a policy emails (D-117).
    pub people: People,
}
