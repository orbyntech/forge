// Team › Roles: what each built-in role may do (enforced by Cedar on the
// server and the agents), read from the server's access catalog so every
// permission is listed. Custom roles live under Team › Access.
import { Check, ShieldCheck } from "lucide-react";
import { Fragment } from "react";

import { byArea, useAccessCatalog } from "../../api/accessControl";
import { useBindings } from "../../api/hooks";
import { ErrorNote, Skeleton } from "../ui";
import { Card } from "../ui/forge";
import { ROLES } from "./roles";
import { heldBy } from "./rolesModel";

/** The built-in role permission matrix, with how many bindings each role has. */
export function RolesTab() {
  const bindings = useBindings();
  const catalog = useAccessCatalog();
  const actions = catalog.data?.actions ?? [];
  const held = (role: string) => (bindings.data ? bindings.data.filter((b) => b.role === role).length : null);

  return (
    <div className="col">
      <div className="grid g4">
        {ROLES.map((r) => {
          const n = held(r.id);
          return (
            <div key={r.id} className="card bd" style={{ padding: 14 }}>
              <div className="row">
                <b className="grow">{r.label}</b>
                <span className="xs faint mono" title="Role bindings">
                  {n ?? "—"} binding{n === 1 ? "" : "s"}
                </span>
              </div>
              <p className="sm muted" style={{ margin: "4px 0 0" }}>
                {r.help}
              </p>
              <p className="xs faint" style={{ margin: "6px 0 0" }}>
                {catalog.data ? `${heldBy(actions, r.id)} of ${actions.length} permissions` : "—"}
              </p>
            </div>
          );
        })}
      </div>
      <Card title="Role permissions" aside={<span className="sm muted">Enforced by Cedar on the server and agents · <ShieldCheck className="i" style={{ display: "inline" }} /> needs MFA</span>} flush>
        {catalog.isPending ? (
          <div style={{ padding: 14 }}>
            <Skeleton rows={6} />
          </div>
        ) : catalog.isError ? (
          <div style={{ padding: 14 }}>
            <ErrorNote error={catalog.error} />
          </div>
        ) : (
          <div className="tscroll">
            <table className="mx">
              <thead>
                <tr>
                  <th style={{ textAlign: "left" }}>Permission</th>
                  {ROLES.map((r) => (
                    <th key={r.id}>{r.label}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {byArea(actions).map((g) => (
                  <Fragment key={g.area}>
                    <tr>
                      <th className="rh xs faint" colSpan={ROLES.length + 1} style={{ textAlign: "left", textTransform: "uppercase", letterSpacing: ".05em" }}>
                        {g.area}
                      </th>
                    </tr>
                    {g.actions.map((a) => (
                      <tr key={a.action}>
                        <th className="rh" style={{ textAlign: "left" }} title={a.description || undefined}>
                          <span className="row" style={{ gap: 5 }}>
                            {a.label}
                            {a.mfa && <ShieldCheck className="i" aria-label="Needs MFA" style={{ color: "var(--color-accent)" }} />}
                          </span>
                          <span className="mono xs faint">{a.action}</span>
                        </th>
                        {ROLES.map((r) => (
                          <td key={r.id} className={a.roles.includes(r.id) ? "ok" : "na"}>
                            {a.roles.includes(r.id) ? <Check className="i" aria-label="Allowed" /> : "—"}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </Fragment>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>
    </div>
  );
}
