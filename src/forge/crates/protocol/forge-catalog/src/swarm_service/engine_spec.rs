//! The Engine API `ServiceSpec` of a [`ServiceDef`].

use serde_json::{Map, Value, json};

use super::*;

impl ServiceDef {
    /// The Engine API `ServiceSpec`.
    #[must_use]
    pub fn engine_spec(&self) -> Value {
        let s = &self.settings;
        let mut labels = Map::new();

        for (k, v) in &self.labels {
            labels.insert(k.clone(), json!(v));
        }

        let mounts: Vec<Value> = self
            .mounts
            .iter()
            .map(|m| match m {
                MountDef::Volume { name, target, read_only } => {
                    json!({ "Type": "volume", "Source": name, "Target": target, "ReadOnly": read_only })
                }
                MountDef::Bind { source, target, read_only } => {
                    json!({ "Type": "bind", "Source": source, "Target": target, "ReadOnly": read_only })
                }
            })
            .collect();
        let mut container = json!({
            "Image": self.image,
            "Env": self.env.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(),
            "Labels": labels,
            "Mounts": mounts,
            "ReadOnly": self.read_only,
            "Hosts": self.extra_hosts.iter().filter_map(|h| h.split_once(':').map(|(n, ip)| format!("{ip} {n}"))).collect::<Vec<_>>(),
        });

        for (kind, key) in
            [(crate::swarm_stack::ObjectKind::Secret, "Secrets"), (crate::swarm_stack::ObjectKind::Config, "Configs")]
        {
            let refs: Vec<Value> = self
                .objects
                .iter()
                .filter(|o| o.kind == kind)
                .map(|o| {
                    let name_key =
                        if kind == crate::swarm_stack::ObjectKind::Secret { "SecretName" } else { "ConfigName" };
                    json!({
                        "File": { "Name": o.file, "UID": o.uid, "GID": o.gid, "Mode": o.mode },
                        name_key: o.docker_name,
                    })
                })
                .collect();

            if !refs.is_empty() {
                container[key] = json!(refs);
            }
        }

        if !self.command.is_empty() {
            container["Command"] = json!(self.command);
        }

        if !self.args.is_empty() {
            container["Args"] = json!(self.args);
        }

        for (key, value) in [("User", &self.user), ("Hostname", &self.hostname)] {
            if !value.is_empty() {
                container[key] = json!(value);
            }
        }

        if self.stop_grace_secs > 0 {
            container["StopGracePeriod"] = json!(secs(self.stop_grace_secs));
        }

        if let Some(hc) = &self.healthcheck {
            container["Healthcheck"] = json!({
                "Test": ["CMD-SHELL", hc.command],
                "Interval": secs(hc.interval_secs),
                "Timeout": secs(hc.timeout_secs),
                "Retries": hc.retries,
                "StartPeriod": secs(hc.start_period_secs),
            });

            if hc.start_interval_secs > 0 {
                container["Healthcheck"]["StartInterval"] = secs(hc.start_interval_secs).into();
            }
        }

        let mut limits = Map::new();

        if self.cpu_millis > 0 {
            limits.insert("NanoCPUs".into(), json!(u64::from(self.cpu_millis) * 1_000_000));
        }

        if self.memory_mb > 0 {
            limits.insert("MemoryBytes".into(), json!(u64::from(self.memory_mb) * 1024 * 1024));
        }

        let mut placement = json!({
            "Constraints": s.constraints,
            "Preferences": s.spread.iter().map(|l| json!({ "Spread": { "SpreadDescriptor": l } })).collect::<Vec<_>>(),
        });

        if s.max_per_node > 0 {
            placement["MaxReplicas"] = json!(s.max_per_node);
        }

        let restart = json!({
            "Condition": match s.restart.condition {
                RestartCondition::Any => "any",
                RestartCondition::OnFailure => "on-failure",
                RestartCondition::None => "none",
            },
            "Delay": secs(s.restart.delay_secs),
            "MaxAttempts": s.restart.max_attempts,
        });
        let mut task = json!({
            "ContainerSpec": container,
            "Resources": { "Limits": limits },
            "RestartPolicy": restart,
            "Placement": placement,
            "Networks": [{ "Target": network_name(&self.environment_id) }],
        });

        if self.log_max_mb > 0 {
            task["LogDriver"] =
                json!({ "Name": "json-file", "Options": { "max-size": format!("{}m", self.log_max_mb) } });
        }

        let update = json!({
            "Parallelism": s.update.parallelism,
            "Delay": secs(s.update.delay_secs),
            "FailureAction": s.update.failure_action.as_docker(),
            "Monitor": secs(s.update.monitor_secs),
            "MaxFailureRatio": s.update.max_failure_ratio,
            "Order": match s.update.order { UpdateOrder::StartFirst => "start-first", UpdateOrder::StopFirst => "stop-first" },
        });
        let mut rollback = update.clone();
        rollback["FailureAction"] = json!("pause");

        let mode = match s.mode {
            ServiceMode::Replicated => json!({ "Replicated": { "Replicas": s.replicas } }),
            ServiceMode::Global => json!({ "Global": {} }),
        };

        let publish = match s.publish {
            PublishMode::Ingress => "ingress",
            PublishMode::Host => "host",
        };

        let ports: Vec<Value> = self
            .ports
            .iter()
            .map(|p| {
                let mut v = json!({
                    "Protocol": match p.protocol { Protocol::Tcp => "tcp", Protocol::Udp => "udp" },
                    "TargetPort": p.target,
                    "PublishMode": publish,
                });

                if let Some(h) = p.published {
                    v["PublishedPort"] = json!(h);
                }

                v
            })
            .collect();
        let mut spec = json!({
            "Name": self.docker_name(),
            "Labels": {
                MANAGED_LABEL: "true",
                SERVICE_ID_LABEL: self.service_id,
                SLOT_LABEL: self.slot,
                "forge.environment.id": self.environment_id,
                "forge.environment": self.environment,
                "forge.service": self.service,
            },
            "TaskTemplate": task,
            "Mode": mode,
            "UpdateConfig": update,
            "RollbackConfig": rollback,
            "EndpointSpec": { "Mode": "vip", "Ports": ports },
        });
        let print = fingerprint(&spec);
        spec["Labels"][SPEC_LABEL] = json!(print);
        spec["TaskTemplate"]["ContainerSpec"]["Labels"][SPEC_LABEL] = json!(print);

        spec
    }
}

fn secs(n: u32) -> u64 {
    u64::from(n) * NANOS
}
