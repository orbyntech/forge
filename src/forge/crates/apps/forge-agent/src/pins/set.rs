//! Changes to a pin set: adding, removing, announcements and parsing.

use forge_proto::messages::{ServerKey, ServerKeys};

use super::{
    FILE, LABEL_MANUAL, MAX_PINS, MAX_REVOKED, Pin, PinError, PinSet, RETIRED_KEPT, announcement_digest, canonical,
    clean_label,
};

impl PinSet {
    /// The pinned fingerprints.
    #[must_use]
    pub fn fingerprints(&self) -> Vec<String> {
        self.server_keys.iter().map(|p| p.sha256.clone()).collect()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.server_keys.is_empty()
    }

    #[must_use]
    pub fn contains(&self, fp: &str) -> bool {
        self.server_keys.iter().any(|p| p.sha256 == fp)
    }

    /// Whether Forge revoked `fp` (any form).
    #[must_use]
    pub fn is_revoked(&self, fp: &str) -> bool {
        canonical(fp).is_ok_and(|fp| self.revoked.contains(&fp))
    }

    /// [`Self::add`] by an operator: a revoked key needs `force`, which
    /// also forgets the revocation.
    pub fn add_checked(&mut self, fp: &str, label: &str, now_ms: i64, force: bool) -> Result<bool, PinError> {
        let c = canonical(fp)?;
        if self.revoked.contains(&c) {
            if !force {
                return Err(PinError::Revoked(forge_pki::short_fingerprint(&c)));
            }

            self.revoked.retain(|r| *r != c);
        }

        self.add(&c, label, now_ms)
    }

    /// Applies a verified announcement: refuses a replay (older sequence,
    /// or the same sequence with other content), drops revoked keys, then
    /// [`Self::apply_announcement`]. Returns whether the set changed.
    pub fn apply_verified(&mut self, keys: &ServerKeys, now_ms: i64) -> Result<bool, PinError> {
        let digest = announcement_digest(keys);

        if keys.sequence < self.sequence {
            return Err(PinError::Stale { got: keys.sequence, applied: self.sequence });
        }

        if keys.sequence == self.sequence && keys.sequence > 0 {
            if self.announcement_digest.as_deref().is_some_and(|d| d != digest) {
                return Err(PinError::Replayed(keys.sequence));
            }

            if self.announcement_digest.is_some() {
                return Ok(false);
            }
        }

        let mut changed = false;

        for r in &keys.revoked {
            let r = canonical(r)?;
            let before = self.server_keys.len();
            self.server_keys.retain(|p| p.sha256 != r);
            changed |= self.server_keys.len() != before;

            if !self.revoked.contains(&r) {
                self.revoked.push(r);
                changed = true;
            }
        }

        if self.revoked.len() > MAX_REVOKED {
            let extra = self.revoked.len() - MAX_REVOKED;
            self.revoked.drain(..extra);
        }

        let allowed: Vec<ServerKey> = keys
            .keys
            .iter()
            .filter(|k| canonical(&k.sha256).is_ok_and(|fp| !self.revoked.contains(&fp)))
            .cloned()
            .collect();
        changed |= self.apply_announcement(&allowed, now_ms)?;

        if keys.sequence > 0 && (self.sequence != keys.sequence || self.announcement_digest.as_deref() != Some(&digest))
        {
            self.sequence = keys.sequence;
            self.announcement_digest = Some(digest);
            changed = true;
        }

        Ok(changed)
    }

    /// Adds a key (or renames it and makes it active again). Returns
    /// whether the set changed.
    pub fn add(&mut self, fp: &str, label: &str, now_ms: i64) -> Result<bool, PinError> {
        let fp = canonical(fp)?;
        let label = clean_label(label);

        if let Some(p) = self.server_keys.iter_mut().find(|p| p.sha256 == fp) {
            let changed = p.label != label || p.retired_ms.is_some();
            p.label = label;
            p.retired_ms = None;

            return Ok(changed);
        }

        self.make_room()?;
        self.server_keys.push(Pin { sha256: fp, label, added_ms: now_ms, retired_ms: None });

        Ok(true)
    }

    /// Removes a key. Returns whether it was pinned.
    pub fn remove(&mut self, fp: &str) -> Result<bool, PinError> {
        let fp = canonical(fp)?;
        let before = self.server_keys.len();
        self.server_keys.retain(|p| p.sha256 != fp);

        Ok(self.server_keys.len() != before)
    }

    /// Drops the oldest retired key when the set is full.
    fn make_room(&mut self) -> Result<(), PinError> {
        if self.server_keys.len() < MAX_PINS {
            return Ok(());
        }

        let oldest = self
            .server_keys
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.retired_ms.map(|r| (r, i)))
            .min()
            .map(|(_, i)| i)
            .ok_or(PinError::Full)?;
        self.server_keys.remove(oldest);

        Ok(())
    }

    /// Applies the keys Forge announced (already verified): adds new ones,
    /// retires announced keys it no longer names, drops keys retired longer
    /// than [`RETIRED_KEPT`]. Keys added by hand are left alone. Returns
    /// whether the set changed.
    pub fn apply_announcement(&mut self, keys: &[ServerKey], now_ms: i64) -> Result<bool, PinError> {
        let announced: Vec<(String, String)> = keys
            .iter()
            .map(|k| canonical(&k.sha256).map(|fp| (fp, clean_label(&k.label))))
            .collect::<Result<_, _>>()?;

        if announced.is_empty() {
            return Ok(false);
        }

        let mut changed = false;

        for (fp, label) in &announced {
            match self.server_keys.iter_mut().find(|p| &p.sha256 == fp) {
                Some(p) => {
                    let relabel = p.label != *label && p.label != LABEL_MANUAL;
                    if relabel || p.retired_ms.is_some() {
                        if relabel {
                            p.label.clone_from(label);
                        }

                        p.retired_ms = None;
                        changed = true;
                    }
                }
                None => {
                    self.make_room()?;
                    self.server_keys.push(Pin {
                        sha256: fp.clone(),
                        label: label.clone(),
                        added_ms: now_ms,
                        retired_ms: None,
                    });
                    changed = true;
                }
            }
        }

        let kept = i64::try_from(RETIRED_KEPT.as_millis()).unwrap_or(i64::MAX);

        for p in &mut self.server_keys {
            if p.retired_ms.is_none() && p.label != LABEL_MANUAL && !announced.iter().any(|(fp, _)| *fp == p.sha256) {
                p.retired_ms = Some(now_ms);
                changed = true;
            }
        }

        let before = self.server_keys.len();
        self.server_keys.retain(|p| p.retired_ms.is_none_or(|r| now_ms - r < kept));

        Ok(changed || self.server_keys.len() != before)
    }

    pub fn parse(text: &str, origin: &str) -> Result<Self, PinError> {
        let set: Self = toml::from_str(text).map_err(|e| PinError::Parse(origin.into(), e.to_string()))?;
        if set.server_keys.len() > MAX_PINS {
            return Err(PinError::Parse(origin.into(), format!("more than {MAX_PINS} keys")));
        }

        for p in &set.server_keys {
            if forge_pki::parse_fingerprint(&p.sha256).as_deref() != Some(p.sha256.as_str()) {
                return Err(PinError::Parse(origin.into(), format!("bad fingerprint {}", p.sha256)));
            }
        }

        Ok(set)
    }

    pub fn to_toml(&self) -> Result<String, PinError> {
        toml::to_string_pretty(self).map_err(|e| PinError::Parse(FILE.into(), e.to_string()))
    }
}
