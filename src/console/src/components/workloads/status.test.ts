import { describe, expect, it } from "vitest";

import type { TreeService } from "../../lib/explorerTree";
import { isFine, svcStatus } from "./status";

const service = (over: object, ...live: string[]) =>
  ({ rollout: "idle", health: "ok", swarm: false, pods: [{ pending: false }], placements: live.map((kind) => ({ live: { kind }, instance: { role: "active" } })), ...over }) as unknown as TreeService;

describe("svcStatus", () => {
  it("does not call a finished task running", () => {
    expect(svcStatus(service({}, "completed"))).toBe("completed");
    expect(svcStatus(service({}, "completed", "running"))).toBe("running");
    expect(svcStatus(service({}, "running"))).toBe("running");
    expect([isFine("completed"), isFine("running"), isFine("stopped")]).toEqual([true, true, false]);
  });

  it("tells a failed deploy from a service that is down", () => {
    expect(svcStatus(service({ rollout: "failed" }, "running"))).toBe("deploy failed");
    expect(svcStatus(service({ rollout: "failed", health: "bad" }, "failed"))).toBe("failed");
  });
});
