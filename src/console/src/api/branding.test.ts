import { describe, expect, it } from "vitest";

import { logoUrl, normBranding } from "./branding";

describe("normBranding", () => {
  it("fills what an answer lacks with Forge's own values", () => {
    const b = normBranding(null);
    expect([b.app_name, b.custom, b.logo]).toEqual(["Orbyn Forge", false, null]);
    expect(logoUrl(b)).toBeNull();
    const own = normBranding({ app_name: "Acme", logo: "ab12", custom: true, tagline: 7 });
    expect([own.app_name, own.tagline, own.defaults.app_name]).toEqual(["Acme", "control plane", "Orbyn Forge"]);
    expect(logoUrl(own)).toBe("/api/v1/branding/logo?v=ab12");
  });
});
