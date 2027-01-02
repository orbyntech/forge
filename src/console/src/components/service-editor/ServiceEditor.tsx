import type { LucideIcon } from "lucide-react";
import { type ReactNode, useState } from "react";

import { useCatalog } from "../../api/hooks";
import type { EditableRuntime, ServiceInput } from "../../api/types";
import { Confirm } from "../ui";
import { AdvancedSection, YamlToggle } from "./AdvancedSection";
import { EnvSection } from "./EnvSection";
import { FilesSection } from "./FilesSection";
import { HealthSection } from "./HealthSection";
import { ImageSection } from "./ImageSection";
import { PrivilegedHint, SectionCard } from "./parts";
import { NetworkSection } from "./NetworkSection";
import { ResourcesSection } from "./ResourcesSection";
import { RunSection } from "./RunSection";
import { RuntimeSection } from "./RuntimeSection";
import { type RailGroup, SectionRail } from "./SectionRail";
import { SecuritySection } from "./SecuritySection";
import { CLEARED_ON_SWITCH, KINDS, privilegedOf, type BasicsState, type SectionId, sectionDomId, sectionIssues, sectionsFor, switchKind } from "./sections";
import { StartSection } from "./StartSection";
import { StorageSection } from "./StorageSection";
import { SwarmSection } from "./SwarmSection";
import { LogFilesField } from "./LogFilesField";
import { VolumesSection } from "./VolumesSection";

/** A section beside the form's own (webhooks, tags, danger zone …): a rail entry and a card, no status. */
export interface ExtraSection {
  id: string;
  label: string;
  icon: LucideIcon;
  hint: string;
  node: ReactNode;
}

const extraDomId = (id: string) => `service-extra-${id}`;

export interface ServiceEditorProps {
  value: ServiceInput;
  onChange: (v: ServiceInput) => void;
  /** On edit, changing the kind asks first. */
  mode: "create" | "edit";
  /** Body of the Basics card (create or edit variant) and the state its status comes from. */
  basics: ReactNode;
  basicsState: BasicsState;
  /** Paths and names on the node, for hints. */
  facts: { home: string; envFile: string; unit: string; user: string };
  /** Set on edit: links to the service's other tabs. */
  serviceId?: string;
  /** The environment's cluster runs Docker Swarm: containers only, with the Swarm section. */
  swarm?: boolean;
  /** The service's environment; its cluster's secrets and configs, and the registry logins the image versions are read with. */
  environmentId?: string;
  /** Sections after the form's, in the rail and the page. They are not part of the form. */
  extras?: ExtraSection[];
}

/**
 * The service editor: two kind cards on top, then the section rail beside
 * wide, always-open section cards. Shared by **New service** and the service's
 * **Configuration** tab; the page owns the form object and the action bar.
 */
export function ServiceEditor({ value, onChange, mode, basics, basicsState, facts, serviceId, swarm = false, environmentId, extras = [] }: ServiceEditorProps) {
  const catalog = useCatalog();
  const packages = catalog.data?.packages ?? [];
  const runtimes = packages.filter((p) => p.category === "runtimes");
  const [ui, setUi] = useState<{ envMode: "grid" | "text"; yaml: boolean; pendingKind: EditableRuntime | null }>({ envMode: "grid", yaml: false, pendingKind: null });
  const set = (p: Partial<ServiceInput>) => onChange({ ...value, ...p });
  const sections = sectionsFor(value);
  const issues = Object.fromEntries(sections.map((s) => [s.id, sectionIssues(s.id, value, basicsState)])) as Record<SectionId, ReturnType<typeof sectionIssues>>;

  const pickKind = (k: EditableRuntime) => {
    if (k === value.runtime || (swarm && k !== "container")) return;
    if (mode === "edit") setUi((u) => ({ ...u, pendingKind: k }));
    else onChange(switchKind(value, k));
  };
  const groups: RailGroup[] = [
    { label: "Definition", note: "Applied by the next deploy", items: sections.map((x) => ({ domId: sectionDomId(x.id), label: x.label, icon: x.icon, status: issues[x.id].status })) },
    ...(extras.length ? [{ label: "Service", note: "Applied at once", items: extras.map((x) => ({ domId: extraDomId(x.id), label: x.label, icon: x.icon })) }] : []),
  ];

  const body = (id: SectionId): { node: ReactNode; actions?: ReactNode } => {
    switch (id) {
      case "basics":
        return { node: basics };
      case "runtime":
        return { node: <RuntimeSection value={value.dependencies} onChange={(dependencies) => set({ dependencies })} runtimes={runtimes} loading={catalog.isLoading} /> };
      case "start":
        return { node: <StartSection value={value} set={set} home={facts.home} /> };
      case "image":
        return { node: <ImageSection value={value} set={set} environmentId={environmentId} /> };
      case "network":
        return { node: <NetworkSection value={value} set={set} /> };
      case "run":
        return { node: <RunSection value={value} set={set} /> };
      case "security":
        return { node: <SecuritySection value={value} set={set} />, actions: privilegedOf(value).length ? <PrivilegedHint /> : undefined };
      case "resources":
        return { node: <ResourcesSection value={value} set={set} /> };
      case "env":
        return { node: <EnvSection value={value} set={set} mode={ui.envMode} onMode={(envMode) => setUi((u) => ({ ...u, envMode }))} packages={packages} serviceId={serviceId} /> };
      case "files":
        return { node: <FilesSection value={value} set={set} /> };
      case "storage":
        return {
          node: (
            <>
              <StorageSection home={facts.home} envFile={facts.envFile} />
              <LogFilesField value={value} set={set} home={facts.home} />
            </>
          ),
        };
      case "volumes":
        return {
          node: (
            <>
              <VolumesSection value={value} set={set} home={facts.home} />
              <LogFilesField value={value} set={set} home={facts.home} />
            </>
          ),
        };
      case "health":
        return { node: <HealthSection value={value} set={set} serviceId={serviceId} /> };
      case "swarm":
        return { node: value.swarm ? <SwarmSection value={value.swarm} serviceName={value.name ?? ""} environmentId={environmentId} onChange={(w) => set({ swarm: w })} /> : null };
      case "advanced":
        return {
          // Keyed on the view so the YAML text starts from the current form each time it opens.
          node: <AdvancedSection key={ui.yaml ? "yaml" : "form"} value={value} set={set} onReplace={onChange} yaml={ui.yaml} facts={{ unit: facts.unit, user: facts.user }} />,
          actions: value.runtime === "container" ? <YamlToggle yaml={ui.yaml} onChange={(yaml) => setUi((u) => ({ ...u, yaml }))} /> : undefined,
        };
    }
  };

  return (
    <div className="space-y-4">
      <div role="radiogroup" aria-label="Kind" className="grid gap-3 sm:grid-cols-2">
        {KINDS.map((k) => {
          const on = value.runtime === k.id;
          const off = swarm && k.id !== "container";
          return (
            <button
              key={k.id}
              type="button"
              role="radio"
              aria-checked={on}
              disabled={off}
              title={off ? "This environment's cluster runs Docker Swarm, which runs containers only" : undefined}
              onClick={() => pickKind(k.id)}
              className={`press flex disabled:cursor-not-allowed disabled:opacity-50 min-w-0 items-start gap-3 rounded-lg border text-left ${mode === "edit" ? "px-3 py-2.5" : "p-4"} focus-visible:outline-2 focus-visible:outline-accent ${on ? "border-accent bg-accent-soft/60" : "border-line bg-panel hover:border-line-strong"}`}
            >
              <span className={`grid ${mode === "edit" ? "size-8" : "size-10"} shrink-0 place-items-center rounded-md ${on ? "bg-accent text-white" : "bg-panel-2 text-muted"}`}>
                <k.icon className="size-5" aria-hidden />
              </span>
              <span className="min-w-0">
                <span className={`block text-sm font-semibold ${on ? "text-accent" : ""}`}>{k.label}</span>
                <span className="block text-xs text-muted">{k.description}</span>
                {(off || mode === "create") && <span className="mt-1 block text-2xs text-faint">{off ? "Not available: the cluster runs Docker Swarm, which runs containers only." : k.needs}</span>}
              </span>
            </button>
          );
        })}
      </div>

      <div className="sedit">
        <SectionRail groups={groups} showDone={mode === "create"} />
        <div className="min-w-0 space-y-4">
          {sections.map((s) => {
            const b = body(s.id);
            return (
              <SectionCard key={s.id} meta={s} domId={sectionDomId(s.id)} status={mode === "create" || issues[s.id].status !== "complete" ? issues[s.id].status : undefined} messages={issues[s.id].messages} actions={b.actions}>
                {b.node}
              </SectionCard>
            );
          })}
          {extras.length > 0 && (
            <div className="sedit-part">
              <b>Service</b>
              <span>These take effect at once, without a deploy.</span>
            </div>
          )}
          {extras.map((x) => (
            <SectionCard key={x.id} meta={x} domId={extraDomId(x.id)}>
              {x.node}
            </SectionCard>
          ))}
        </div>
      </div>

      {ui.pendingKind && (
        <Confirm
          open
          onOpenChange={(o) => !o && setUi((u) => ({ ...u, pendingKind: null }))}
          title={`Change to ${KINDS.find((k) => k.id === ui.pendingKind)?.label ?? ui.pendingKind}?`}
          confirmLabel="Change kind"
          body={
            <div className="space-y-2 text-sm-dense">
              <p>This clears {CLEARED_ON_SWITCH[ui.pendingKind]}. Variables, resources and package variables stay.</p>
              <div className="rounded-md border border-line px-3 py-2 text-xs text-muted">
                <div className="mb-1 font-medium text-fg">What happens</div>
                <ul className="list-disc space-y-0.5 pl-4">
                  <li>Nothing changes on the nodes until you save and deploy.</li>
                  <li>The next deploy sets the service up again as the new kind on every node: expect a short outage.</li>
                  <li>Ingress endpoints keep their port; check that the new kind listens on it.</li>
                </ul>
              </div>
            </div>
          }
          onConfirm={() => {
            const k = ui.pendingKind;
            setUi((u) => ({ ...u, pendingKind: null }));
            if (k) onChange(switchKind(value, k));
          }}
        />
      )}
    </div>
  );
}
