import { describe, expect, it } from "vitest";

import { normRequest } from "../../api/remoteRequests";
import { afterApproval, approvedText, isShellRequest, leftText, minutesText, moreText, needText, oneLine, reasonProblem, requestTitle, statusAt, statusWord } from "./requests";

const request = (o: object = {}) => normRequest({ id: "q1", kind: "command", status: "pending", requester: { kind: "user", id: "u1", name: "ada" }, node: { kind: "server", id: "n1", name: "lab-a" }, account: "deploy", command: "uptime", expires_at: 1_000, ...o })!;

describe("what is asked for", () => {
  it("names each kind", () => {
    expect(requestTitle(request())).toBe("A command as deploy on lab-a");
    expect(requestTitle(request({ kind: "shell", command: null }))).toBe("A shell as deploy on lab-a");
    expect(requestTitle(request({ kind: "container", container: "shop-web", command: null }))).toBe("A shell in shop-web on lab-a");
    expect(requestTitle(request({ kind: "container", container: "shop-web" }))).toBe("A command in shop-web on lab-a");
    expect(requestTitle(request({ kind: "extension", minutes: 30 }))).toBe("30 more minutes on lab-a");
    expect(requestTitle(request({ kind: "file_copy", account: "", node: null }))).toBe("file copy");
  });

  it("calls a shell a shell, also in a container", () => {
    expect(isShellRequest(request({ kind: "container", command: null }))).toBe(true);
    expect(isShellRequest(request({ kind: "container", command: "ls" }))).toBe(false);
  });
});

describe("times", () => {
  it("says minutes and hours", () => {
    expect([1, 30, 60, 90, 120].map(minutesText)).toEqual(["1 minute", "30 minutes", "1 hour", "1 hour 30 minutes", "2 hours"]);
    expect(moreText(60)).toBe("1 more hour");
  });

  it("counts down and stops at zero", () => {
    expect(leftText(252_000, 0)).toBe("4m 12s");
    expect(leftText(3_900_000, 0)).toBe("1h 05m");
    expect(leftText(0, 5_000)).toBe("0s");
    expect(leftText(null, 0)).toBe("—");
  });
});

describe("where it stands", () => {
  it("has ended once its time is over, before the next poll", () => {
    expect(statusAt(request(), 999)).toBe("pending");
    expect(statusAt(request(), 1_000)).toBe("expired");
    expect(statusAt(request({ status: "used" }), 2_000)).toBe("used");
    expect(statusAt(request({ expires_at: undefined }), 2_000)).toBe("pending");
  });

  it("keeps a status it does not know", () => {
    expect(statusWord("on_hold").label).toBe("on hold");
    expect(statusWord("").label).toBe("Unknown");
  });

  it("counts approvals against the largest need", () => {
    const r = request({ needs: [{ rule: "a", approvers: 1 }, { rule: "b", approvers: 2, group: { kind: "group", id: "g", name: "dba" } }], decisions: [{ approve: true }, { approve: false }] });
    expect(approvedText(r)).toBe("1 of 2 approved");
    expect(approvedText(request())).toBe("0 of 1 approved");
    expect(r.needs.map(needText)).toEqual(["1 approval", "2 approvals from dba"]);
  });
});

describe("what approving does", () => {
  it("says a command starts once and a shell is free", () => {
    expect(afterApproval(request(), 30)[0]).toBe("ada can start exactly this, once, within 30 minutes. Nothing starts by itself.");
    expect(afterApproval(request({ kind: "shell", command: null, minutes: 60 }), null)[1]).toBe("The shell closes after 1 hour. Any command can be typed in it, and nobody is asked again.");
    expect(afterApproval(request({ kind: "extension", minutes: 30 }), 30)).toEqual(["ada gets the same access on lab-a again, for 30 minutes from the approval. It ends by itself."]);
  });
});

describe("reasons", () => {
  it("needs one only where it is needed", () => {
    expect(reasonProblem("  ", true)).toBe("Give a reason");
    expect(reasonProblem("", false)).toBeNull();
    expect(reasonProblem("é".repeat(500), true)).toBeNull();
    expect(reasonProblem("x".repeat(501), false, "note")).toMatch(/note is longer than 500/);
  });

  it("sends one line", () => {
    expect(oneLine(" disk full\n\ton lab-a ")).toBe("disk full on lab-a");
  });
});
