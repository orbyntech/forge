import * as RadixTooltip from "@radix-ui/react-tooltip";
import { type ReactNode } from "react";

import { stateLabel } from "../../lib/format";

const tone: Record<string, Tone> = {
  online: "ok",
  succeeded: "ok",
  paused: "warn",
  awaiting_approval: "warn",
  aborted: "muted",
  rolled_back: "warn",
  ready: "ok",
  started: "accent",
  executed: "ok",
  approved: "accent",
  expired: "muted",
  success: "ok",
  enabled: "ok",
  running: "accent",
  queued: "muted",
  pending: "muted",
  installed: "muted",
  disabled: "muted",
  cancelled: "muted",
  offline: "warn",
  failed: "bad",
  denied: "bad",
  failure: "bad",
  revoked: "bad",
  quarantined: "bad",
  retrying: "warn",
  connected: "ok",
  stopped: "muted",
  unknown: "muted",
  error: "bad",
  missing: "warn",
  installing: "accent",
  starting: "accent",
  stopping: "accent",
  restarting: "accent",
  checking: "accent",
  adopting: "accent",
  removing: "warn",
  degraded: "warn",
  removed: "muted",
  drifted: "warn",
  stranded: "bad",
};

/** Colour of a `Badge` or `Tag`. */
export type Tone = "ok" | "accent" | "muted" | "warn" | "bad";

const toneClass: Record<Tone, string> = {
  ok: "bg-ok-soft text-ok",
  accent: "bg-accent-soft text-accent",
  muted: "bg-panel-2 text-muted",
  warn: "bg-warn-soft text-warn",
  bad: "bg-bad-soft text-bad",
};

export function Status({ value }: { value: string }) {
  const t = tone[value] ?? "muted";
  return (
    <span className={`inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 text-xs font-medium ${toneClass[t]}`}>
      <span aria-hidden className={`size-1.5 rounded-full bg-current ${value === "running" ? "animate-pulse" : ""}`} />
      {stateLabel(value)}
    </span>
  );
}

export function Badge({ children, tone: t = "muted" }: { children: ReactNode; tone?: Tone }) {
  return <span className={`inline-flex items-center rounded px-1.5 py-0.5 text-xs font-medium ${toneClass[t]}`}>{children}</span>;
}

/** Small "label value" tag (e.g. `deploy · deployed`); the value carries the tone. */
export function Tag({ label, children, tone: t = "muted", title }: { label: string; children: ReactNode; tone?: Tone; title?: string }) {
  return (
    <span title={title} className="inline-flex max-w-full min-w-0 items-stretch overflow-hidden rounded border border-line text-2xs leading-4 whitespace-nowrap">
      <span className="bg-panel-2 px-1 text-faint">{label}</span>
      <span className={`min-w-0 truncate px-1.5 font-medium ${toneClass[t]}`}>{children}</span>
    </span>
  );
}

/** Styled hover/focus card (Radix Tooltip; its content stays hoverable, so it may hold links). Keeps to the viewport. */
export function Tip({ content, children, side = "top" }: { content: ReactNode; children: ReactNode; side?: "top" | "bottom" | "left" | "right" }) {
  return (
    <RadixTooltip.Provider delayDuration={250}>
      <RadixTooltip.Root>
        <RadixTooltip.Trigger asChild>{children}</RadixTooltip.Trigger>
        <RadixTooltip.Portal>
          <RadixTooltip.Content side={side} sideOffset={6} collisionPadding={8} className="z-50 max-w-[min(360px,calc(100vw-16px))] rounded-md border border-line-strong bg-panel p-2.5 text-xs text-fg shadow-lg">
            {content}
          </RadixTooltip.Content>
        </RadixTooltip.Portal>
      </RadixTooltip.Root>
    </RadixTooltip.Provider>
  );
}

export function Mono({ children }: { children: ReactNode }) {
  return <span className="font-mono text-xs">{children}</span>;
}
