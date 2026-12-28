// Why no terminal can be opened on a node, shown in place of the accounts.
import { Link } from "@tanstack/react-router";
import { KeyRound } from "lucide-react";

import { useMyCapabilities } from "../../api/access";
import { Hint } from "../ui/forge";
import { type AccountChoice, blockedText } from "./accountChoice";

export function LoginBlocked({ reason, node, commands, onLeave }: { reason: NonNullable<AccountChoice["blocked"]>; node: string; commands: string[]; onLeave: () => void }) {
  const canGrant = useMyCapabilities().data?.users_manage === true && reason !== "no_access";
  return (
    <Hint tone="warn" icon={<KeyRound className="i" />}>
      <span className="text-sm-dense">{blockedText(reason, node)}</span>
      {reason === "no_shell" && (
        <ul className="mt-1.5 max-h-32 space-y-1 overflow-y-auto">
          {commands.map((c) => (
            <li key={c} className="font-mono text-2xs break-all select-all">
              {c}
            </li>
          ))}
        </ul>
      )}
      {canGrant && (
        <Link to="/team" search={{ tab: "logins" }} onClick={onLeave} className="mt-1.5 block text-xs font-medium text-accent hover:underline">
          Open Node logins
        </Link>
      )}
    </Hint>
  );
}
