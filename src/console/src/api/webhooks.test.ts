import { describe, expect, it } from "vitest";

import { type WebhookForm, type WebhookTarget, webhookBody, webhookRunAs } from "./webhooks";

describe("webhookBody", () => {
  const target: WebhookTarget = { kind: "service", id: "svc-1" };
  const form = (run_as: WebhookForm["run_as"]): WebhookForm => ({ name: " deploy ", signature: "forge", tag_pattern: " ", enabled: true, run_as });

  it("trims the name and turns an empty tag pattern into null", () => {
    const b = webhookBody(form({ kind: "creator" }), target);
    expect(b.name).toBe("deploy");
    expect(b.tag_pattern).toBeNull();
    expect(b.target).toEqual(target);
  });

  it("sends run_as null for the creator, so an update clears a service account", () => {
    const b = webhookBody(form({ kind: "creator" }), target);
    expect(b).toHaveProperty("run_as", null);
    expect(b).not.toHaveProperty("create_service_account");
  });

  it("sends the id of an existing service account", () => {
    const b = webhookBody(form({ kind: "account", id: "u-42" }), target);
    expect(b.run_as).toBe("u-42");
    expect(b).not.toHaveProperty("create_service_account");
  });

  it("asks for a new account without run_as", () => {
    const b = webhookBody(form({ kind: "new" }), target);
    expect(b.create_service_account).toBe(true);
    expect(b).not.toHaveProperty("run_as");
  });
});

describe("webhookRunAs", () => {
  it("maps the webhook's run_as to the form choice", () => {
    expect(webhookRunAs({ run_as: null })).toEqual({ kind: "creator" });
    expect(webhookRunAs({ run_as: "u-42" })).toEqual({ kind: "account", id: "u-42" });
  });
});
