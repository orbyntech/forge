import { ScrollText } from "lucide-react";

import { useEvents } from "../../app/events";

/** Opens the live events panel, with a badge for unread failures and warnings: text in the status bar, an icon in the phone header. */
export function EventsButton({ icon }: { icon?: boolean }) {
  const { open, setOpen, unread } = useEvents();
  const what = unread.failed ? "failures and warnings" : "warnings";
  const label = unread.count ? `Events, ${unread.count} unread (${what})` : "Events";
  const badge = unread.count > 0 && (
    <span aria-hidden className={`grid h-4 min-w-4 place-items-center rounded-full px-1 font-mono text-[10px] font-semibold tabular-nums ${unread.failed ? "bg-bad text-panel" : "bg-warn text-panel"} ${icon ? "absolute -top-1.5 -right-1.5" : ""}`}>
      {unread.count > 99 ? "99+" : unread.count}
    </span>
  );
  return (
    <button
      type="button"
      className={icon ? "iconbtn only-phone" : "flex items-center gap-1.5 hover:text-fg"}
      onClick={() => setOpen(!open)}
      aria-expanded={open}
      aria-label={label}
      title={label}
    >
      <ScrollText className={icon ? "i" : "size-3.5"} aria-hidden />
      {!icon && "Events"}
      {badge}
    </button>
  );
}
