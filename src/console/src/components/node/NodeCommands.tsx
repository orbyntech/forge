import { ListChecks } from "lucide-react";

import { nodeFacts, type Server } from "../../api/types";
import { Mono, ago } from "../ui";
import { Card } from "../ui/forge";

/**
 * What the node's own allowlist (`allowed_commands` in `agent.toml`) lets
 * Forge do. Only the machine's operator can change it, never the server.
 */
export function NodeCommands({ node }: { node: Server }) {
  const f = nodeFacts(node);

  return (
    <Card
      title="Allowed commands"
      icon={
        <span className="hd-ic">
          <ListChecks className="i" />
        </span>
      }
      aside={f.collected_at_ms ? <span className="xs faint">Reported {ago(f.collected_at_ms)}</span> : undefined}
    >
      {!f.allowed_commands ? (
        <p className="muted sm">This node does not report its allowlist yet. It does once its agent is updated.</p>
      ) : (
        <dl className="dl">
          <dt>Refused</dt>
          <dd>
            {f.refused_commands?.length ? (
              <span className="row wrap">
                {f.refused_commands.map((c) => (
                  <span key={c} className="badge b-warn mono">
                    {c}
                  </span>
                ))}
              </span>
            ) : (
              "None: the node accepts everything Forge can send"
            )}
          </dd>
          <dt>Allowed</dt>
          <dd className="mono sm">{f.allowed_commands.join(", ") || "None"}</dd>
        </dl>
      )}
      <p className="muted sm mt">
        Set on the machine itself, with <Mono>allowed_commands</Mono> in <Mono>agent.toml</Mono>. Restart the agent after a change.
      </p>
    </Card>
  );
}
