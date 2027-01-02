import { useState } from "react";

import { useAcceptHostname } from "../../api/hooks";
import type { Server } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Confirm } from "../ui";
import { Hint } from "../ui/forge";

/** Says that the machine reports another hostname than Forge holds, and lets a node manager accept it (D-293). */
export function HostnameNotice({ node, canManage }: { node: Server; canManage: boolean }) {
  const accept = useAcceptHostname();
  const toast = useToast();
  const [confirming, setConfirming] = useState(false);
  const reported = node.reported_hostname;

  if (!reported || node.status === "revoked") return null;

  return (
    <div className="mb">
      <Hint>
        <span className="row wrap" style={{ gap: 8 }}>
          <span>
            This machine reports the hostname <b className="mono">{reported}</b>. Forge still uses <b className="mono">{node.hostname}</b>.
          </span>
          {canManage && (
            <button type="button" className="btn sm" onClick={() => setConfirming(true)}>
              Use the new hostname
            </button>
          )}
        </span>
      </Hint>
      {confirming && (
        <Confirm
          open
          onOpenChange={setConfirming}
          title={`Use ${reported} as the hostname?`}
          body="Forge shows this name, and asks for it when you revoke or remove the node. The display name and the local DNS name stay as they are. Scripts that find the node by its old hostname need the new one."
          confirmLabel="Use the new hostname"
          busy={accept.isPending}
          onConfirm={() =>
            accept.mutate(
              { id: node.id, hostname: reported },
              {
                onSuccess: () => {
                  toast(`Hostname is now ${reported}`);
                  setConfirming(false);
                },
                onError: (e) => toast(errorText(e), "error"),
              },
            )
          }
        />
      )}
    </div>
  );
}
