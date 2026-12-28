import { describe, expect, it } from "vitest";

import { normRequest } from "../../api/remoteRequests";
import { type Held, closedLine, emptyHoldForm, endsWithApproval, holdAnswer, holdProblem, liveRequest, toHold } from "./hold";

const held = (o: object = {}) => toHold({ type: "held", needs: "approval", message: "m", rules: ["Shells"], reason_required: false, break_glass: true, shell: true, ...o }) as Held;

describe("frames of a held terminal", () => {
  it("reads what is asked", () => {
    expect(held()).toEqual({ phase: "held", needs: "approval", message: "m", rules: ["Shells"], reasonRequired: false, breakGlass: true });
    expect(held({ needs: "reason" }).reasonRequired).toBe(true);
  });

  it("survives a frame without its parts", () => {
    expect(toHold({ type: "held" })).toMatchObject({ needs: "approval", rules: [], breakGlass: false });
    expect(toHold({ type: "waiting" })).toEqual({ phase: "waiting", request: "", expiresAt: null, approved: 0, needed: 1 });
  });

  it("leaves other frames alone", () => {
    for (const f of [null, "x", { type: "ready" }, {}]) expect(toHold(f)).toBeNull();
  });
});

describe("the answer", () => {
  it("asks for an approval for a time", () => {
    expect(holdAnswer(held(), emptyHoldForm(), false)).toEqual({ type: "answer", wait: true, minutes: 60 });
  });

  it("sends only a reason when a reason is asked", () => {
    expect(holdAnswer(held({ needs: "reason" }), { reason: " look at\nlogs ", minutes: 60 }, false)).toEqual({ type: "answer", reason: "look at logs", wait: true });
  });

  it("never asks for break-glass by itself, and needs a reason for it", () => {
    const form = { reason: "db is down", minutes: 60 };
    expect(holdAnswer(held(), form, false)).not.toHaveProperty("break_glass");
    expect(holdAnswer(held(), form, true)).toEqual({ type: "answer", reason: "db is down", wait: true, break_glass: true });
    expect(holdProblem(held(), emptyHoldForm(), false)).toBeNull();
    expect(holdProblem(held(), emptyHoldForm(), true)).toBe("Give a reason");
  });
});

describe("the request made before", () => {
  const q = (o: object) => normRequest({ id: "q", kind: "shell", status: "pending", node: { kind: "server", id: "n1", name: "lab-a" }, account: "deploy", minutes: 30, expires_at: 1_000, ...o })!;
  const at = { server: "n1", login: "deploy" };

  it("is the one for this shell, an approved one first", () => {
    expect(liveRequest([q({ id: "a" }), q({ id: "b", status: "approved" })], at, 0)?.id).toBe("b");
    expect(liveRequest([q({ account: "root" }), q({ node: { id: "n2" } }), q({ kind: "command", command: "ls" }), q({ status: "denied" })], at, 0)).toBeNull();
    expect(liveRequest([q({})], at, 1_000)).toBeNull();
  });

  it("keeps containers apart", () => {
    const c = q({ kind: "container", container: "shop-web", account: "" });
    expect(liveRequest([c], { ...at, container: "shop-web" }, 0)?.id).toBe("q");
    expect(liveRequest([c], { ...at, container: "shop-db" }, 0)).toBeNull();
    expect(liveRequest([c], at, 0)).toBeNull();
  });
});

describe("the end", () => {
  it("tells the end of an approval from the end of a window", () => {
    expect(endsWithApproval(100_000, 110_000)).toBe(true);
    expect(endsWithApproval(100_000, 200_000)).toBe(false);
    expect(endsWithApproval(100_000, null)).toBe(false);
    expect(endsWithApproval(undefined, 100_000)).toBe(false);
  });

  it("says why, and keeps the words it does not know", () => {
    expect(closedLine("approval_ended")).toBe("The time this terminal was approved for is over.");
    expect(closedLine("node_gone")).toBe("session ended (node gone)");
    expect(closedLine(undefined)).toBe("session ended (closed)");
    expect(closedLine("constructor")).toBe("session ended (constructor)");
  });
});
