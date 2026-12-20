//! Partial updates: telling a field sent as `null` from a field left out.

use serde::{Deserialize, Deserializer};

/// For `#[serde(default, deserialize_with = "crate::present::present")]` on
/// an `Option<Option<T>>`: an absent field stays `None` (unchanged), `null`
/// becomes `Some(None)` (clear) and a value `Some(Some(v))`.
pub(crate) fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}
