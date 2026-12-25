import { useState } from "react";

import { useMe } from "../../api/hooks";
import { useServerSettings, useSetMfaPolicy } from "../../api/server";
import { errorText, useToast } from "../../app/toast";
import { Badge, Confirm, Switch } from "../ui";

// The policy is server-wide: `system.update` on the platform (platform admins).
const MANAGERS = ["platform_admin"];

function ReadOnly({ required }: { required: boolean | undefined }) {
  if (required === undefined) return <span className="text-faint">—</span>;
  return required ? (
    <Badge tone="ok">required for sensitive actions</Badge>
  ) : (
    <span className="text-xs text-muted">
      each user's choice: protects their sign-in, not required for actions
    </span>
  );
}

/** Whether the signed-in person may change the server's MFA settings. */
export function useManagesMfa(): boolean {
  const bindings = useMe().data?.bindings;
  return (Array.isArray(bindings) ? bindings : []).some((b) => MANAGERS.includes(b?.role));
}

/**
 * "MFA on this server": a switch for platform admins (applies at once, after
 * a confirmation), the read-only state for everyone else.
 */
export function MfaPolicyControl({ required }: { required: boolean | undefined }) {
  const me = useMe().data;
  const canEdit = useManagesMfa();
  const server = useServerSettings();
  const policy = canEdit ? server.data?.mfa : undefined;
  const save = useSetMfaPolicy();
  const toast = useToast();
  const [confirm, setConfirm] = useState<boolean | null>(null);

  // Older server, still loading, or not a platform admin.
  if (!policy) return <ReadOnly required={required} />;

  const turningOn = confirm === true;
  const fromFile = policy.configured ? "required" : "not required";

  return (
    <span className="inline-flex items-center gap-2">
      <Switch
        checked={policy.required}
        onChange={(v) => setConfirm(v)}
        disabled={save.isPending}
        label={policy.required ? "required for sensitive actions" : "not required"}
        title={policy.source === "setting" ? `Set here; forge.toml says ${fromFile}` : "From forge.toml"}
      />
      <Badge>{policy.source === "setting" ? "set here" : "forge.toml"}</Badge>
      {confirm !== null && (
        <Confirm
          open
          onOpenChange={(o) => !o && setConfirm(null)}
          title={turningOn ? "Require MFA for sensitive actions?" : "Stop requiring MFA for sensitive actions?"}
          body={
            turningOn
              ? `Applies at once to every session and token. People without an authenticator app or passkey can no longer run guarded actions until they set one up.${me?.mfa_enrolled ? "" : " You need a factor of your own first: set one up in Profile → Password & security."}`
              : "Applies at once. Guarded actions such as granting roles no longer ask for a second factor; MFA stays each user's choice for their own sign-in."
          }
          confirmLabel={turningOn ? "Require MFA" : "Stop requiring"}
          busy={save.isPending}
          onConfirm={() =>
            save.mutate(turningOn, {
              onSuccess: (v) => {
                setConfirm(null);
                toast(v.required ? "MFA is now required for sensitive actions" : "MFA is no longer required for sensitive actions");
              },
              onError: (e) => {
                setConfirm(null);
                toast(errorText(e), "error");
              },
            })
          }
        />
      )}
    </span>
  );
}
