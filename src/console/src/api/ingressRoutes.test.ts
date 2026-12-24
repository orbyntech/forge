import { expect, test } from "vitest";

import { appRoutes, type Site } from "./ingress";

const app = (service_id: string, port: number) => ({ kind: "app", service_id, port });

test("a service behind a path rule keeps its path and port and is no standby", () => {
  const site = {
    config: {
      targets: [app("web", 80)],
      standby_targets: [app("spare", 81)],
      spec: {
        balance: "round_robin",
        rules: [{ path: "/api", match_kind: "prefix", balance: "least_conn", targets: [app("api", 37249), app("api", 37249)] }],
      },
    },
  } as unknown as Site; // Only the fields the function reads.

  expect(appRoutes(site, "api")).toEqual([{ path: "/api", match: "prefix", port: 37249, standby: false, balance: "least_conn" }]);
  expect(appRoutes(site, "web").map((r) => [r.path, r.standby])).toEqual([["/", false]]);
  expect(appRoutes(site, "spare").map((r) => [r.port, r.standby])).toEqual([[81, true]]);
  expect(appRoutes(site, "other")).toEqual([]);
});
