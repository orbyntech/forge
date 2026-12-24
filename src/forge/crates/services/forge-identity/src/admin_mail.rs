//! Mail to the platform administrators about a problem of the server itself.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use forge_core::mail::{AdminNotifier, DirectMail, accepted};
use forge_core::ports::{RoleBindingRepository, UserRepository};
use forge_core::{DomainResult, EntityRef, Role};

use crate::system_email::SystemEmail;

/// Sends through the system email.
#[derive(Debug, Clone)]
pub struct AdminMail {
    pub email: SystemEmail,
    pub bindings: Arc<dyn RoleBindingRepository>,
    pub users: Arc<dyn UserRepository>,
}

impl AdminMail {
    async fn addresses(&self) -> DomainResult<BTreeSet<String>> {
        let mut to = BTreeSet::new();

        for b in self.bindings.list_bindings().await? {
            if b.role != Role::PlatformAdmin || b.scope != EntityRef::platform() {
                continue;
            }

            let user = self.users.get_user(b.user_id).await?;

            if !user.disabled {
                to.extend(user.email);
            }
        }

        Ok(to)
    }

    async fn send(&self, subject: &str, body: &str) -> DomainResult<()> {
        if !self.email.ready().await? {
            return Ok(());
        }

        for to in self.addresses().await? {
            let mail = DirectMail { to, subject: subject.to_owned(), body: body.to_owned(), action: None };

            match self.email.send(&mail).await {
                Ok(o) if accepted(o) => {}
                Ok(o) => tracing::warn!(result = ?o, "a mail to a platform administrator was not accepted"),
                Err(e) => tracing::warn!(error = %e, "a mail to a platform administrator was not sent"),
            }
        }

        Ok(())
    }
}

#[async_trait]
impl AdminNotifier for AdminMail {
    async fn notify_admins(&self, subject: &str, body: &str) {
        if let Err(e) = self.send(subject, body).await {
            tracing::warn!(error = %e, "telling the platform administrators failed");
        }
    }
}
