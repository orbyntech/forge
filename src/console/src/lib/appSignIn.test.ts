import { describe, expect, it } from "vitest";

import { appSignInPath } from "./appSignIn";

describe("appSignInPath", () => {
  it("accepts only the server's own app sign-in", () => {
    expect(appSignInPath("/oauth/authorize?client_id=forge-app")).toBe("/oauth/authorize?client_id=forge-app");
    for (const bad of ["", "/", "//evil.example/oauth/authorize?x", "https://evil.example/oauth/authorize?x", "javascript:alert(1)", "/oauth/authorize.evil?x"]) {
      expect(appSignInPath(bad)).toBeUndefined();
    }
  });
});
