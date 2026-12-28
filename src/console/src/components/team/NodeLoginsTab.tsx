// Team › Node logins (D-333): whether login grants are enforced, the logins
// no grant covered, the grants themselves, and the accounts that need none.
import { useState } from "react";

import { type Named, useLoginGrants, useLoginPolicy } from "../../api/loginGrants";
import { useScopeIndex } from "../access/scopes";
import { ErrorNote, Skeleton } from "../ui";
import { Hint } from "../ui/forge";
import { AddLoginGrantDrawer } from "./AddLoginGrantDrawer";
import { DirectLoginsTable } from "./DirectLoginsTable";
import { type GrantForm, formForFinding } from "./loginGrants";
import { LoginFindings } from "./LoginFindings";
import { LoginGrantsTable } from "./LoginGrantsTable";
import { LoginPolicyStrip } from "./LoginPolicyStrip";

export function NodeLoginsTab() {
  const policy = useLoginPolicy();
  const grants = useLoginGrants();
  const idx = useScopeIndex();
  const [adding, setAdding] = useState<{ form?: GrantForm; person?: Named } | null>(null);

  // Both at once, so that the tables do not move when the second one arrives.
  if (policy.isPending || grants.isPending) return <Skeleton rows={8} />;
  if (grants.data?.available === false) return <Hint>This server has no login grants yet. Update Orbyn Forge to say which accounts people may use on nodes.</Hint>;

  return (
    <div className="col">
      {policy.data ? <LoginPolicyStrip policy={policy.data} /> : <ErrorNote error={policy.error} />}
      {policy.data?.mode === "report" && policy.data.findings.length > 0 && (
        <LoginFindings findings={policy.data.findings} onGrant={(f) => setAdding({ form: formForFinding(f), person: f.user })} />
      )}
      <LoginGrantsTable grants={grants.data?.items ?? []} error={grants.data ? null : grants.error} idx={idx} enforced={policy.data?.mode === "enforce"} onAdd={() => setAdding({})} />
      <DirectLoginsTable />
      {adding && <AddLoginGrantDrawer initial={adding.form} person={adding.person} onClose={() => setAdding(null)} />}
    </div>
  );
}
