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
