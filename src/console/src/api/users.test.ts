import { describe, expect, it } from "vitest";

import { normUsers, signInOf } from "./users";

describe("normUsers", () => {
  it("reads the account kind and defaults it to a person (older servers)", () => {
    const rows = normUsers([
      { id: "a", username: "ada", kind: "person" },
      { id: "b", username: "ci-deploy", kind: "service" },
      { id: "c", username: "old" },
      { id: "d", kind: "robot" },
      { username: "no-id" },
      null,
    ]);
    expect(rows.map((u) => [u.id, u.kind])).toEqual([
      ["a", "person"],
      ["b", "service"],
      ["c", "person"],
      ["d", "person"],
    ]);
  });
});

describe("signInOf", () => {
  it("says a service account uses tokens, even when it has an SSO subject", () => {
    expect(signInOf({ kind: "service", oidc_subject: null })).toBe("token");
    expect(signInOf({ kind: "service", oidc_subject: "x" })).toBe("token");
    expect(signInOf({ kind: "person", oidc_subject: "sub-1" })).toBe("sso");
    expect(signInOf({ kind: "person", oidc_subject: null })).toBe("password");
    expect(signInOf({ oidc_subject: null })).toBe("password");
  });
});
