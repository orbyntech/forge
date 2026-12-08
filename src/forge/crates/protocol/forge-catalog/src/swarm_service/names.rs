//! Docker names, slots, labels and the definition fingerprint of Swarm services.

use serde_json::Value;

/// A Forge id as Swarm object names carry it: the UUID's 32 hex digits.
fn compact(id: &str) -> Option<String> {
    let hex: String = id.chars().filter(|c| *c != '-').collect();
    (id.len() == 36 && hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
}

/// Whether `id` is a Forge id (a canonical UUID).
#[must_use]
pub fn id_ok(id: &str) -> bool {
    compact(id).is_some()
}

/// Longest chosen Docker service name: Docker allows 63, and a slot adds `-a`.
pub const MAX_NAME: usize = 61;

/// A Docker service name Forge accepts: `a-z`, `0-9` and `-`, not starting
/// or ending with `-`, up to [`MAX_NAME`].
#[must_use]
pub fn docker_name_ok(n: &str) -> bool {
    (1..=MAX_NAME).contains(&n.len())
        && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !n.starts_with('-')
        && !n.ends_with('-')
}

/// `<environment>-<service>` as a Docker name: lowercased, other characters
/// as `-`, cut to [`MAX_NAME`]. `None` when nothing usable is left.
#[must_use]
pub fn default_name(environment: &str, service: &str) -> Option<String> {
    let mut out = String::new();

    for c in format!("{environment}-{service}").chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }

    let cut: String = out.trim_matches('-').chars().take(MAX_NAME).collect();
    let name = cut.trim_end_matches('-').to_owned();

    docker_name_ok(&name).then_some(name)
}

/// The Swarm service of Forge service `service_id` in `slot`: `forge-<id>`
/// (unslotted) or `forge-<id>-a` / `-b`. Made from the id, so two
/// environments can never name the same service.
#[must_use]
pub fn service_name(service_id: &str, slot: &str) -> String {
    let base = format!("forge-{}", compact(service_id).unwrap_or_default());
    if slot.is_empty() { base } else { format!("{base}-{slot}") }
}

/// A slot Forge uses: `""` (unslotted), `a` or `b`.
#[must_use]
pub fn slot_ok(slot: &str) -> bool {
    matches!(slot, "" | "a" | "b")
}

/// Label carrying the slot on a Swarm service.
pub const SLOT_LABEL: &str = "forge.slot";

/// Label (on the service and on its containers) with the fingerprint of the
/// definition: an identical re-send is skipped, and tasks of the current
/// definition can be told from older ones.
pub const SPEC_LABEL: &str = "forge.spec";

/// FNV-1a (64 bit): a stable fingerprint, not a security measure.
pub(super) fn fingerprint(v: &Value) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;

    for b in v.to_string().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }

    format!("{h:016x}")
}

/// The overlay network of environment `environment_id`.
#[must_use]
pub fn network_name(environment_id: &str) -> String {
    format!("forge-net-{}", compact(environment_id).unwrap_or_default())
}

/// Label carrying the Forge service id on a Swarm service: every operation
/// checks it before it touches the service.
pub const SERVICE_ID_LABEL: &str = "forge.service.id";
