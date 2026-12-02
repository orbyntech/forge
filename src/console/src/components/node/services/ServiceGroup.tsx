import { ChevronRight } from "lucide-react";
import type { ReactNode } from "react";

export function GroupHeader({
  open,
  onToggle,
  count,
  level,
  children,
}: {
  open: boolean;
  onToggle: () => void;
  count: number;
  level: 0 | 1;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-expanded={open}
      className={`press flex w-full min-w-0 items-center gap-1.5 text-left focus-visible:outline-2 focus-visible:outline-accent ${level === 0 ? "bg-panel-2/60 px-3 py-1.5 text-[13px] font-medium" : "border-t border-line py-1 pr-3 pl-7 text-xs font-medium"}`}
    >
      <ChevronRight
        className={`size-3.5 shrink-0 text-muted transition-transform duration-[var(--motion-fast)] ${open ? "rotate-90" : ""}`}
        aria-hidden
      />
      <span className="flex min-w-0 items-center gap-1">{children}</span>
      <span className="shrink-0 font-mono text-[11px] font-normal text-faint tabular-nums">
        {count}
      </span>
    </button>
  );
}
