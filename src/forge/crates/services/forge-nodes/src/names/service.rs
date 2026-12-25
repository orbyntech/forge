//! The names service: builds every workspace's lists and sends each node
//! its own, signed for that node alone.

use super::*;

/// Why sending a node its list failed. The text is the node's sync error.
#[derive(Debug, thiserror::Error)]
pub enum SendError {
    #[error("{0}")]
    Encode(#[from] serde_json::Error),
    #[error("{0}")]
    Queue(#[from] forge_core::node_commands::QueueError),
    #[error("the node did not answer")]
    NoAnswer,
    /// The node ran the command and reported this error.
    #[error("{0}")]
    Failed(String),
}

/// Why a stored compose file gives no names.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ComposeError(pub String);

/// Reads the services of a stored compose file (the stacks area's parser).
pub trait ComposeFiles: Send + std::marker::Sync + std::fmt::Debug {
    /// The compose file's `services` map (empty when it has none).
    fn services(&self, text: &str) -> Result<serde_json::Map<String, serde_json::Value>, ComposeError>;
}

/// What the names service reads and sends through.
#[derive(Debug, Clone)]
pub struct NamesPorts {
    pub servers: Arc<dyn ServerRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub deploys: Arc<dyn forge_core::deploy::DeploymentRepository>,
    pub facts: Arc<dyn FactsRepository>,
    pub stacks: Arc<dyn StackRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub fabrics: Arc<dyn FabricRepository>,
    pub compose: Arc<dyn ComposeFiles>,
    /// Queues the signed `names` command for each node.
    pub hub: Arc<dyn NodeCommands>,
    pub signer: Arc<CommandSigner>,
    pub clock: Arc<dyn Clock>,
    /// The address the node's agent last connected from (this process).
    pub live_address: fn(ServerId) -> Option<String>,
}

/// The `[names]` and `[dns]` settings the service uses.
#[derive(Debug, Clone)]
pub struct NamesConfig {
    /// Send every node the names (`[names] enabled`).
    pub enabled: bool,
    /// Also write them into Forge containers' hosts files.
    pub containers: bool,
    /// The server-host forge-dns addresses nodes forward to.
    pub upstream_forge_dns: Vec<String>,
    /// Where to write `names.json` for the server's forge-dns; `None` when
    /// it serves nothing here.
    pub records_path: Option<std::path::PathBuf>,
}

/// Fleet-wide local names (D-084) and their sync to every node.
#[derive(Debug)]
pub struct Names {
    pub(super) ports: NamesPorts,
    pub(super) config: NamesConfig,
    pub(super) suffix: NameSuffix,
    /// What each node should have and was sent.
    sync: Mutex<Sync>,
    /// Woken by [`Names::poke`].
    wake: Notify,
}

impl Names {
    /// The service with nothing sent yet.
    #[must_use]
    pub fn new(ports: NamesPorts, config: NamesConfig, suffix: NameSuffix) -> Self {
        Self { ports, config, suffix, sync: Mutex::new(Sync::default()), wake: Notify::new() }
    }

    /// The suffix lookup.
    #[must_use]
    pub fn suffix(&self) -> &NameSuffix {
        &self.suffix
    }

    /// A workspace's stored labels.
    pub async fn stored_labels(&self, ws: WorkspaceId) -> DomainResult<StoredLabels> {
        stored_labels(&*self.ports.servers, ws).await
    }

    /// Rebuild the lists soon (after a rename, enrollment or deployment). Pokes
    /// within [`DEBOUNCE`] of each other make one pass.
    pub fn poke(&self) {
        self.wake.notify_one();
    }

    /// Where one node stands.
    #[must_use]
    pub fn node_sync(&self, id: ServerId) -> Option<NodeSync> {
        let s = self.sync.lock().ok()?;
        let (h, list) = s.desired.get(&id)?;
        let sent = s.sent.get(&id);

        Some(NodeSync {
            names: list.entries.len(),
            in_sync: sent.is_some_and(|(sh, _)| sh == h),
            synced_at_ms: sent.map(|(_, at)| *at),
            error: s.failed.get(&id).map(|f| f.2.clone()),
        })
    }

    /// Called on every heartbeat: sends the node its list when due. A node
    /// that comes back online gets it again. Cheap when nothing is due.
    pub fn on_heartbeat(self: &Arc<Self>, server: ServerId, reconnected: bool) {
        if !self.config.enabled {
            return;
        }

        let now = self.ports.clock.now().0;

        let due = {
            let Ok(mut s) = self.sync.lock() else { return };

            if reconnected {
                s.sent.remove(&server);
            }

            if !s.desired.contains_key(&server) {
                // A node just enrolled: build its list on the next (debounced)
                // pass, not on the 30 s tick.
                self.poke();
            }

            due_now(&mut s, server, now).map(|d| (d, s.suffix.clone()))
        };

        if let Some((list, suffix)) = due {
            // The node just polled: no other node is woken with it.
            self.spawn_send(server, list, suffix, Duration::ZERO);
        }
    }

    /// Sends `list` to `server` after `delay`. The node stays in flight while it
    /// waits, so a heartbeat in between does not send it a second time.
    fn spawn_send(self: &Arc<Self>, server: ServerId, (h, list): Desired, suffix: String, delay: Duration) {
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let r = me.send(server, &list, suffix).await;
            let now = me.ports.clock.now().0;
            let Ok(mut s) = me.sync.lock() else { return };
            s.inflight.remove(&server);

            match r {
                Ok(()) => {
                    s.sent.insert(server, (h, now));
                    s.resend_after.insert(server, resend_after_ms(random_draw()));
                    s.failed.remove(&server);
                }
                Err(e) => {
                    let n = s.failed.get(&server).map_or(1, |f| f.0 + 1);
                    let wait = (30_000_i64 << (n - 1).min(10)).min(MAX_BACKOFF_MS);
                    tracing::debug!(%server, error = %e, "sending names failed; will retry");
                    s.failed.insert(server, (n, now + wait, e.to_string()));
                }
            }
        });
    }

    async fn send(&self, server: ServerId, names: &NodeNames, suffix: String) -> Result<(), SendError> {
        let cmd = host_names_command(
            names,
            NamesContext {
                suffix,
                containers: self.config.containers,
                upstream_forge_dns: self.config.upstream_forge_dns.clone(),
                now_ms: self.ports.clock.now().0,
            },
        )?;

        // Signed for this node alone: the body names it, and any other node
        // refuses the command (`CommandVerifier::verify`).
        let (body, signed) = self.ports.signer.issue(
            &server.to_string(),
            SYSTEM_PRINCIPAL,
            cmd,
            self.ports.clock.now(),
            Duration::from_secs(120),
        );
        self.ports.hub.enqueue(server, &body.operation_id, signed.into())?;
        let r = self.ports.hub.wait(&body.operation_id, Duration::from_secs(90)).await.ok_or(SendError::NoAnswer)?;
        if r.ok { Ok(()) } else { Err(SendError::Failed(r.error)) }
    }

    /// Rebuilds every node's list; nodes online with a changed list are sent
    /// it at once (the held heartbeat delivers it). One query per table for the
    /// whole fleet plus a few per workspace, whatever the number of nodes.
    pub async fn refresh(self: &Arc<Self>) {
        if !self.config.enabled {
            return;
        }

        let all = match self.ports.servers.list_servers(None).await {
            Ok(all) => all,
            Err(e) => {
                tracing::warn!(error = %e, "listing nodes for local names failed; skipping this pass");
                return;
            }
        };

        let shared = match self.load_shared(&all).await {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "loading local names failed; skipping this pass");
                return;
            }
        };

        let online: Vec<ServerId> = all.iter().filter(|s| s.status == AgentStatus::Online).map(|s| s.id).collect();
        let mut by_ws: BTreeMap<String, (WorkspaceId, Vec<Server>)> = BTreeMap::new();

        for s in all {
            by_ws.entry(s.workspace_id.to_string()).or_insert_with(|| (s.workspace_id, Vec::new())).1.push(s);
        }

        let mut desired = HashMap::new();
        let mut all_records: Vec<Records> = Vec::new();
        let records_path = self.config.records_path.clone();
        let serve_here = records_path.is_some();

        for (ws, servers) in by_ws.into_values() {
            match self.build_fleet(ws, servers, &shared).await {
                Ok(f) => {
                    desired.extend(f.lists());

                    if serve_here {
                        all_records.extend(f.clusters.keys().filter_map(|c| f.records_for(Some(*c)).records));
                    }
                }
                Err(e) => tracing::warn!(error = %e, "building local names failed"),
            }
        }

        if let Some(path) = records_path {
            self.write_server_records(path, all_records).await;
        }

        let now = self.ports.clock.now().0;

        let due: Vec<(ServerId, Desired)> = {
            let Ok(mut s) = self.sync.lock() else { return };
            s.desired = desired;
            s.suffix.clone_from(&shared.suffix);
            let known: HashSet<ServerId> = s.desired.keys().copied().collect();
            s.sent.retain(|k, _| known.contains(k));
            s.failed.retain(|k, _| known.contains(k));
            s.resend_after.retain(|k, _| known.contains(k));
            online.iter().filter_map(|id| due_now(&mut s, *id, now).map(|d| (*id, d))).collect()
        };

        for (id, d) in due {
            // A pass finds many nodes due at once; spread them over the change
            // gap so their held polls do not all end in the same moment.
            self.spawn_send(id, d, shared.suffix.clone(), within(CHANGE_GAP, random_draw()));
        }
    }

    /// Background loop: a pass every [`TICK`], and [`DEBOUNCE`] after a
    /// [`poke`]. Pokes during the wait or the pass fold into one more pass, so
    /// a thousand nodes enrolling cause a pass every few seconds, not a
    /// thousand.
    pub async fn run(self: Arc<Self>, mut shutdown: watch::Receiver<bool>) {
        let mut tick = tokio::time::interval(TICK);

        loop {
            tokio::select! {
                _ = tick.tick() => {}
                () = self.wake.notified() => {
                    tokio::select! {
                        () = tokio::time::sleep(DEBOUNCE) => {}
                        _ = shutdown.changed() => break,
                    }
                }
                _ = shutdown.changed() => break,
            }
            self.refresh().await;
        }
    }
}
