import { describe, expect, it } from "vitest";

import { hstsSwitch } from "./endpointForm";

describe("hstsSwitch", () => {
  it("is off and disabled without TLS, whatever is stored", () => {
    expect(hstsSwitch({ tls: "off", hsts: true })).toMatchObject({ on: false, disabled: true });
    expect(hstsSwitch({ tls: "off" }).hint).toMatch(/Needs TLS/);
  });

  it("follows the stored choice with TLS, on by default", () => {
    expect(hstsSwitch({ tls: "acme" })).toEqual({ on: true, disabled: false });
    expect(hstsSwitch({ tls: "uploaded", hsts: false })).toEqual({ on: false, disabled: false });
  });
});
