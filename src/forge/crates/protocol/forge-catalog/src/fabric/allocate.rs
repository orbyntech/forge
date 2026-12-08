//! Lease allocation and subnet suggestions.

use super::*;

/// Compute the leases for the current owners. `previous` are the stored leases
/// (kept where still valid), `pins` are manual assignments (validated first).
pub fn allocate(
    spec: &FabricSpec,
    nodes: &[String],
    services: &[String],
    previous: &[Lease],
    pins: &[Lease],
) -> Result<Vec<Lease>, String> {
    let l = spec.layout();
    if nodes.len() as u64 > l.max_nodes() {
        return Err(format!("{} nodes do not fit in {} (at most {})", nodes.len(), spec.subnet, l.max_nodes()));
    }

    let wanted = |kind: LeaseKind, owner: &str| match kind {
        LeaseKind::Node | LeaseKind::Block => nodes.iter().any(|n| n == owner),
        LeaseKind::Service => services.iter().any(|s| s == owner),
    };

    let fits = |le: &Lease| -> bool {
        match le.kind {
            LeaseKind::Node => {
                le.cidr.prefix() == 32
                    && l.offset(le.cidr.first()).is_some_and(|o| (l.nodes.0..=l.nodes.1).contains(&o))
            }
            LeaseKind::Service => {
                le.cidr.prefix() == 32
                    && l.offset(le.cidr.first()).is_some_and(|o| (l.services.0..=l.services.1).contains(&o))
            }
            LeaseKind::Block => (0..l.blocks).any(|i| l.block(i) == Some(le.cidr)),
        }
    };

    let mut out: Vec<Lease> = Vec::new();
    let clash = |out: &[Lease], c: &Cidr| out.iter().any(|x| x.cidr.overlaps(c));

    // 1. Pins: must fit their region and not collide.
    for p in pins {
        if !wanted(p.kind, &p.owner) {
            continue;
        }

        if !fits(p) {
            return Err(format!(
                "{} for {} is outside the {} range of {}",
                p.cidr,
                p.owner,
                p.kind.as_str(),
                spec.subnet
            ));
        }

        if clash(&out, &p.cidr) {
            return Err(format!("{} is assigned twice", p.cidr));
        }

        if out.iter().any(|x| x.kind == p.kind && x.owner == p.owner) {
            return Err(format!("{} has two manual {} assignments", p.owner, p.kind.as_str()));
        }

        out.push(Lease { pinned: true, ..p.clone() });
    }

    let has = |out: &[Lease], k: LeaseKind, o: &str| out.iter().any(|x| x.kind == k && x.owner == o);

    // 2. Keep previous leases that are still wanted, valid and free.
    for p in previous {
        if wanted(p.kind, &p.owner) && fits(p) && !has(&out, p.kind, &p.owner) && !clash(&out, &p.cidr) {
            out.push(Lease { pinned: false, ..p.clone() });
        }
    }

    // 3. New owners take the lowest free slot.
    let host = |o: u64| l.subnet.nth(o).and_then(|ip| Cidr::new(ip, 32).ok());

    for n in nodes {
        if !has(&out, LeaseKind::Node, n) {
            let c = (l.nodes.0..=l.nodes.1)
                .filter_map(host)
                .find(|c| !clash(&out, c))
                .ok_or("no free node address left")?;
            out.push(Lease { kind: LeaseKind::Node, owner: n.clone(), cidr: c, pinned: false });
        }

        if !has(&out, LeaseKind::Block, n) {
            let c =
                (0..l.blocks).filter_map(|i| l.block(i)).find(|c| !clash(&out, c)).ok_or("no free node block left")?;
            out.push(Lease { kind: LeaseKind::Block, owner: n.clone(), cidr: c, pinned: false });
        }
    }

    for s in services {
        if !has(&out, LeaseKind::Service, s) {
            let c = (l.services.0..=l.services.1)
                .filter_map(host)
                .find(|c| !clash(&out, c))
                .ok_or("no free service address left")?;
            out.push(Lease { kind: LeaseKind::Service, owner: s.clone(), cidr: c, pinned: false });
        }
    }

    out.sort_by_key(|a| (a.kind, a.cidr));

    Ok(out)
}

/// The first `/prefix` network in `pool` that overlaps nothing in `taken`.
pub fn suggest_subnet(pool: Cidr, prefix: u8, taken: &[Cidr]) -> Option<Cidr> {
    if prefix < pool.prefix() {
        return None;
    }

    let count = 1u64 << (prefix - pool.prefix()).min(24);

    (0..count).filter_map(|i| pool.subnet(prefix, i)).find(|c| !taken.iter().any(|t| t.overlaps(c)))
}

/// Default pool clusters are carved from.
pub const DEFAULT_POOL: &str = "10.64.0.0/10";
