import { describe, expect, it } from "vitest";

import { envPathMap } from "./envPaths";
import type { Environment, Project } from "./types";

const project = (id: string, name: string, envs: [string, string][]) => ({ id, name, environments: envs.map(([eid, n]) => ({ id: eid, name: n })), service_count: 0 }) as unknown as Project;
const environment = (id: string, name: string, project_id: string | null) => ({ id, name, project_id, cluster_id: null }) as unknown as Environment;

describe("envPathMap", () => {
  it("reads projects and environments the caller may open", () => {
    const m = envPathMap([project("p1", "shop", [["e1", "staging"]])], [environment("e2", "sandbox", null)], []);
    expect(m.get("e1")).toEqual({ environmentId: "e1", environment: "staging", projectId: "p1", project: "shop", path: "shop/staging" });
    expect(m.get("e2")).toMatchObject({ projectId: null, project: null, path: "sandbox" });
  });

  it("falls back to the names on the service, without a project to link to", () => {
    const m = envPathMap([], [], [{ environment_id: "e1", environment_name: "staging", project_name: "shop" }]);
    expect(m.get("e1")).toEqual({ environmentId: "e1", environment: "staging", projectId: null, project: "shop", path: "shop/staging" });
  });

  it("takes a missing project name from the service", () => {
    const m = envPathMap(undefined, [environment("e1", "staging", "p1")], [{ environment_id: "e1", environment_name: "staging", project_name: "shop" }]);
    expect(m.get("e1")).toMatchObject({ projectId: "p1", project: "shop", path: "shop/staging" });
  });

  it("prefers the lists to the service's names", () => {
    const m = envPathMap([project("p1", "shop", [["e1", "staging"]])], [], [{ environment_id: "e1", environment_name: "old", project_name: "old" }]);
    expect(m.get("e1")?.path).toBe("shop/staging");
  });

  it("knows nothing when an older server sends no names", () => {
    expect(envPathMap(undefined, undefined, [{ environment_id: "e1" }]).size).toBe(0);
  });
});
