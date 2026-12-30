//! The volumes a node last reported, for places that say how much room is
//! left (alert emails).

use crate::ServerId;

/// A mounted volume and how full it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeVolume {
    pub mount_point: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
}

impl NodeVolume {
    /// Use in percent, to a hundredth; 0 for a volume without a size.
    #[must_use]
    pub fn used_percent(&self) -> f64 {
        let hundredths = (u128::from(self.used_bytes) * 10_000).checked_div(u128::from(self.total_bytes)).unwrap_or(0);

        f64::from(u32::try_from(hundredths).unwrap_or(u32::MAX)) / 100.0
    }
}

/// What nodes last said about their volumes.
pub trait NodeVolumes: Send + Sync + std::fmt::Debug {
    /// Empty when the node has not reported since the server started.
    fn node_volumes(&self, server: ServerId) -> Vec<NodeVolume>;
}
