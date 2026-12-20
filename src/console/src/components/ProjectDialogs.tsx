/**
 * Project forms. A **Project** is a product such as "shop"; it has
 * environments (test, staging, prod…) and the services in them. The drawer
 * is rendered only while open, so its initial state is the reset.
 */
import { Check, Loader2 } from "lucide-react";
import { useState, type CSSProperties } from "react";

import { ApiError } from "../api/client";
import { useDeleteProject, useSaveProject } from "../api/hooks";
import type { ProjectBase, Project } from "../api/types";
import { PROJECT_COLORS } from "../api/workloads";
import { errorText, useToast } from "../app/toast";
import { Button, Confirm, Drawer } from "./ui";

export const conflict = (e: unknown) => e instanceof ApiError && e.status === 409;

/** Server rule: 1-63 lower-case letters, digits and dashes. */
export const PROJECT_NAME = /^[a-z0-9-]{1,63}$/;

export function InlineError({ text }: { text: string }) {
  if (!text) return null;
  return (
    <p role="alert" className="rounded-md bg-bad-soft px-2.5 py-1.5 text-xs text-bad">
      {text}
    </p>
  );
}

/** The fixed colour palette as swatches (radio group). */
export function ColorPicker({ value, onChange }: { value: string | null; onChange: (c: string | null) => void }) {
  return (
    <div role="radiogroup" aria-label="Colour" className="row wrap" style={{ gap: 6 }}>
      {PROJECT_COLORS.map((c) => (
        <button
          key={c.id}
          type="button"
          role="radio"
          aria-checked={value === c.id}
          aria-label={c.label}
          title={c.label}
          onClick={() => onChange(value === c.id ? null : c.id)}
          className="tile"
          style={{ "--c": c.token, width: 28, height: 28, borderRadius: 8, outline: value === c.id ? `2px solid ${c.token}` : undefined, outlineOffset: 2 } as CSSProperties}
        >
          {value === c.id && <Check className="i" />}
        </button>
      ))}
    </div>
  );
}

type Editable = Pick<ProjectBase, "id" | "name" | "description" | "owner" | "color">;

/** Name, owner, colour and description; shared by the drawer and the inline "New project" in the environment form. */
export function ProjectForm({ initial, onDone, onCancel, submitLabel }: { initial?: Editable; onDone: (g: ProjectBase) => void; onCancel?: () => void; submitLabel?: string }) {
  const save = useSaveProject();
  const [form, setForm] = useState({ name: initial?.name ?? "", description: initial?.description ?? "", owner: initial?.owner ?? "", color: initial?.color ?? null, err: "" });
  const set = (patch: Partial<typeof form>) => setForm((f) => ({ ...f, err: "", ...patch }));
  const nameOk = PROJECT_NAME.test(form.name.trim());
  return (
    <form
      onSubmit={(ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        if (!nameOk) return set({ err: "Use 1-63 lower-case letters, digits and dashes." });
        const body = { id: initial?.id, name: form.name.trim(), description: form.description.trim(), owner: form.owner.trim() || null, color: form.color };
        save.mutate(body, {
          onSuccess: (g) => onDone(g && typeof g === "object" ? g : { workspace_id: "", created_at: 0, ...body, id: initial?.id ?? "" }),
          onError: (e) => setForm((f) => ({ ...f, err: conflict(e) ? "A project with this name already exists." : errorText(e) })),
        });
      }}
    >
      <div className="field">
        <label htmlFor="pf-name">Name</label>
        <input
          id="pf-name"
          className="input mono"
          required
          autoFocus
          maxLength={63}
          aria-invalid={!!form.name && !nameOk}
          value={form.name}
          onChange={(e) => set({ name: e.target.value.toLowerCase() })}
          placeholder="shop"
          spellCheck={false}
        />
        <span className="help">{form.name && !nameOk ? <span className="text-bad">Lower-case letters, digits and dashes, up to 63 characters.</span> : "The product, e.g. shop or billing. Unique in the workspace."}</span>
      </div>
      <div className="field">
        <label htmlFor="pf-owner">Owner</label>
        <input id="pf-owner" className="input" maxLength={100} value={form.owner} onChange={(e) => set({ owner: e.target.value })} placeholder="Team commerce" />
        <span className="help">Optional: the team or person to ask about it.</span>
      </div>
      <div className="field">
        <span className="flabel">Colour</span>
        <ColorPicker value={form.color} onChange={(color) => set({ color })} />
        <span className="help">Tints the project tile; without one, a colour is picked from the name.</span>
      </div>
      <div className="field">
        <label htmlFor="pf-desc">Description</label>
        <textarea id="pf-desc" className="input" rows={2} maxLength={500} value={form.description} onChange={(e) => set({ description: e.target.value })} placeholder="Customer-facing web shop." />
      </div>
      <InlineError text={form.err} />
      <div className="mt-3 flex justify-end gap-2">
        {onCancel && (
          <Button type="button" onClick={onCancel}>
            Cancel
          </Button>
        )}
        <Button type="submit" variant="primary" disabled={save.isPending || !nameOk}>
          {save.isPending && <Loader2 className="size-4 animate-spin" />}
          {submitLabel ?? (initial?.id ? "Save" : "Create")}
        </Button>
      </div>
    </form>
  );
}

/** New project, or edit an existing one (`project` set), in the right drawer. Render it only while open. */
export function ProjectDrawer({ onClose, project, onCreated }: { onClose: () => void; project?: Editable; onCreated?: (g: ProjectBase) => void }) {
  const toast = useToast();
  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} title={project ? `Edit ${project.name}` : "New project"} sub={project ? undefined : "A product such as shop or billing; add environments, then services."}>
      <ProjectForm
        initial={project}
        onCancel={onClose}
        onDone={(g) => {
          toast(project ? `Project ${g.name} saved` : `Project ${g.name} created`);
          onClose();
          onCreated?.(g);
        }}
      />
    </Drawer>
  );
}

/** Delete a project; refused (409) while it still has environments, which the dialog explains up front. Render it only while open. */
export function DeleteProjectConfirm({ project, onClose, onDeleted }: { project: Project; onClose: () => void; onDeleted?: () => void }) {
  const del = useDeleteProject();
  const toast = useToast();
  const [err, setErr] = useState("");
  const envs = project.environments;
  return (
    <Confirm
      open
      onOpenChange={(o) => !o && onClose()}
      title={`Delete project “${project.name}”?`}
      confirmLabel="Delete"
      busy={del.isPending}
      disabled={envs.length > 0}
      onConfirm={() =>
        del.mutate(project.id, {
          onSuccess: () => {
            toast(`Project “${project.name}” deleted`);
            onClose();
            onDeleted?.();
          },
          onError: (e) => setErr(conflict(e) ? "It still has environments. Delete or move them first." : errorText(e)),
        })
      }
      body={
        <div className="space-y-2 text-sm-dense">
          {envs.length > 0 ? (
            <p>
              It still has {envs.length} environment{envs.length === 1 ? "" : "s"} ({envs.map((e) => e.name).join(", ")}). Delete or move them first; a project can only be deleted when it is empty.
            </p>
          ) : (
            <p>Removes the project. It has no environments, so no service is affected. Role bindings scoped to it stop applying.</p>
          )}
          <InlineError text={err} />
        </div>
      }
    />
  );
}
