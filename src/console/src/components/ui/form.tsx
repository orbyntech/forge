import { type ComponentProps, type ReactNode } from "react";

import { SearchSelect } from "../SearchSelect";

export function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <label className="block space-y-1">
      <span className="text-xs font-medium text-muted">{label}</span>
      {children}
      {hint && <span className="block text-xs text-faint">{hint}</span>}
    </label>
  );
}

/** `ctl-full` (forge.css) is the default width; unlike `w-full`, a `w-*` class on the field overrides it. */
const control = "ctl-full rounded-md border border-line bg-panel px-2.5 py-1.5 text-sm-dense transition-[border-color,box-shadow] hover:border-faint/60 placeholder:text-faint disabled:opacity-60";
/** A text field; takes every `<input>` prop, `ref` included. */
export const Input = (p: ComponentProps<"input">) => <input {...p} className={`${control} ${p.className ?? ""}`} />;

/** Whether the browser can mask a plain text field (`.masked` in forge.css). */
const MASKS = typeof CSS !== "undefined" && !!CSS.supports?.("-webkit-text-security", "disc");

/**
 * A field for a secret that is not the user's own password: a variable, a
 * registry token, a node's SSH password. Browsers put the saved Forge login
 * into any password field, whatever `autocomplete` says, and saving the form
 * would store it. So this is a text field with its characters masked.
 */
export const SecretInput = ({ shown = false, className = "", ...p }: Omit<ComponentProps<"input">, "type" | "autoComplete"> & { shown?: boolean }) => (
  <Input
    {...p}
    type={shown || MASKS ? "text" : "password"}
    autoComplete={MASKS ? "off" : "new-password"}
    autoCapitalize="none"
    autoCorrect="off"
    spellCheck={false}
    data-1p-ignore=""
    data-bwignore=""
    data-lpignore="true"
    className={`${shown ? "" : "masked"} ${className}`}
  />
);

/** Searchable, compact dropdown; same props as `<select>`. */
export const Select = SearchSelect;
export const TextArea = (p: React.TextareaHTMLAttributes<HTMLTextAreaElement>) => (
  <textarea {...p} className={`${control} font-mono text-xs ${p.className ?? ""}`} />
);

/** On/off toggle (`role="switch"`), with its label beside it. */
export function Switch({ checked, onChange, label, disabled, title }: { checked: boolean; onChange: (v: boolean) => void; label: ReactNode; disabled?: boolean; title?: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      title={title}
      onClick={() => onChange(!checked)}
      className="inline-flex items-center gap-2 rounded text-sm-dense disabled:cursor-not-allowed disabled:opacity-60"
    >
      <span className={`relative inline-flex h-4 w-7 shrink-0 items-center rounded-full border transition ${checked ? "border-accent bg-accent" : "border-line-strong bg-panel-2"}`}>
        <span className={`size-3 rounded-full bg-panel shadow-sm transition-transform ${checked ? "translate-x-3.5" : "translate-x-0.5"}`} />
      </span>
      <span>{label}</span>
    </button>
  );
}
