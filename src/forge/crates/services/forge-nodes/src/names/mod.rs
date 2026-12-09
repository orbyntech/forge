//! Fleet-wide local names (D-084): node labels and the suffix.

pub mod labels;
pub mod suffix;

pub use labels::{NodeLabel, StoredLabels, derived_label, environment_slug, free_label, node_labels, stored_labels};
pub use suffix::{NameSuffix, SUFFIX_KEY, SuffixSource};
