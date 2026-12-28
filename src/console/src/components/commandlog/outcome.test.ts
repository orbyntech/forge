import { describe, expect, it } from "vitest";

import { normSession } from "../../api/commandLog";
import { outcomeReason, sentResult } from "./outcome";

const result = (outcome: object | undefined, ended_at = 5) => sentResult(normSession({ outcome, ended_at }));

describe("sentResult", () => {
  it("shows the exit status when there is one", () => {
    expect(result({ reason: "exited", exit_status: 0 })).toMatchObject({ label: "0", tone: "ok" });
    expect(result({ reason: "exited", exit_status: 3 })).toMatchObject({ label: "3", tone: "bad" });
  });

  it("never calls a result that is not known a failure", () => {
    for (const reason of ["window_closed", "revoked", "session_ended", "max_lifetime", "client_closed", "client_gone", "connect_failed", "not_audited", "server_restarted", "detached", "refused", "exited", "shell_exited", "idle_timeout", "something_new", ""]) {
      const r = result({ reason });
      expect([r.label, r.tone]).toEqual(["Not known", "warn"]);
      expect(r.why).toContain("not known");
      expect(r.why).not.toMatch(/fail|_/i);
    }
  });

  it("tells a running command from an old entry", () => {
    expect(result(undefined, 0).label).toBe("Running");
    expect(result(undefined).label).toBe("Not known");
  });
});

describe("outcomeReason", () => {
  it("knows the reasons of rules and approvals", () => {
    for (const r of ["blocked_by_rule", "approval_ended", "approval_required", "approval_used", "reason_required"]) expect(outcomeReason(r)).not.toMatch(/^Forge says/);
  });

  it("keeps the words of a reason it does not know", () => {
    expect(outcomeReason("window_closed")).toBe("The access window closed.");
    expect(outcomeReason("disk_full")).toBe("Forge says: disk full.");
    expect(outcomeReason("")).toBe("The server did not say how it ended.");
  });
});
