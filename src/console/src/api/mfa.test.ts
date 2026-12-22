import { describe, expect, it } from "vitest";

import { mfaPolicyRequired, needsMfaStepUp } from "./mfa";
import type { Capabilities } from "./types";

const caps = (...c: [string, boolean][]) => ({ capabilities: c.map(([id, enabled]) => ({ id, version: 1, enabled })) });

describe("mfaPolicyRequired", () => {
  it("reads security.mfa_required first", () => {
    expect(mfaPolicyRequired(caps(["security.mfa_required", true], ["dev.skip_mfa", true]))).toBe(true);
    expect(mfaPolicyRequired(caps(["security.mfa_required", false]))).toBe(false);
  });

  it("falls back to the opposite of dev.skip_mfa on older servers", () => {
    expect(mfaPolicyRequired(caps(["dev.skip_mfa", true]))).toBe(false);
    expect(mfaPolicyRequired(caps(["dev.skip_mfa", false]))).toBe(true);
  });

  it("is undefined when nothing says", () => {
    expect(mfaPolicyRequired(undefined)).toBeUndefined();
    // A malformed body must not throw.
    expect(mfaPolicyRequired({} as unknown as Capabilities)).toBeUndefined();
    expect(mfaPolicyRequired(caps(["auth.local", true]))).toBeUndefined();
  });
});

describe("needsMfaStepUp", () => {
  const on = caps(["security.mfa_required", true]);
  const off = caps(["security.mfa_required", false]);

  it("is true only with the policy on and a session without MFA", () => {
    expect(needsMfaStepUp(on, false)).toBe(true);
    expect(needsMfaStepUp(on, true)).toBe(false);
    expect(needsMfaStepUp(off, false)).toBe(false);
  });

  it("is false when the policy or the session is unknown", () => {
    expect(needsMfaStepUp(undefined, false)).toBe(false);
    expect(needsMfaStepUp(on, undefined)).toBe(false);
  });
});
