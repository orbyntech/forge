import { BellOff, Clock, Eye, Undo2, Zap } from "lucide-react";
import { type ReactNode, useState } from "react";

import { useCatalog, useServers } from "../../api/hooks";
import { useRollbackUpdate, useUpdateNotice } from "../../api/packageUpdates";
import { nodeName, type UpdateRow } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { updateVersions } from "../../lib/packageUpdates";
import { upstream } from "../../lib/packageVersion";
import { Confirm, type RowAction, RowMenu } from "../ui";
import { outage, PackageUpdateDialog } from "./PackageUpdateDialog";
import { shortId } from "../../lib/shortId";

const REMIND_DAYS = 7;

/**
 * What people can do with an installation's update, for row menus: update,
 * skip, put off, show again and go back. Render `dialogs` once; `review`
 * opens the update dialog.
 */
export function usePackageUpdateMenu(): { actions: (r: UpdateRow | undefined) => RowAction[]; review: (r: UpdateRow) => void; showAgain: (r: UpdateRow) => void; dialogs: ReactNode } {
  const nodes = useServers().data ?? [];
  const packages = useCatalog().data?.packages ?? [];
  const notice = useUpdateNotice();
  const rollback = useRollbackUpdate();
  const toast = useToast();
  const [updating, setUpdating] = useState<UpdateRow>();
  const [goingBack, setGoingBack] = useState<UpdateRow>();
  const host = (id: string) => {
    const n = nodes.find((x) => x.id === id);
    return n ? nodeName(n) : shortId(id);
  };

  const change = (r: UpdateRow, c: Parameters<typeof notice.mutate>[0]["change"], done: string) =>
    notice.mutate(
      { id: r.installation_id, change: c },
      {
        onSuccess: () => {
          toast(done);
          setUpdating(undefined);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );
  const showAgain = (r: UpdateRow) => change(r, { action: "show" }, `Showing updates of ${r.name} again`);

  /** Everything but the update itself. */
  const later = (r: UpdateRow): RowAction[] => {
    const wait = r.status.endsWith("ing") ? `Wait: ${r.status}` : undefined;
    return [
      { label: "Show again", icon: Eye, hidden: !r.quiet, onSelect: () => showAgain(r) },
      { label: "Skip this version", icon: BellOff, hidden: !r.kind || r.quiet, onSelect: () => change(r, { action: "skip", build: r.candidate }, `Skipped ${r.name} ${updateVersions(r).to}; a newer version shows again`) },
      { label: `Remind me in ${REMIND_DAYS} days`, icon: Clock, hidden: !r.kind || r.quiet, onSelect: () => change(r, { action: "remind_later", days: REMIND_DAYS }, `Reminding you in ${REMIND_DAYS} days`) },
      { label: `Go back to ${upstream(r.previous ?? "")}`, icon: Undo2, tone: "warn", hidden: !r.previous, disabled: !!wait, hint: wait, onSelect: () => (setUpdating(undefined), setGoingBack(r)) },
    ];
  };
  const actions = (r: UpdateRow | undefined): RowAction[] => {
    if (!r) return [];
    const wait = r.status.endsWith("ing") ? `Wait: ${r.status}` : undefined;
    return [{ label: `Update to ${updateVersions(r).to}`, icon: Zap, tone: "accent", hidden: !r.kind, disabled: !!wait, hint: wait, onSelect: () => setUpdating(r) }, ...later(r)];
  };

  const goBack = (r: UpdateRow) =>
    rollback.mutate(r.installation_id, {
      onSuccess: () => {
        toast(`Going back to ${r.name} ${upstream(r.previous ?? "")} on ${host(r.server_id)}`);
        setGoingBack(undefined);
      },
      onError: (e) => toast(errorText(e), "error"),
    });

  const dialogs = (
    <>
      {updating && (
        <PackageUpdateDialog key={updating.installation_id} r={updating} node={host(updating.server_id)} onClose={() => setUpdating(undefined)} menu={<RowMenu actions={later(updating)} label="More choices for this update" />} />
      )}
      {goingBack && (
        <Confirm
          open
          onOpenChange={(o) => !o && setGoingBack(undefined)}
          title={`Go back to ${goingBack.name} ${upstream(goingBack.previous ?? "")} on ${host(goingBack.server_id)}?`}
          confirmLabel="Go back"
          busy={rollback.isPending}
          onConfirm={() => goBack(goingBack)}
          body={
            <div className="space-y-2 text-sm-dense">
              <p className="font-mono text-xs break-all">
                {goingBack.installed} → {goingBack.previous}
              </p>
              <p>{outage(goingBack, packages.find((p) => p.id === goingBack.package), host(goingBack.server_id))}</p>
              <p>Forge does not offer the version you leave again; a newer one shows as usual.</p>
            </div>
          }
        />
      )}
    </>
  );

  return { actions, review: setUpdating, showAgain, dialogs };
}
