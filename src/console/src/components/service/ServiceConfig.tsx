import { Loader2, RefreshCw, Rocket, TriangleAlert } from "lucide-react";
import { useState, type ReactNode } from "react";

import type { Service, ServiceInput } from "../../api/types";
import { type ExtraSection, ServiceEditor } from "../service-editor/ServiceEditor";
import { allIssues, type serviceFacts } from "../service-editor/sections";
import { UnsavedBar } from "../ui";

/** Why the last save failed: a 409 conflict or a server validation message. */
export interface SaveProblem {
  kind: "conflict" | "invalid";
  message: string;
}

/** The Settings tab's editor: the shared service editor with Save and Save and deploy in the unsaved bar. */
export function ServiceConfig({
  a,
  form,
  dirty,
  onChange,
  onDiscard,
  onSave,
  saving,
  basics,
  facts,
  swarm,
  problem,
  onReload,
  extras,
}: {
  a: Service;
  form: ServiceInput;
  dirty: boolean;
  onChange: (v: ServiceInput) => void;
  onDiscard: () => void;
  onSave: (andDeploy: boolean) => void;
  saving: "save" | "deploy" | null;
  basics: ReactNode;
  facts: ReturnType<typeof serviceFacts>;
  swarm: boolean;
  problem: SaveProblem | null;
  onReload: () => Promise<void>;
  /** Sections after the form's: webhooks, logging, tags, danger zone. */
  extras?: ExtraSection[];
}) {
  const [reloading, setReloading] = useState(false);
  const basicsState = { mode: "edit" as const, environment: a.environment_id, name: a.name };
  const issues = allIssues(form, basicsState);
  const denied = a.can_deploy === false;
  const deployWhy = issues[0] ?? (denied ? "Needs the deploy permission on this environment" : !swarm && a.instances.length === 0 ? "Choose nodes on the Placement tab first" : undefined);
  return (
    <div>
      {problem && (
        <div role="alert" className={`hint mb ${problem.kind === "conflict" ? "warn" : "bad"}`}>
          <TriangleAlert className="i" />
          <div className="grow">
            {problem.kind === "conflict" ? (
              <>
                <b>Someone else changed this service since you opened it.</b> Your edits are kept below and were not saved. Reload to see the latest version (this discards your edits), or copy what you need first.
              </>
            ) : (
              <>
                <b>Not saved:</b> <span className="break-words">{problem.message}</span>
              </>
            )}
          </div>
          {problem.kind === "conflict" && (
            <button
              type="button"
              className="btn sm"
              disabled={reloading}
              onClick={async () => {
                setReloading(true);
                try {
                  await onReload();
                } finally {
                  setReloading(false);
                }
              }}
            >
              {reloading ? <Loader2 className="i animate-spin" /> : <RefreshCw className="i" />} Reload
            </button>
          )}
        </div>
      )}
      <ServiceEditor mode="edit" swarm={swarm} environmentId={a.environment_id} value={form} onChange={onChange} basics={basics} basicsState={basicsState} facts={facts} serviceId={a.id} extras={extras} />
      <UnsavedBar
        dirty={dirty}
        summary={issues[0]}
        saveDisabled={issues.length > 0}
        onDiscard={onDiscard}
        saving={saving !== null}
        onSave={() => onSave(false)}
        extra={
          <span title={deployWhy} className="inline-flex">
            <button type="button" className="btn" disabled={!!deployWhy || saving !== null} onClick={() => onSave(true)}>
              {saving === "deploy" ? <Loader2 className="i animate-spin" /> : <Rocket className="i" />} Save and deploy
            </button>
          </span>
        }
      />
    </div>
  );
}
