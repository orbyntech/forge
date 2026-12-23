import { describe, expect, it } from "vitest";

import { type RegistryForm, registryBody } from "./registries";

describe("registryBody", () => {
  const form = (p: Partial<RegistryForm> = {}): RegistryForm => ({ name: " GHCR ", kind: "ghcr", host: " ghcr.io ", username: " robot ", secret: "", allow_push: true, ...p });

  it("always sends allow_push, so saving an edit keeps pushes on", () => {
    expect(registryBody(form())).toHaveProperty("allow_push", true);
    expect(registryBody(form({ allow_push: false }))).toHaveProperty("allow_push", false);
  });

  it("trims the text and leaves out an empty secret, which keeps the stored one", () => {
    const b = registryBody(form());
    expect(b).toEqual({ name: "GHCR", kind: "ghcr", host: "ghcr.io", username: "robot", allow_push: true });
    expect(b).not.toHaveProperty("secret");
    expect(registryBody(form({ secret: "t0ken" })).secret).toBe("t0ken");
  });
});
