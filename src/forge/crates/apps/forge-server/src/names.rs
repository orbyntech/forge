//! The stacks area's compose parser as the [`ComposeFiles`] port of
//! fleet-wide local names (D-084, [`forge_nodes::names`]).

use forge_nodes::names::{ComposeError, ComposeFiles};

/// [`ComposeFiles`] over the stacks area's parser.
#[derive(Debug)]
pub struct StackCompose;

impl ComposeFiles for StackCompose {
    fn services(&self, text: &str) -> Result<serde_json::Map<String, serde_json::Value>, ComposeError> {
        let tree = forge_stacks::stacks::parse_compose(text).map_err(ComposeError)?;

        // A file without services names nothing.
        Ok(tree.get("services").and_then(serde_json::Value::as_object).cloned().unwrap_or_default())
    }
}
