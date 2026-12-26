import { Link } from "@tanstack/react-router";
import { CircleArrowUp } from "lucide-react";

import type { UpdateRow } from "../../api/types";
import { pendingUpdates, UPDATE_KIND, updateText } from "../../lib/packageUpdates";
import { Badge } from "../ui";

/** The size of an update as a chip, with what it means in the tooltip. */
export function UpdateKindBadge({ r }: { r: Pick<UpdateRow, "kind"> }) {
  if (!r.kind) return null;
  const k = UPDATE_KIND[r.kind];
  return (
    <span title={k.hint} className="shrink-0 whitespace-nowrap">
      <Badge tone={k.tone}>{k.label}</Badge>
    </span>
  );
}

const box = "inline-flex max-w-full min-w-0 items-center gap-1 rounded border border-line pl-1.5 text-left text-xs whitespace-normal text-muted hover:border-accent/60 hover:text-accent focus-visible:outline-2 focus-visible:outline-accent";

/**
 * "29.10.2 → 29.11.0 Minor" for the updates among `rows`, all of one
 * package; nothing without one, or when it was skipped or put off. Different
 * updates on several nodes are counted, with the size of the largest. Opens
 * the Updates page there, or calls `onOpen`.
 */
export function PackageUpdateBadge({ rows, onOpen }: { rows: readonly UpdateRow[]; onOpen?: (r: UpdateRow) => void }) {
  const list = pendingUpdates(rows);
  const r = list[0];
  if (!r) return null;
  const same = list.every((x) => updateText(x) === updateText(r));
  const label = same ? updateText(r) : `${list.length} updates`;
  const title = list.length === 1 ? `Update available: ${r.installed} → ${r.candidate}` : `Updates available on ${new Set(list.map((x) => x.server_id)).size} nodes`;
  const body = (
    <>
      <CircleArrowUp className="size-3.5 shrink-0" aria-hidden />
      {/* In a narrow panel the new version and its chip go to a second line. */}
      <span className="flex min-w-0 flex-wrap items-center gap-x-1">
        {label.split(/(?=→)/).map((part) => (
          <span key={part} className="min-w-0 font-mono text-2xs tabular-nums [overflow-wrap:anywhere]">
            {part}
          </span>
        ))}
        {same && list.length > 1 && <span className="shrink-0 text-2xs text-faint">×{list.length}</span>}
        <UpdateKindBadge r={r} />
      </span>
    </>
  );
  return onOpen ? (
    <button type="button" className={box} title={title} onClick={() => onOpen(r)}>
      {body}
    </button>
  ) : (
    <Link to="/apps-updates" search={{ q: r.name, node: list.length === 1 ? r.server_id : undefined }} className={box} title={title}>
      {body}
    </Link>
  );
}
