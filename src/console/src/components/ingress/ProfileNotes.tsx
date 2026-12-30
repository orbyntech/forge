import type { EdgeResult, LiveResponse } from "../../api/ingress";
import { Hint } from "../ui/forge";

/** What to know before the next apply: settings of an older version still at work, and what the edges warned about last time. */
export function ProfileNotes({ status, live, nameOf }: { status: Record<string, EdgeResult> | undefined; live: LiveResponse | undefined; nameOf: (id: string) => string }) {
  const outdated = Object.entries(live?.edges ?? {}).flatMap(([id, e]) => (e.state?.outdated ? [nameOf(id)] : []));
  const warned = Object.entries(status ?? {}).filter(([, e]) => e.warnings?.length);

  return (
    <>
      {outdated.length > 0 && (
        <Hint tone="warn">
          On {outdated.join(", ")}, the settings of an older version still act on every site of the node. Apply the profile again to move them into Forge's own endpoints.
        </Hint>
      )}
      {warned.length > 0 && (
        <Hint tone="warn">
          <b className="font-medium">Warnings from the last apply</b>
          <ul className="mt-1 space-y-1">
            {warned.flatMap(([id, e]) =>
              (e.warnings ?? []).map((w) => (
                <li key={`${id}:${w}`} className="[overflow-wrap:anywhere] select-text">
                  <span className="font-medium">{nameOf(id)}</span>: {w}
                </li>
              )),
            )}
          </ul>
        </Hint>
      )}
    </>
  );
}
