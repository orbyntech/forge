import { Link } from "@tanstack/react-router";
import { ArrowRight, ExternalLink, Loader2, Zap } from "lucide-react";
import { type ReactNode, useState } from "react";

import { useCatalog, useInstallations, useServices } from "../../api/hooks";
import { useApplyUpdate } from "../../api/packageUpdates";
import type { CatalogPackage, UpdateRow } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { keepsData, servicesAffected, UPDATE_KIND } from "../../lib/packageUpdates";
import { Button, Modal } from "../ui";
import { UpdateKindBadge } from "./PackageUpdateBadge";

/** What stops while another build of a package goes in, and for how long. */
export function outage(r: Pick<UpdateRow, "package" | "name">, pkg: CatalogPackage | undefined, node: string): string {
  if (r.package === "docker") return `The Docker daemon restarts, and every container on ${node} restarts with it. Expect a short outage of all of them.`;
  if (pkg?.kind === "container") return `${r.name} on ${node} stops while the container of the new image starts. Expect a short outage.`;
  return `The service restarts to load the new build. Expect a short outage of ${r.name} on ${node}.`;
}

/**
 * Asks before an update: from what to what, what restarts, who depends on
 * it, and an explicit tick where the new version converts data.
 */
export function PackageUpdateDialog({ r, node, onClose, menu }: { r: UpdateRow; node: string; onClose: () => void; /** Skip, remind later, go back. */ menu?: ReactNode }) {
  const pkg = useCatalog().data?.packages?.find((p) => p.id === r.package);
  const services = useServices();
  const failure = (useInstallations().data ?? []).find((i) => i.id === r.installation_id)?.last_error;
  const apply = useApplyUpdate();
  const toast = useToast();
  const [accepted, setAccepted] = useState(false);
  const affected = servicesAffected(Array.isArray(services.data) ? services.data : [], r);
  const busy = r.status.endsWith("ing");

  const update = () =>
    apply.mutate(
      { id: r.installation_id, build: r.candidate, accept_major: r.needs_migration && accepted ? true : undefined },
      {
        onSuccess: () => {
          toast(`Updating ${r.name} on ${node}`);
          onClose();
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title={`Update ${r.name} on ${node}?`}>
      <div className="space-y-3 text-sm-dense">
        <div className="flex flex-wrap items-center gap-2 rounded-md border border-line bg-panel-2/50 px-3 py-2 font-mono text-xs break-all">
          {r.installed} <ArrowRight className="size-3.5 shrink-0 text-faint" aria-label="to" /> {r.candidate}
          <span className="ml-auto font-sans">
            <UpdateKindBadge r={r} />
          </span>
        </div>
        <p className="text-xs text-muted">
          {r.kind && UPDATE_KIND[r.kind].hint}{" "}
          {r.release_notes && (
            <a href={r.release_notes} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 text-accent hover:underline">
              Release notes <ExternalLink className="size-3.5" aria-hidden />
            </a>
          )}
        </p>
        {failure && (
          <p className="rounded border border-bad/40 bg-bad-soft p-2 text-xs break-words text-bad">
            <b>Last job failed:</b> {failure}
          </p>
        )}
        <div>
          <div className="mb-1 text-xs font-medium text-muted">What happens</div>
          <ol className="list-decimal space-y-0.5 pl-4 text-xs">
            <li>
              Forge installs exactly <span className="font-mono break-all">{r.candidate}</span>
              {r.manager && ` with ${r.manager}`}.
            </li>
            <li className="text-warn">{outage(r, pkg, node)}</li>
            <li>Forge checks that the node reports the new version.</li>
          </ol>
        </div>
        {affected.length > 0 ? (
          <div>
            <div className="mb-1 text-xs font-medium text-muted">Services on this node it interrupts</div>
            <ul className="flex max-h-28 flex-wrap gap-x-3 gap-y-0.5 overflow-y-auto text-xs">
              {affected.map((a) => (
                <li key={a.id} className="max-w-full truncate">
                  <Link to="/services/$serviceId" params={{ serviceId: a.id }} className="text-accent hover:underline">
                    {a.name}
                  </Link>
                </li>
              ))}
            </ul>
          </div>
        ) : (
          <p className="text-xs text-muted">{services.isSuccess ? "No Forge service you can see on this node depends on it." : "The services that depend on it are not known."}</p>
        )}
        {keepsData(pkg) && <p className="text-xs">Forge does not take backups. {r.name} keeps data on the node, so make a backup before you update.</p>}
        {r.needs_migration && (
          <label className="flex items-start gap-2 rounded-md bg-bad-soft px-2.5 py-2 text-xs text-bad">
            <input type="checkbox" className="mt-0.5" checked={accepted} onChange={(e) => setAccepted(e.target.checked)} />
            <span>I have a backup and read the release notes. This major version converts the data of {r.name}, and without a backup there is no way back.</span>
          </label>
        )}
      </div>
      <div className="mt-5 flex flex-wrap items-center gap-2">
        {menu}
        <Button className="ml-auto" onClick={onClose}>
          Cancel
        </Button>
        <Button
          variant="primary"
          disabled={apply.isPending || busy || !r.kind || (r.needs_migration && !accepted)}
          title={busy ? `Wait: ${r.status}` : r.needs_migration && !accepted ? "Confirm the major version first" : undefined}
          onClick={update}
        >
          {apply.isPending ? <Loader2 className="size-4 animate-spin" /> : <Zap className="size-4" />} Update now
        </Button>
      </div>
    </Modal>
  );
}
