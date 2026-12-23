// Who created or ran something, as a name: a person, a service account or
// one of Forge's own tasks. The full principal is in the tooltip.
import { usePrincipals } from "../api/principals";

/** A principal (`user:<id>`, `{ type, id }`, `system:<task>`) as a name; `—` when there is none. */
export function PrincipalName({ value, className }: { value: unknown; className?: string }) {
  const p = usePrincipals()(value);
  return (
    <span className={className} title={p.ref || undefined}>
      {p.name}
    </span>
  );
}
