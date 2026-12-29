import { Check, ChevronLeft, ChevronRight, Download, Loader2, TriangleAlert } from "lucide-react";
import { NodeJobTabs } from "./JobLog";
import { useEffect, useMemo, useState } from "react";

import { useClusters, useInstallations, useInstallPackage, useMe, useServers } from "../api/hooks";
import { type CatalogPackage, nodeFacts, nodeName, type PackageParam } from "../api/types";
import { errorText, useToast } from "../app/toast";
import { versionLabel } from "../lib/packageVersion";
import { choiceValue, type VersionChoice } from "../lib/versionChoice";
import { choiceText, FitProblems, useVersionFit, VersionStep } from "./versions/VersionStep";
import { Badge, Button, Field, Input, Modal, Mono, Select, Status } from "./ui";
import { shortId } from "../lib/shortId";

const STEPS = ["Nodes", "Version", "Settings", "Review"] as const;

function ParamInput({ p, value, onChange }: { p: PackageParam; value: string; onChange: (v: string) => void }) {
  switch (p.kind.type) {
    case "choice":
      return (
        <Select value={value} onChange={(e) => onChange(e.target.value)}>
          {p.kind.options.map((o) => (
            <option key={o}>{o}</option>
          ))}
        </Select>
      );
    case "bool":
      return (
        <label className="flex items-center gap-2 text-sm-dense">
          <input type="checkbox" checked={value === "true"} onChange={(e) => onChange(String(e.target.checked))} />
          {p.must_accept ? "Accept" : "Enabled"}
        </label>
      );
    case "port":
      return <Input type="number" min={1} max={65535} value={value} onChange={(e) => onChange(e.target.value)} required />;
    case "list":
      return <Input value={value} onChange={(e) => onChange(e.target.value)} pattern="[a-z0-9_\-]+(,[a-z0-9_\-]+)*" />;
    default:
      return <Input value={value} onChange={(e) => onChange(e.target.value)} placeholder="auto" pattern="[A-Za-z0-9.:\-]*" />;
  }
}

/** Shown when Docker Engine is about to be installed where the node already has one. */
const DockerFound = () => (
  <p className="flex items-start gap-1.5 text-xs text-warn">
    <TriangleAlert className="mt-px size-3.5 shrink-0" aria-hidden />
    <span>Forge already uses the Docker Engine found on a chosen node, so you do not need to install it. Installing replaces the distribution's Docker packages with Docker CE and can restart the containers there.</span>
  </p>
);

/** Nodes → version → settings → review & install (one job per node). The nodes come first: they decide which versions there are. */
export function InstallWizard({
  pkg,
  catalog,
  open,
  onOpenChange,
  preselect,
}: {
  pkg: CatalogPackage | null;
  catalog: CatalogPackage[];
  open: boolean;
  onOpenChange: (o: boolean) => void;
  preselect?: string;
}) {
  const nodes = (useServers().data ?? []).filter((n) => n.status !== "revoked");
  const clusters = useClusters().data ?? [];
  const installationsQ = useInstallations();
  const installations = useMemo(() => installationsQ.data ?? [], [installationsQ.data]);
  const me = useMe().data;
  const install = useInstallPackage();
  const toast = useToast();
  const [step, setStep] = useState(0);
  const [started, setStarted] = useState<{ nodeId: string; nodeName: string; jobId: string }[]>();
  const [choice, setChoice] = useState<VersionChoice>();
  /** The end-of-life version somebody ticked; another version asks again. */
  const [eolAccepted, setEolAccepted] = useState("");
  const [params, setParams] = useState<Record<string, string>>({});
  const [selected, setSelected] = useState<Set<string>>(new Set());

  useEffect(() => {
    if (!open || !pkg) return;
    setStep(0);
    setStarted(undefined);
    setChoice(undefined);
    setEolAccepted("");
    setParams(Object.fromEntries(pkg.params.map((p) => [p.key, p.default])));
    setSelected(new Set(preselect ? [preselect] : []));
  }, [open, pkg, preselect]);

  const nameOf = (id: string) => catalog.find((c) => c.id === id)?.name ?? id;
  const rows = useMemo(
    () =>
      nodes.map((n) => {
        const mine = installations.filter((i) => i.server_id === n.id);
        // Docker may be there without the App Store: the node reports it.
        const found = nodeFacts(n).docker_version;
        const missing = (pkg?.requires ?? []).filter((r) => !(r === "docker" && found) && !mine.some((i) => i.package === r && i.status === "installed"));
        const existing = mine.filter((i) => i.package === pkg?.id);
        const osOk = pkg?.os.includes(n.os) ?? false;
        const foundDocker = pkg?.id === "docker" && !mine.some((i) => i.package === "docker" && i.status === "installed") ? found : undefined;
        return { n, missing, existing, foundDocker, osOk, ok: osOk && missing.length === 0 };
      }),
    [nodes, installations, pkg],
  );
  const chosen = rows.filter((r) => selected.has(r.n.id));
  const chosenIds = chosen.map((r) => r.n.id);
  const fit = useVersionFit(pkg, chosenIds, choice, installations, open && step > 0 && !started);

  if (!pkg) return null;
  const mustAccept = pkg.params.filter((p) => p.must_accept);
  const configOk = mustAccept.every((p) => params[p.key] === "true");
  const hostOf = (id: string) => {
    const n = nodes.find((x) => x.id === id);
    return n ? nodeName(n) : shortId(id);
  };
  const version = choice ? choiceValue(choice) : "";
  const versionBlock = !choice
    ? "Choose a version"
    : !fit.ready
      ? "Checking which nodes offer this version"
      : fit.problems.length
        ? `${choiceText(choice)} cannot be installed on ${fit.problems.map((p) => hostOf(p.server_id)).join(", ")}`
        : fit.endOfLife && eolAccepted !== version
          ? "Confirm the end-of-life version"
          : undefined;
  /** Why each step cannot be left yet. */
  const blocks = [chosen.length ? undefined : "Choose at least one node", versionBlock, configOk ? undefined : "Fill in the required settings"];
  const blocked = step < 3 ? blocks[step] : blocks.find(Boolean);
  const toggle = (id: string) =>
    setSelected((s) => {
      const next = new Set(s);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const submit = () =>
    choice &&
    install.mutate(
      { package: pkg.id, version, params, server_ids: chosen.map((r) => r.n.id) },
      {
        onSuccess: (res) => {
          toast(`Installing ${pkg.name} (${choiceText(choice)}) on ${res.length} node${res.length === 1 ? "" : "s"}`);
          // Stay open and follow the install, one tab per node.
          setStarted(
            res.map((r) => ({ nodeId: r.server_id, nodeName: hostOf(r.server_id), jobId: r.job.id })),
          );
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  return (
    <Modal open={open} onOpenChange={onOpenChange} title={`Install ${pkg.name}`} description={pkg.summary} wide>
      <ol className="mb-5 flex flex-wrap items-center gap-2 text-xs">
        {STEPS.map((s, i) => (
          <li key={s} aria-current={i === step ? "step" : undefined} className="flex items-center gap-2">
            <span
              className={`grid size-6 place-items-center rounded-full border text-2xs font-semibold ${
                i < step ? "border-ok bg-ok-soft text-ok" : i === step ? "border-accent bg-accent-soft text-accent" : "border-line text-faint"
              }`}
            >
              {i < step ? <Check className="size-3.5" /> : i + 1}
            </span>
            <span className={i === step ? "font-medium" : "text-muted"}>{s}</span>
            {i < STEPS.length - 1 && <span className="mx-1 hidden h-px w-8 bg-line sm:block" />}
          </li>
        ))}
      </ol>

      {started ? (
        <div className="space-y-4">
          <p className="text-sm-dense text-muted">
            Installing {pkg.name} ({choice ? choiceText(choice) : "—"}). Each node has its own tab with the job's steps and the recipe output as it runs. You can close this window; the installs continue, and the output stays in Jobs.
          </p>
          <NodeJobTabs jobs={started} />
          <div className="flex justify-end">
            <Button variant="primary" onClick={() => onOpenChange(false)}>
              Close
            </Button>
          </div>
        </div>
      ) : (
      <>
      {step === 1 && (
        <VersionStep
          pkg={pkg}
          nodes={chosenIds}
          nodeName={hostOf}
          installations={installations}
          choice={choice}
          onChange={setChoice}
          fit={fit}
          eolAccepted={!!version && eolAccepted === version}
          onAcceptEol={(on) => setEolAccepted(on ? version : "")}
        />
      )}

      {step === 2 && (
        <div className="space-y-4">
          {pkg.params.map((p) => (
            <Field key={p.key} label={p.label} hint={p.help || undefined}>
              <ParamInput p={p} value={params[p.key] ?? ""} onChange={(v) => setParams((m) => ({ ...m, [p.key]: v }))} />
            </Field>
          ))}
          <div className="rounded-lg border border-line bg-panel-2/50 p-3 text-xs text-muted">
            <p>{pkg.notes}</p>
            <p className="mt-1.5">
              Files: <Mono>/opt/forge/pkgs/{pkg.id}/</Mono> · data: <Mono>/var/lib/forge/pkgs/{pkg.id}/</Mono> · variables:{" "}
              <Mono>/etc/forge/pkgs/{pkg.id}.env</Mono>
            </p>
            {pkg.requires.length > 0 && <p className="mt-1.5">Requires on the same node: {pkg.requires.map(nameOf).join(", ")}.</p>}
          </div>
        </div>
      )}

      {step === 0 && (
        <div className="space-y-2">
          <p className="text-sm-dense text-muted">Pick every node that should run {pkg.name}. Each node gets its own durable job.</p>
          <ul className="max-h-[50vh] divide-y divide-line overflow-y-auto rounded-lg border border-line">
            {rows.map(({ n, missing, existing, foundDocker, osOk, ok }) => (
              <li key={n.id}>
                <label className={`flex items-center gap-3 px-3 py-2.5 ${ok ? "cursor-pointer hover:bg-panel-2" : "opacity-60"}`}>
                  <input type="checkbox" disabled={!ok} checked={selected.has(n.id)} onChange={() => toggle(n.id)} />
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-medium">{n.hostname}</span>
                      <Badge tone={n.role === "control" ? "accent" : "muted"}>{n.role}</Badge>
                      {n.cluster_id && <Badge tone="accent">{clusters.find((c) => c.id === n.cluster_id)?.name}</Badge>}
                      {existing.map((i) => (
                        <Badge key={i.id} tone={i.status === "failed" ? "bad" : "ok"}>
                          {versionLabel(i)} {i.status}
                        </Badge>
                      ))}
                      {foundDocker && <Badge tone="ok">Docker {foundDocker} found</Badge>}
                    </div>
                    <div className="text-xs text-muted">
                      {n.os}/{n.arch}
                      {!osOk && " · OS not supported"}
                      {missing.length > 0 && (
                        <span className="text-warn">
                          {" "}
                          · needs {missing.map(nameOf).join(", ")} first
                        </span>
                      )}
                    </div>
                  </div>
                  <Status value={n.status} />
                </label>
              </li>
            ))}
          </ul>
          {chosen.some((r) => r.foundDocker) && <DockerFound />}
          {rows.some((r) => r.n.status !== "online" && selected.has(r.n.id)) && (
            <p className="flex items-center gap-1.5 text-xs text-warn">
              <TriangleAlert className="size-3.5" /> Offline nodes run the install when their agent reconnects.
            </p>
          )}
        </div>
      )}

      {step === 3 && (
        <div className="space-y-3 text-sm-dense">
          <dl className="grid grid-cols-[minmax(90px,140px)_minmax(0,1fr)] gap-y-1.5 break-words">
            <dt className="text-muted">Package</dt>
            <dd>
              {pkg.name} <Mono>{choice ? choiceText(choice) : "—"}</Mono>
              <span className="text-xs text-muted">{choice?.kind === "exact" ? " · held in place" : " · not held"}</span>
            </dd>
            {pkg.params.map((p) => (
              <div key={p.key} className="contents">
                <dt className="text-muted">{p.label}</dt>
                <dd>
                  <Mono>{params[p.key] || "—"}</Mono>
                </dd>
              </div>
            ))}
            <dt className="text-muted">Nodes</dt>
            <dd>{chosenIds.map(hostOf).join(", ")}</dd>
          </dl>
          {choice && <FitProblems choice={choice} fit={fit} nodeName={hostOf} />}
          {chosen.some((r) => r.foundDocker) && <DockerFound />}
          <p className="rounded-lg border border-line bg-panel-2/50 p-3 text-xs text-muted">
            Runs as root through the node's Forge helper, using a recipe compiled into the agent: Forge sends only the package,
            version and these values. Passwords are generated on the node and never leave it.
            {me && !me.mfa && <strong className="text-warn"> Requires an MFA-verified sign-in.</strong>}
          </p>
        </div>
      )}

      <div className="mt-5 flex justify-between gap-2">
        <Button variant="ghost" onClick={() => (step === 0 ? onOpenChange(false) : setStep(step - 1))}>
          {step === 0 ? "Cancel" : (
            <>
              <ChevronLeft className="size-4" /> Back
            </>
          )}
        </Button>
        {step < 3 ? (
          <Button variant="primary" disabled={!!blocked} title={blocked} onClick={() => setStep(step + 1)}>
            Next <ChevronRight className="size-4" />
          </Button>
        ) : (
          <Button variant="primary" disabled={install.isPending || !!blocked} title={blocked} onClick={submit}>
            {install.isPending ? <Loader2 className="size-4 animate-spin" /> : <Download className="size-4" />} Install on {chosen.length} node{chosen.length === 1 ? "" : "s"}
          </Button>
        )}
      </div>
      </>
      )}
    </Modal>
  );
}
