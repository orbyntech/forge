//! The wire messages of a command and its answer, as the node command port
//! in `forge-core` names them (`forge_core::node_commands`). Field for field;
//! nothing is dropped either way.

use forge_core::node_commands::{NodeAnswer, SignedNodeCommand};

use crate::messages::{CommandResult, SignedCommand};

impl From<SignedCommand> for SignedNodeCommand {
    fn from(c: SignedCommand) -> Self {
        Self { body: c.body, signature: c.signature, key_id: c.key_id }
    }
}

impl From<SignedNodeCommand> for SignedCommand {
    fn from(c: SignedNodeCommand) -> Self {
        Self { body: c.body, signature: c.signature, key_id: c.key_id }
    }
}

impl From<CommandResult> for NodeAnswer {
    fn from(r: CommandResult) -> Self {
        Self { operation_id: r.operation_id, ok: r.ok, output: r.output, error: r.error, error_code: r.error_code }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_command_converts_both_ways_unchanged() {
        let wire = SignedCommand { body: vec![1, 2, 3], signature: vec![9; 64], key_id: "k1".into() };
        let back = SignedCommand::from(SignedNodeCommand::from(wire.clone()));

        assert_eq!(back, wire);
    }

    #[test]
    fn an_answer_keeps_every_field() {
        let r = CommandResult {
            operation_id: "op-1".into(),
            ok: false,
            output: "out".into(),
            error: "no systemd".into(),
            error_code: "unsupported".into(),
        };
        let a = NodeAnswer::from(r);

        assert_eq!(
            a,
            NodeAnswer {
                operation_id: "op-1".into(),
                ok: false,
                output: "out".into(),
                error: "no systemd".into(),
                error_code: "unsupported".into()
            }
        );
    }
}
