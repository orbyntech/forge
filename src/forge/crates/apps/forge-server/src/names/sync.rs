//! The names sync: what each node is sent, and when.

use super::*;

/// What one node is sent: its hosts-file list and, inside a fabric, its
/// cluster's record set for forge-dns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeNames {
    pub entries: Vec<NameEntry>,
    /// `None` outside a fabric (no forge-dns there).
    pub records: Option<Records>,
    /// The zone `records` answer for (`<cluster>.<suffix>`); empty without.
    pub zone: String,
    /// `entries` as sent, serialised once per pass for every node that
    /// shares this list. `None` until then; [`send`] serialises it itself.
    pub entries_json: Option<Arc<str>>,
}

/// A node's names and their hash.
pub(super) type Desired = (u64, Arc<NodeNames>);

impl Fleet {
    /// Every node's list. Two nodes get the same list unless they sit in
    /// different fabrics or one has a loopback address of its own (only it
    /// sees that row), so a list is built and hashed once per (fabric,
    /// loopback owner) and shared: a few lists for a thousand nodes, not a
    /// thousand lists of a thousand names.
    #[must_use]
    pub(super) fn lists(&self) -> HashMap<ServerId, Desired> {
        let loopback: HashSet<ServerId> =
            self.rows.iter().filter(|r| r.address.is_some_and(|a| a.is_loopback())).map(|r| r.server_id).collect();
        let mut built: HashMap<(Option<ClusterId>, Option<ServerId>), Desired> = HashMap::new();
        let mut out = HashMap::with_capacity(self.servers.len());

        for s in &self.servers {
            let key = (s.cluster_id, loopback.contains(&s.id).then_some(s.id));
            let d = built
                .entry(key)
                .or_insert_with(|| {
                    let mut names = NodeNames { entries: self.entries_for(s), ..self.records_for(s.cluster_id) };

                    // A failure leaves it unset: `send` then serialises the
                    // list itself and reports the error for that node.
                    names.entries_json = serde_json::to_string(&names.entries).ok().map(Arc::from);

                    (hash(&names), Arc::new(names))
                })
                .clone();
            out.insert(s.id, d);
        }

        out
    }

    /// The record set of a cluster with a fabric: every row in it with a
    /// mesh address. `generated_at_ms` is set when it is sent, so the hash
    /// changes only with the records.
    pub(super) fn records_for(&self, cluster: Option<ClusterId>) -> NodeNames {
        let Some(c) = cluster else { return NodeNames::default() };

        let (Some(subnet), Some(label)) = (self.subnets.get(&c), self.clusters.get(&c)) else {
            return NodeNames::default();
        };

        let zone = format!("{label}.{}", self.suffix);
        let inputs: Vec<RecordInput> = self
            .rows
            .iter()
            .filter(|r| r.cluster_id == Some(c))
            .filter_map(|r| {
                Some(RecordInput {
                    name: r.name.clone(),
                    ip: r.mesh_address?,
                    srv: r.srv.clone(),
                    ptr_preferred: r.kind == KIND_REPLICA || r.kind == KIND_NODE,
                })
            })
            .collect();
        let records = build_records(std::slice::from_ref(&zone), &inputs, &[*subnet], 0);

        NodeNames { entries: Vec::new(), records: Some(records), zone, entries_json: None }
    }
}

#[derive(Debug, Default)]
pub(super) struct Sync {
    /// What each node should have: hash and list.
    pub(super) desired: HashMap<ServerId, Desired>,
    /// The suffix the lists were built with (sent along; read once per pass,
    /// not once per send).
    pub(super) suffix: String,
    /// What each node was last sent successfully, and when.
    pub(super) sent: HashMap<ServerId, (u64, i64)>,
    /// When each node is due its repair resend, in ms after its last send:
    /// [`RESEND`] plus a random part drawn at each send, so nodes sent
    /// together are not resent together. Absent means [`RESEND`].
    pub(super) resend_after: HashMap<ServerId, i64>,
    pub(super) inflight: HashSet<ServerId>,
    /// Failures in a row and when to try again.
    pub(super) failed: HashMap<ServerId, (u32, i64, String)>,
}

pub(super) fn sync() -> &'static Mutex<Sync> {
    static S: OnceLock<Mutex<Sync>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Sync::default()))
}

pub(super) fn wake() -> &'static Notify {
    static N: OnceLock<Notify> = OnceLock::new();
    N.get_or_init(Notify::new)
}

/// Rebuild the lists soon (after a rename, enrollment or deployment). Pokes
/// within [`DEBOUNCE`] of each other make one pass.
pub fn poke() {
    wake().notify_one();
}

pub(super) fn hash(names: &NodeNames) -> u64 {
    // FNV-1a over the rendered lines and records: stable across restarts.
    let lines = names.entries.iter().flat_map(|e| format!("{}\t{}\n", e.ip, e.name).into_bytes());

    // Records serialise deterministically (sorted); an error hashes as empty.
    let records = names.records.as_ref().and_then(|r| serde_json::to_vec(&r.records).ok()).unwrap_or_default();

    lines
        .chain(names.zone.bytes())
        .chain(records)
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Sync state of one node, for the API.
#[derive(Debug, Clone, Serialize)]
pub struct NodeSync {
    pub names: usize,
    pub in_sync: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synced_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Where one node stands.
#[must_use]
pub fn node_sync(id: ServerId) -> Option<NodeSync> {
    let s = sync().lock().ok()?;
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
pub fn on_heartbeat(state: &AppState, server: ServerId, reconnected: bool) {
    if !state.config.names.enabled {
        return;
    }

    let now = state.clock.now().0;

    let due = {
        let Ok(mut s) = sync().lock() else { return };

        if reconnected {
            s.sent.remove(&server);
        }

        if !s.desired.contains_key(&server) {
            // A node just enrolled: build its list on the next (debounced)
            // pass, not on the 30 s tick.
            poke();
        }

        due_now(&mut s, server, now).map(|d| (d, s.suffix.clone()))
    };

    if let Some((list, suffix)) = due {
        // The node just polled: no other node is woken with it.
        spawn_send(state, server, list, suffix, Duration::ZERO);
    }
}

pub(super) fn due_now(s: &mut Sync, server: ServerId, now: i64) -> Option<Desired> {
    let (h, list) = s.desired.get(&server)?.clone();

    if s.inflight.contains(&server) || s.failed.get(&server).is_some_and(|f| f.1 > now) {
        return None;
    }

    let ms = |d: Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);

    match s.sent.get(&server) {
        // In sync: only the periodic repair resend.
        Some((sh, at)) if *sh == h && now - at < s.resend_after.get(&server).copied().unwrap_or(ms(RESEND)) => {
            return None;
        }
        // Changed, but sent a moment ago: while a fleet enrolls every list
        // changes on every pass; a node gets at most one list per gap.
        Some((sh, at)) if *sh != h && now - at < ms(CHANGE_GAP) => return None,
        _ => {}
    }

    s.inflight.insert(server);

    Some((h, list))
}

/// Sends `list` to `server` after `delay`. The node stays in flight while it
/// waits, so a heartbeat in between does not send it a second time.
pub(super) fn spawn_send(state: &AppState, server: ServerId, (h, list): Desired, suffix: String, delay: Duration) {
    let state = state.clone();
    tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        let r = send(&state, server, &list, suffix).await;
        let now = state.clock.now().0;
        let Ok(mut s) = sync().lock() else { return };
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
                s.failed.insert(server, (n, now + wait, e));
            }
        }
    });
}

pub(super) async fn send(state: &AppState, server: ServerId, names: &NodeNames, suffix: String) -> Result<(), String> {
    let cmd = host_names_command(
        names,
        NamesContext {
            suffix,
            containers: state.config.names.containers,
            upstream_forge_dns: state.config.dns.second_tier().iter().map(ToString::to_string).collect(),
            now_ms: state.clock.now().0,
        },
    )
    .map_err(|e| e.to_string())?;

    // Signed for this node alone: the body names it, and any other node
    // refuses the command (`CommandVerifier::verify`).
    let (body, signed) =
        state.signer.issue(&server.to_string(), SYSTEM_PRINCIPAL, cmd, state.clock.now(), Duration::from_secs(120));
    state.hub.enqueue(server, &body.operation_id, signed).map_err(|e| e.to_string())?;
    let r = state.hub.wait(&body.operation_id, Duration::from_secs(90)).await.ok_or("the node did not answer")?;
    if r.ok { Ok(()) } else { Err(r.error) }
}

/// What a `names` command carries besides the node's list.
pub(super) struct NamesContext {
    pub(super) suffix: String,
    pub(super) containers: bool,
    pub(super) upstream_forge_dns: Vec<String>,
    /// Stamped on the record set: forge-dns uses it as the zone serial, so
    /// it is the send time, not the time the list was built.
    pub(super) now_ms: i64,
}

/// The unsigned `names` command for one node's list. The hosts list is the
/// one serialised for the pass when there is one.
pub(super) fn host_names_command(names: &NodeNames, ctx: NamesContext) -> serde_json::Result<Command> {
    let entries_json = match &names.entries_json {
        Some(j) => j.to_string(),
        None => serde_json::to_string(&names.entries)?,
    };

    let records_json = match &names.records {
        Some(r) => {
            let stamped = Records { generated_at_ms: ctx.now_ms, ..r.clone() };
            serde_json::to_string(&stamped)?
        }
        None => String::new(),
    };

    Ok(Command::HostNames(HostNames {
        entries_json,
        containers: ctx.containers,
        suffix: ctx.suffix,
        records_json,
        zone: names.zone.clone(),
        upstream_forge_dns: ctx.upstream_forge_dns,
    }))
}

/// Rebuilds every node's list; nodes online with a changed list are sent
/// it at once (the held heartbeat delivers it). One query per table for the
/// whole fleet plus a few per workspace, whatever the number of nodes.
pub async fn refresh(state: &AppState) {
    if !state.config.names.enabled {
        return;
    }

    let all = match state.store.list_servers(None).await {
        Ok(all) => all,
        Err(e) => {
            tracing::warn!(error = %e, "listing nodes for local names failed; skipping this pass");
            return;
        }
    };

    let shared = match load_shared(state, &all).await {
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
    let serve_here = !state.config.dns.listen.is_empty();

    for (ws, servers) in by_ws.into_values() {
        match build_fleet(state, ws, servers, &shared).await {
            Ok(f) => {
                desired.extend(f.lists());

                if serve_here {
                    all_records.extend(f.clusters.keys().filter_map(|c| f.records_for(Some(*c)).records));
                }
            }
            Err(e) => tracing::warn!(error = %e, "building local names failed"),
        }
    }

    if serve_here {
        write_server_records(state, all_records).await;
    }

    let now = state.clock.now().0;

    let due: Vec<(ServerId, Desired)> = {
        let Ok(mut s) = sync().lock() else { return };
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
        spawn_send(state, id, d, shared.suffix.clone(), within(CHANGE_GAP, random_draw()));
    }
}

/// A random draw for [`within`].
pub(super) fn random_draw() -> u64 {
    u64::from_le_bytes(forge_secrets::crypto::random_bytes::<8>())
}

/// A delay below `max` (zero when `max` is zero) for the draw `r`, to the
/// nanosecond.
pub(super) fn within(max: Duration, r: u64) -> Duration {
    let span = u64::try_from(max.as_nanos()).unwrap_or(u64::MAX);

    if span == 0 { Duration::ZERO } else { Duration::from_nanos(r % span) }
}

/// The repair resend interval for the draw `r`: [`RESEND`] plus up to a
/// fifth of it (10 to 12 minutes).
pub(super) fn resend_after_ms(r: u64) -> i64 {
    let d = RESEND + within(RESEND / 5, r);

    i64::try_from(d.as_millis()).unwrap_or(i64::MAX)
}

/// Background loop: a pass every [`TICK`], and [`DEBOUNCE`] after a
/// [`poke`]. Pokes during the wait or the pass fold into one more pass, so
/// a thousand nodes enrolling cause a pass every few seconds, not a
/// thousand.
pub(crate) async fn run(state: AppState, mut shutdown: watch::Receiver<bool>) {
    let mut tick = tokio::time::interval(TICK);

    loop {
        tokio::select! {
            _ = tick.tick() => {}
            () = wake().notified() => {
                tokio::select! {
                    () = tokio::time::sleep(DEBOUNCE) => {}
                    _ = shutdown.changed() => break,
                }
            }
            _ = shutdown.changed() => break,
        }
        refresh(&state).await;
    }
}
