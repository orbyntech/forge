// Whether login grants are enforced (D-333), in one line, with the switch.
import { Loader2, ShieldCheck } from "lucide-react";
import { useState } from "react";

import { type GrantMode, type LoginPolicy, useSetGrantMode } from "../../api/loginGrants";
import { errorText, useToast } from "../../app/toast";
import { Confirm } from "../ui";
import { StatusBadge } from "../ui/forge";
import { kindsOfLogin } from "./loginGrants";

export function LoginPolicyStrip({ policy }: { policy: LoginPolicy }) {
  const save = useSetGrantMode();
  const toast = useToast();
  const [ask, setAsk] = useState<GrantMode | null>(null);
  const { mode, findings } = policy;
  const kinds = kindsOfLogin(findings);
  const people = new Set(findings.map((f) => f.user.id)).size;

  const apply = (to: GrantMode) =>
    save.mutate(to, {
      onSuccess: () => {
        toast(to === "enforce" ? "Login grants are enforced" : "Login grants only report now");
        setAsk(null);
      },
      onError: (e) => toast(errorText(e), "error"),
    });

  return (
    <section className="card" aria-label="Login grants">
      <div className="flex min-h-12 flex-wrap items-center gap-x-3 gap-y-1.5 px-4 py-2">
        <StatusBadge status={mode} tone={mode === "enforce" ? "ok" : mode === "report" ? "warn" : ""} label={mode === "enforce" ? "Enforced" : mode === "report" ? "Report only" : "Unknown"} />
        <span className="min-w-0 flex-1 basis-64 text-sm-dense text-muted">
          {mode === "enforce" && "People can only use the accounts their login grants give them."}
          {mode === "report" && (
            <>
              Everybody connects as before.{" "}
              {findings.length ? (
                <>
                  So far <b className="text-fg">{kinds}</b> had no grant; enforcing refuses those that still have none.
                </>
              ) : (
                "No login without a grant so far."
              )}
            </>
          )}
          {mode === null && "This console does not know the server's mode. Reload the page after an update."}
        </span>
        {mode === "report" && (
          <button type="button" className="btn sm pri" onClick={() => setAsk("enforce")}>
            <ShieldCheck className="i" />
            Enforce
          </button>
        )}
        {mode === "enforce" && (
          <button type="button" className="btn sm ghost" onClick={() => setAsk("report")} disabled={save.isPending}>
            {save.isPending && <Loader2 className="i animate-spin" />}
            Only report
          </button>
        )}
      </div>

      {ask === "enforce" && (
        <Confirm
          open
          onOpenChange={(o) => !o && !save.isPending && setAsk(null)}
          title="Enforce login grants?"
          body={
            <div className="space-y-2">
              <p>
                {findings.length ? (
                  <>
                    <b className="text-fg">{kinds}</b> by {people} {people === 1 ? "person" : "people"} had no grant when they happened. Those that still have none will be refused.
                  </>
                ) : (
                  "No login without a grant was seen while grants only reported."
                )}
              </p>
              <ul className="list-disc space-y-1 pl-4">
                <li>New terminals, commands and SSH port tunnels without a grant are refused.</li>
                <li>Open ones without a grant end shortly.</li>
                <li>The list of logins without a grant is cleared.</li>
              </ul>
            </div>
          }
          confirmLabel="Enforce"
          confirmVariant={findings.length ? "danger" : "primary"}
          busy={save.isPending}
          onConfirm={() => apply("enforce")}
        />
      )}
      {ask === "report" && (
        <Confirm
          open
          onOpenChange={(o) => !o && !save.isPending && setAsk(null)}
          title="Only report?"
          body="Everybody whose role includes terminals can then use every account on those nodes, root too where the node allows it. Logins without a grant are listed here. The grants stay."
          confirmLabel="Only report"
          busy={save.isPending}
          onConfirm={() => apply("report")}
        />
      )}
    </section>
  );
}
