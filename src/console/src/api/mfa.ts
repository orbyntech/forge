// The MFA policy as the console sees it: from `/api/capabilities`
// (`security.mfa_required`, live with `forge-server mfa on|off` and the
// console setting) and the caller's session (`/api/v1/me`, `mfa`).
import { useCapabilities, useMe } from "./hooks";
import type { Capabilities } from "./types";

/**
 * Whether the server requires MFA for guarded actions; undefined when the
 * capabilities are missing or name neither flag. Older servers only send
 * `dev.skip_mfa`, its opposite.
 */
export function mfaPolicyRequired(caps: Capabilities | undefined): boolean | undefined {
  const list = Array.isArray(caps?.capabilities) ? caps.capabilities : [];
  const required = list.find((c) => c?.id === "security.mfa_required");

  if (required) return required.enabled === true;

  const skip = list.find((c) => c?.id === "dev.skip_mfa");

  return skip ? skip.enabled !== true : undefined;
}

/** Whether people may set up this second factor (D-306). Yes on servers that do not say. */
export const mfaMethodOn = (caps: Capabilities | undefined, method: "totp" | "passkeys"): boolean =>
  (Array.isArray(caps?.capabilities) ? caps.capabilities : []).find((c) => c?.id === `auth.${method}.setup`)?.enabled !== false;

/**
 * Whether the server takes a code from this account: it has an authenticator
 * app and, where apps are turned off, no passkey to use instead.
 */
export const codesCount = (caps: Capabilities | undefined, enrolled: boolean, hasPasskey: boolean): boolean =>
  enrolled && (mfaMethodOn(caps, "totp") || !hasPasskey);

/**
 * Whether a guarded action will ask this caller to verify a second factor:
 * the policy requires MFA and the session is not MFA-verified yet. False when
 * either is unknown, so the console never claims a requirement it can't see.
 */
export function needsMfaStepUp(caps: Capabilities | undefined, sessionMfa: boolean | undefined): boolean {
  return mfaPolicyRequired(caps) === true && sessionMfa === false;
}

/** `needsMfaStepUp` for the signed-in caller; false while loading or when a request fails. */
export function useNeedsMfaStepUp(): boolean {
  const caps = useCapabilities().data;
  const me = useMe(false).data;

  return needsMfaStepUp(caps, typeof me?.mfa === "boolean" ? me.mfa : undefined);
}
