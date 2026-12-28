// Why no terminal can be opened on a node, shown in place of the accounts.
import { Link } from "@tanstack/react-router";
import { Clock, KeyRound } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../../api/access";
import type { NodeAccess } from "../../api/loginGrants";
import { AskMoreTime } from "../approvals/AskMoreTime";
import { time } from "../ui";
import { Hint } from "../ui/forge";
import { type AccountChoice, blockedText, endsAtText } from "./accountChoice";

export function LoginBlocked({ reason, nodeId, node, access, onLeave }: { reason: NonNullable<AccountChoice["blocked"]>; nodeId: string; node: string; access: NodeAccess | null | undefined; onLeave: () => void }) {
  const canGrant = useMyCapabilities().data?.users_manage === true && reason !== "no_access" && reason !== "closed";
  const [asking, setAsking] = useState(false);
  return (
    <Hint tone="warn" icon={reason === "closed" ? <Clock className="i" /> : <KeyRound className="i" />}>
      <span className="text-sm-dense">{blockedText(reason, node, access?.closed ?? "")}</span>
      {reason === "no_shell" && (
        <ul className="mt-1.5 max-h-32 space-y-1 overflow-y-auto">
          {(access?.commands ?? []).map((c) => (
            <li key={c} className="font-mono text-2xs break-all select-all">
              {c}
            </li>
          ))}
        </ul>
      )}
      {reason === "closed" && (
        <button type="button" className="mt-1.5 block text-xs font-medium text-accent hover:underline" onClick={() => setAsking(true)}>
          Ask for more time
        </button>
      )}
      {asking && <AskMoreTime node={{ id: nodeId, name: node }} onClose={() => setAsking(false)} />}
      {canGrant && (
        <Link to="/team" search={{ tab: "logins" }} onClick={onLeave} className="mt-1.5 block text-xs font-medium text-accent hover:underline">
          Open Node logins
        </Link>
      )}
    </Hint>
  );
}

/** When the access ends by itself. */
export function AccessEnds({ at }: { at: number | null | undefined }) {
  if (!at) return null;
  return (
    <p className="text-xs text-warn" title={time(at)}>
      Your access ends {endsAtText(at, Date.now())}, and the terminal with it.
    </p>
  );
}
