//! Naming, slotting and validation of a [`ServiceDef`].

use super::*;

impl ServiceDef {
    /// The Docker service name for a new service: the chosen name, else
    /// `<environment>-<service>`, with `-a` / `-b` for a slot. Falls back to
    /// the id-based [`service_name`]. An existing service keeps its name.
    #[must_use]
    pub fn docker_name(&self) -> String {
        let base = if self.settings.name.is_empty() {
            default_name(&self.environment, &self.service)
        } else {
            Some(self.settings.name.clone())
        };

        match base {
            Some(b) if self.slot.is_empty() => b,
            Some(b) => format!("{b}-{}", self.slot),
            None => service_name(&self.service_id, &self.slot),
        }
    }

    /// The definition for `slot`, publishing each port on the slot's own
    /// port from `ports` (service port, see [`PortDef::service_port`] → slot
    /// port), so two slots run side by side. The edge sends traffic there.
    pub fn into_slot(mut self, slot: &str, ports: &std::collections::BTreeMap<u16, u16>) -> Result<Self, String> {
        if !slot_ok(slot) || slot.is_empty() {
            return Err("a slot is `a` or `b`".into());
        }

        for p in &mut self.ports {
            let port = p.service_port();
            p.published = Some(*ports.get(&port).ok_or_else(|| format!("no slot port for port {port}"))?);
        }

        self.slot = slot.to_owned();
        self.validate()?;

        Ok(self)
    }

    /// Host folders this service binds (normalized).
    #[must_use]
    pub fn bind_sources(&self) -> Vec<String> {
        self.mounts
            .iter()
            .filter_map(|m| match m {
                MountDef::Bind { source, .. } => crate::stacks::normalize_abs(source),
                MountDef::Volume { .. } => None,
            })
            .collect()
    }

    /// Checks everything before a node runs it. Runs on the control plane
    /// and again in the node's root helper.
    pub fn validate(&self) -> Result<(), String> {
        if !id_ok(&self.service_id) || !id_ok(&self.environment_id) || !slot_ok(&self.slot) {
            return Err("invalid service id, environment id or slot".into());
        }

        if self.image.is_empty() || !crate::apps::valid_image_ref(&self.image) {
            return Err("a container service needs a valid image reference".into());
        }

        if self.env.len() > 500 || !self.env.iter().all(|(k, v)| crate::apps::valid_env_key(k) && !v.contains('\0')) {
            return Err("invalid environment variable".into());
        }

        for word in self.command.iter().chain(&self.args) {
            if word.len() > 16 * 1024 || word.contains('\0') {
                return Err("command words must be text without NUL, up to 16 KiB".into());
            }
        }

        for (what, v) in [("user", &self.user), ("hostname", &self.hostname)] {
            if v.len() > 253 || v.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err(format!("invalid {what}"));
            }
        }

        if self.mounts.len() > 64 {
            return Err("at most 64 mounts".into());
        }

        for m in &self.mounts {
            match m {
                MountDef::Volume { name, target, .. } => {
                    if !volume_name_ok(name) || !container_path_ok(target) {
                        return Err(format!("volume `{name}:{target}` is not allowed"));
                    }
                }
                MountDef::Bind { source, target, .. } => {
                    if let Some(why) = crate::stacks::protected_host_path(source) {
                        return Err(format!("binding `{source}` is not allowed: {why}"));
                    }

                    if !container_path_ok(target) {
                        return Err(format!("mount target `{target}` must be an absolute container path"));
                    }
                }
            }
        }

        if let Some(h) = &self.healthcheck
            && (h.command.trim().is_empty() || h.command.len() > 4096 || h.command.contains('\0'))
        {
            return Err("invalid health check command".into());
        }

        if !self.extra_hosts.iter().all(|h| {
            h.split_once(':').is_some_and(|(n, ip)| volume_name_ok(n) && ip.parse::<std::net::IpAddr>().is_ok())
        }) {
            return Err("extra hosts are `name:ip`".into());
        }

        if self.labels.len() > 64
            || !self.labels.iter().all(|(k, v)| {
                label_name_ok(k) && !k.starts_with("forge.") && v.len() <= 1024 && !v.chars().any(char::is_control)
            })
        {
            return Err("labels: letters, digits, `.` `-` `_`; `forge.*` is reserved".into());
        }

        if self.ports.len() > 64 || self.ports.iter().any(|p| p.target == 0 || p.published == Some(0)) {
            return Err("invalid port".into());
        }

        // Slot ports are Forge's: a slot publishes only there, and nothing
        // else may, so one service can never take another's slot port.
        let slot_range = crate::deploy::SLOT_PORTS;

        for p in self.ports.iter().filter_map(|p| p.published) {
            if self.slot.is_empty() == slot_range.contains(&p) {
                return Err(if self.slot.is_empty() {
                    format!(
                        "port {p} is reserved for Forge's deployment slots ({}-{})",
                        slot_range.start(),
                        slot_range.end()
                    )
                } else {
                    format!("slot port {p} is outside Forge's slot range")
                });
            }
        }

        if self.objects.len() > 128 {
            return Err("at most 128 secrets and configs".into());
        }

        for o in &self.objects {
            let named = o.docker_name.rsplit_once(".v").is_some_and(|(n, v)| {
                crate::swarm_stack::object_name_ok(n) && !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())
            });

            let file_ok = match o.kind {
                crate::swarm_stack::ObjectKind::Secret => {
                    container_path_ok(&o.file)
                        || (!o.file.is_empty()
                            && o.file.len() <= 255
                            && o.file.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')))
                }
                crate::swarm_stack::ObjectKind::Config => container_path_ok(&o.file),
            };

            let id_ok = |v: &str| (1..=10).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit());

            if !named || !file_ok || !id_ok(&o.uid) || !id_ok(&o.gid) || o.mode > 0o777 {
                return Err(format!("invalid secret or config `{}`", o.docker_name));
            }
        }

        self.settings.validate()
    }
}
