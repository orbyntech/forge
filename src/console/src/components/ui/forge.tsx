// Redesign primitives (design/plans/mockups/_components.md). They render the
// mockup class names styled in src/styles/forge.css.
import * as Popover from "@radix-ui/react-popover";
import { Info } from "lucide-react";
import { type CSSProperties, type ReactNode } from "react";

import { stateLabel } from "../../lib/format";

/** Status tone of a value, as in the mockups (`badge b-ok` etc.). */
export type FTone = "ok" | "warn" | "bad" | "acc" | "vio" | "teal" | "ind" | "or" | "";

const TONE: Record<string, FTone> = {
  running: "ok", online: "ok", healthy: "ok", success: "ok", succeeded: "ok", valid: "ok", allowed: "ok", ok: "ok", resolved: "ok", active: "ok", reachable: "ok", up: "ok", passing: "ok", ready: "ok", enabled: "ok", issued: "ok", completed: "ok",
  degraded: "warn", warning: "warn", warn: "warn", queued: "warn", pending: "warn", acknowledged: "warn", starting: "warn", rolled_back: "warn", awaiting_approval: "warn", mismatch: "warn", invited: "warn", partial: "warn", stopped: "warn", paused: "warn", draining: "warn", expiring: "warn", "deploy failed": "warn",
  failed: "bad", offline: "bad", unhealthy: "bad", critical: "bad", denied: "bad", expired: "bad", open: "bad", firing: "bad", blocked: "bad", unreachable: "bad", error: "bad", revoked: "bad", exited: "bad", dead: "bad", cancelled: "bad",
  deploying: "acc", info: "acc", updating: "acc",
};

/** The tone for a status word (`running` → ok, `failed` → bad); unknown words are neutral. */
export const toneOf = (status: string | null | undefined): FTone => TONE[String(status ?? "").toLowerCase()] ?? "";

/** A status pill with a dot: `<StatusBadge status="running" />`. */
export function StatusBadge({ status, label, tone }: { status: string | null | undefined; label?: ReactNode; tone?: FTone }) {
  const t = tone ?? toneOf(status);
  const s = String(status ?? "unknown");
  return (
    <span className={`badge ${t ? `b-${t}` : ""} ${s === "deploying" || s === "updating" ? "pulse" : ""}`}>
      <span className="d" />
      {label ?? stateLabel(s)}
    </span>
  );
}

/** A plain pill (`badge b-<tone>`). */
export function Pill({ tone = "", children, title, className = "" }: { tone?: FTone | "line"; children: ReactNode; title?: string; className?: string }) {
  return (
    <span className={`badge ${tone ? `b-${tone}` : ""} ${className}`} title={title}>
      {children}
    </span>
  );
}

/** Page heading (redesign `.phead`): title, a one-line description, an optional guide and actions. */
export function PageHead({ title, sub, info, actions, children }: { title: ReactNode; sub?: ReactNode; info?: ReactNode; actions?: ReactNode; children?: ReactNode }) {
  return (
    <div className="phead">
      <div className="ph-t">
        <h1>
          {title}
          {info && <InfoTip title={typeof title === "string" ? title : "About this page"}>{info}</InfoTip>}
        </h1>
        {sub && <p>{sub}</p>}
        {children}
      </div>
      {actions && <div className="acts">{actions}</div>}
    </div>
  );
}

/** A card (`.card`) with an optional header row (title, a one-line `sub`, aside) and a padded or flush body. */
export function Card({
  title,
  sub,
  icon,
  aside,
  children,
  flush,
  className = "",
  style,
}: {
  title?: ReactNode;
  /** A short muted line under the title. */
  sub?: ReactNode;
  icon?: ReactNode;
  aside?: ReactNode;
  children?: ReactNode;
  /** Body without padding (tables, lists). */
  flush?: boolean;
  className?: string;
  style?: CSSProperties;
}) {
  return (
    <section className={`card ${className}`} style={style}>
      {(title || aside) && (
        <div className="hd">
          {icon}
          {sub ? (
            <div className="grow" style={{ flexBasis: 200 }}>
              {typeof title === "string" ? <h2>{title}</h2> : title}
              <div className="xs muted">{sub}</div>
            </div>
          ) : typeof title === "string" ? (
            <h2>{title}</h2>
          ) : (
            title
          )}
          {aside && <div className="r">{aside}</div>}
        </div>
      )}
      {children !== undefined && <div className={flush ? "bd0" : "bd"}>{children}</div>}
    </section>
  );
}

/** A KPI tile (`.card.kpi`): label, value, a sub line and an optional visual on the right. */
export function Kpi({ label, value, sub, icon, art, tone, onClick }: { label: ReactNode; value: ReactNode; sub?: ReactNode; icon?: ReactNode; art?: ReactNode; tone?: "warn" | "bad"; onClick?: () => void }) {
  const body = (
    <>
      <div className="k-txt grow">
        <div className="l">
          {icon && <span className="k-ic">{icon}</span>}
          {label}
        </div>
        <div className="v">{value}</div>
        {sub && <div className="s">{sub}</div>}
      </div>
      {art && <div className="k-art">{art}</div>}
    </>
  );
  const cls = `card kpi ${tone ? `k-${tone}` : ""} ${onClick ? "click" : ""}`;
  return onClick ? (
    <button type="button" className={`${cls} text-left`} onClick={onClick}>
      {body}
    </button>
  ) : (
    <div className={cls}>{body}</div>
  );
}

/** A tinted note (`.hint`), info by default. */
export function Hint({ tone, icon, children }: { tone?: "warn" | "bad"; icon?: ReactNode; children: ReactNode }) {
  return (
    <div className={`hint ${tone ?? ""}`}>
      {icon ?? <Info className="i" />}
      <div className="grow">{children}</div>
    </div>
  );
}

/** A popover in the redesign style (`.pop`), anchored to its trigger. Never taller than the room beside the trigger; `.pop-b` scrolls. */
export function Pop({
  trigger,
  children,
  width = 260,
  align = "start",
  className = "",
  open,
  onOpenChange,
}: {
  trigger: ReactNode;
  children: ReactNode;
  width?: number;
  align?: "start" | "center" | "end";
  className?: string;
  open?: boolean;
  onOpenChange?: (o: boolean) => void;
}) {
  return (
    <Popover.Root open={open} onOpenChange={onOpenChange}>
      <Popover.Trigger asChild>{trigger}</Popover.Trigger>
      <Popover.Portal>
        <Popover.Content align={align} sideOffset={6} collisionPadding={8} className={`pop ${className}`} style={{ position: "relative", width: `min(${width}px, calc(100vw - 16px))`, maxHeight: "min(70vh, var(--radix-popover-content-available-height))" }}>
          {children}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** The (i) guide next to a title: a short explanation in a popover. */
export function InfoTip({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Pop
      width={300}
      className="pop-tip"
      trigger={
        <button type="button" className="info" aria-label={`About: ${title}`}>
          <Info className="i" />
        </button>
      }
    >
      <div className="pop-h">
        <Info className="i" />
        <b>{title}</b>
      </div>
      <div className="pop-b tip">{children}</div>
    </Pop>
  );
}

/** One tab of `TabBar`. */
export interface TabDef<T extends string> {
  id: T;
  label: ReactNode;
  icon?: ReactNode;
  count?: number;
}

/** Underlined tabs (`.tabs`). The page owns the selected id (usually in the URL). */
export function TabBar<T extends string>({ tabs, value, onChange, label = "Sections" }: { tabs: readonly TabDef<T>[]; value: T; onChange: (id: T) => void; label?: string }) {
  return (
    <div className="tabs" role="tablist" aria-label={label}>
      {tabs.map((t) => (
        <button key={t.id} type="button" role="tab" aria-selected={t.id === value} className={t.id === value ? "on" : ""} onClick={() => onChange(t.id)}>
          {t.icon}
          {t.label}
          {t.count !== undefined && <span className="tc">{t.count}</span>}
        </button>
      ))}
    </div>
  );
}

/** A bare-bones empty state in the redesign style (`.empty`). */
export function FEmpty({ icon, title, children, action }: { icon?: ReactNode; title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="empty">
      {icon && <div className="tile">{icon}</div>}
      <b>{title}</b>
      {children && <div className="sm">{children}</div>}
      {action && <div className="mt">{action}</div>}
    </div>
  );
}
