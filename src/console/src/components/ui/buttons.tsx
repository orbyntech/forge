import { Check, Copy } from "lucide-react";
import { useState, type ButtonHTMLAttributes } from "react";

import { COPY_BLOCKED, copyText } from "../../lib/clipboard";
import { useToast } from "../../app/toast";

type Variant = "default" | "primary" | "danger" | "ghost";

/** A button; `type` defaults to `"button"`, so a form's submit button says `type="submit"`. */
export function Button({
  variant = "default",
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant }) {
  const styles: Record<Variant, string> = {
    default: "border border-line bg-panel hover:border-accent/60 hover:text-accent",
    primary: "btn-primary border border-transparent text-white shadow-sm enabled:hover:brightness-110 enabled:active:brightness-95",
    danger: "border border-bad/40 bg-bad-soft text-bad hover:border-bad",
    ghost: "border border-transparent text-muted hover:bg-panel-2 hover:text-fg",
  };
  return (
    <button
      type="button"
      className={`press inline-flex items-center justify-center gap-1.5 rounded-md px-3 py-1.5 text-sm-dense font-medium focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent disabled:cursor-not-allowed disabled:opacity-50 ${styles[variant]} ${className}`}
      {...props}
    />
  );
}

/** An icon-only button labelled by `label`; `type` defaults to `"button"`. */
export function IconButton({ label, className = "", ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`press grid size-8 place-items-center rounded-md text-muted hover:bg-panel-2 focus-visible:outline-2 focus-visible:outline-accent hover:text-fg ${className}`}
      {...props}
    />
  );
}

/** Copies `text` and flashes a check; a blocked copy shows an error toast. */
export function useCopy(text: string) {
  const [done, setDone] = useState(false);
  const toast = useToast();
  const copy = () => {
    void copyText(text).then((ok) => {
      if (!ok) {
        toast(COPY_BLOCKED, "error");
        return;
      }
      setDone(true);
      setTimeout(() => setDone(false), 1500);
    });
  };
  return { done, copy };
}

export function CopyButton({ text, label = "Copy" }: { text: string; label?: string }) {
  const { done, copy } = useCopy(text);
  return (
    <Button type="button" onClick={copy}>
      {done ? <Check className="size-4 text-ok" /> : <Copy className="size-4" />}
      {done ? "Copied" : label}
    </Button>
  );
}

/** Small inline copy icon for ids, hosts and commands next to their text. */
export function CopyIcon({ text, label = "Copy", className = "" }: { text: string; label?: string; className?: string }) {
  const { done, copy } = useCopy(text);
  return (
    <button
      type="button"
      aria-label={label}
      title={done ? "Copied" : label}
      onClick={(e) => {
        e.stopPropagation();
        copy();
      }}
      className={`inline-grid size-6 shrink-0 place-items-center rounded text-faint transition hover:bg-panel-2 hover:text-fg ${className}`}
    >
      {done ? <Check className="size-3.5 text-ok" /> : <Copy className="size-3.5" />}
    </button>
  );
}

/**
 * Click-to-copy value for hosts, ports, user names, one-time passwords,
 * fingerprints, endpoints and commands. The value itself is the button (hover
 * highlight, "Click to copy") with a copy icon at its end; Enter and Space copy
 * too. Long values truncate with the full value in the tooltip. Renders `—`
 * when there is nothing to copy.
 */
export function CopyValue({ text, label, className = "" }: { text: string; label?: string; className?: string }) {
  const { done, copy } = useCopy(text);
  if (!text) return <span className="font-mono text-xs text-faint">—</span>;
  return (
    <button
      type="button"
      aria-label={label ? `Copy ${label.toLowerCase()}` : "Copy"}
      title={done ? "Copied" : `${text}\nClick to copy`}
      onClick={(e) => {
        e.stopPropagation();
        copy();
      }}
      className={`group -mx-1 inline-flex max-w-full min-w-0 cursor-pointer items-center gap-1.5 rounded px-1 text-left font-mono text-xs transition hover:bg-accent-soft focus-visible:outline-2 focus-visible:outline-accent ${className}`}
    >
      <span className="min-w-0 truncate select-all">{text}</span>
      {done ? <Check className="size-3.5 shrink-0 text-ok" aria-hidden /> : <Copy className="size-3.5 shrink-0 text-faint group-hover:text-fg" aria-hidden />}
      <span className="sr-only" aria-live="polite">
        {done ? "Copied" : ""}
      </span>
    </button>
  );
}
