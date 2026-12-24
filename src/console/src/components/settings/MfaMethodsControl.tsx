import { useState } from "react";

import { type MfaMethods, useServerSettings, useSetMfaMethods } from "../../api/server";
import { errorText, useToast } from "../../app/toast";
import { Confirm, Switch } from "../ui";

const OFF_BODY = {
  totp: "Nobody can set up a new authenticator app from now on. People whose only second factor is an app keep using it until they add a passkey; people with a passkey verify with the passkey only.",
  passkey: "Nobody can add a new passkey from now on. Passkeys that exist keep working and are still needed to sign in.",
};
const NAME = { totp: "authenticator apps", passkey: "passkeys" };

/** Which second factors people may set up (D-306): a switch each, one always on. */
export function MfaMethodsControl({ canEdit }: { canEdit: boolean }) {
  const methods = useServerSettings().data?.mfa_methods;
  const save = useSetMfaMethods();
  const toast = useToast();
  const [turnOff, setTurnOff] = useState<keyof MfaMethods>();

  // Older server, or not allowed to read the server settings.
  if (!methods) return <span className="text-xs text-muted">authenticator app or passkey</span>;

  const put = (next: MfaMethods) =>
    save.mutate(next, {
      onSuccess: () => toast("MFA methods saved"),
      onError: (e) => toast(errorText(e), "error"),
      onSettled: () => setTurnOff(undefined),
    });
  const control = (m: keyof MfaMethods, label: string) => {
    const last = methods[m] && !methods[m === "totp" ? "passkey" : "totp"];
    return (
      <Switch
        checked={methods[m]}
        disabled={!canEdit || save.isPending || last}
        label={label}
        title={last ? "One method must stay on" : undefined}
        onChange={(on) => (on ? put({ ...methods, [m]: true }) : setTurnOff(m))}
      />
    );
  };

  return (
    <span className="inline-flex flex-wrap items-center gap-x-4 gap-y-1">
      {control("totp", "authenticator app")}
      {control("passkey", "passkey")}
      {turnOff && (
        <Confirm
          open
          onOpenChange={(o) => !o && setTurnOff(undefined)}
          title={`Stop accepting new ${NAME[turnOff]}?`}
          body={OFF_BODY[turnOff]}
          confirmLabel="Turn off"
          busy={save.isPending}
          onConfirm={() => put({ ...methods, [turnOff]: false })}
        />
      )}
    </span>
  );
}
