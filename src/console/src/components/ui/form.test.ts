import { describe, expect, it } from "vitest";

const sources = import.meta.glob<string>("../../**/*.tsx", { query: "?raw", import: "default", eager: true });
/** Fields for the password of a Forge account: the browser may fill these. */
const ACCOUNT = ["Login.tsx", "PasswordRecovery.tsx", "Settings.tsx", "UserDrawers.tsx"];

describe("secret fields", () => {
  it("only account passwords use a password field, which browsers fill with the saved login", () => {
    const found = Object.entries(sources)
      .filter(([, text]) => /type=(\{[^}]*)?"password"/.test(text))
      .map(([path]) => path.split("/").pop()!)
      .filter((f) => f !== "form.tsx" && !ACCOUNT.includes(f));

    expect(Object.keys(sources).length).toBeGreaterThan(50);
    expect(found).toEqual([]);
  });
});
