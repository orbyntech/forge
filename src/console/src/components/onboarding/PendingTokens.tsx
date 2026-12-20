import { KeyRound } from "lucide-react";
import { useState } from "react";

import { type PendingEnrollmentToken, usePendingEnrollmentTokens, useRevokeEnrollmentToken } from "../../api/enrollment";
import { useClusters } from "../../api/hooks";
import { errorText, useToast } from "../../app/toast";
import { Button, Confirm, Empty, ErrorNote, Mono, Skeleton, Table, Td, ago, time } from "../ui";

/** Unused enrollment tokens that have not expired, each with a revoke action. */
export function PendingTokens() {
  const q = usePendingEnrollmentTokens();
  const clusters = useClusters();
  const [revoking, setRevoking] = useState<PendingEnrollmentToken | null>(null);
  const clusterName = (id: string | null) => (id ? (clusters.data?.find((c) => c.id === id)?.name ?? id) : "—");

  return (
    <section>
      <h3 className="mb-1 font-semibold">Unused tokens</h3>
      <p className="mb-2 text-xs text-faint">Tokens that have not enrolled a node yet. Revoke one you no longer need: it stops working at once.</p>
      <div className="overflow-hidden rounded-md border border-line bg-panel">
        {q.isLoading ? (
          <Skeleton rows={2} />
        ) : q.isError ? (
          <ErrorNote error={q.error} />
        ) : (q.data ?? []).length === 0 ? (
          <Empty compact icon={<KeyRound />} title="No unused tokens" />
        ) : (
          <Table head={["Token", "Hostname", "Cluster", "Expires", ""]}>
            {(q.data ?? []).map((t) => (
              <tr key={t.id}>
                <Td>
                  <Mono>{t.id}</Mono>
                </Td>
                <Td>{t.hostname ?? "—"}</Td>
                <Td>{clusterName(t.cluster_id)}</Td>
                <Td title={time(t.expires_at)}>{ago(t.expires_at)}</Td>
                <Td className="text-right">
                  <Button variant="ghost" onClick={() => setRevoking(t)} aria-label={`Revoke token ${t.id}`}>
                    Revoke
                  </Button>
                </Td>
              </tr>
            ))}
          </Table>
        )}
      </div>
      {revoking && <RevokeConfirm key={revoking.id} token={revoking} onClose={() => setRevoking(null)} />}
    </section>
  );
}

function RevokeConfirm({ token, onClose }: { token: PendingEnrollmentToken; onClose: () => void }) {
  const revoke = useRevokeEnrollmentToken();
  const toast = useToast();
  return (
    <Confirm
      open
      onOpenChange={(o) => !o && onClose()}
      title="Revoke this enrollment token?"
      confirmLabel="Revoke token"
      busy={revoke.isPending}
      onConfirm={() =>
        revoke.mutate(token.id, {
          onSuccess: () => {
            toast("Enrollment token revoked");
            onClose();
          },
          onError: (e) => toast(errorText(e), "error"),
        })
      }
      body={
        <p>
          Token <Mono>{token.id}</Mono>
          {token.hostname ? ` (for ${token.hostname})` : ""} can no longer enroll a node. An installer that is running with it fails at the enroll step.
        </p>
      }
    />
  );
}
