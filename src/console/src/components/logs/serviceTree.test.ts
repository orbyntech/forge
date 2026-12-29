import { describe, expect, it } from "vitest";

import { envPathMap } from "../../api/envPaths";
import type { Project, Server, Service } from "../../api/types";
import { serviceTree } from "./serviceTree";

const svc = (id: string, name: string, environment_id: string, names: Partial<Service> = {}, nodes: string[] = []) =>
  ({ id, name, environment_id, workspace_id: "w1", instances: nodes.map((server_id) => ({ server_id, role: "active" })), ...names }) as unknown as Service;
const project = (id: string, name: string, envs: [string, string][]) => ({ id, name, environments: envs.map(([eid, n]) => ({ id: eid, name: n })), service_count: 0 }) as unknown as Project;
const nodes = [{ id: "n1", name: "lab-a", hostname: "lab-a" }] as unknown as Server[];

const tree = (apps: Service[], projects: Project[] = []) => {
  const m = envPathMap(projects, [], apps);
  return serviceTree(apps, nodes, (id) => (id ? m.get(id) : undefined));
};
const headers = (g: { path?: { label: string }[] }) => g.path?.map((x) => x.label);

const STAGING = "0193a1b2-c3d4-7000-8000-00000000beef";
const PRODUCTION = "0193a1b2-c3d4-7000-8000-00000000cafe";

describe("serviceTree", () => {
  it("names project and environment for an account that may view single services only", () => {
    const t = tree([
      svc("s2", "api", STAGING, { environment_name: "staging", project_name: "shop" }),
      svc("s1", "api", PRODUCTION, { environment_name: "production", project_name: "shop" }),
    ]);
    expect(t.map(headers)).toEqual([
      ["shop", "production"],
      ["shop", "staging"],
    ]);
    expect(new Set(t.map((g) => g.path?.[0]?.id)).size).toBe(1);
    expect(t.map((g) => g.title)).toEqual(["shop/production/api", "shop/staging/api"]);
  });

  it("keeps one header for a project known by id and by name", () => {
    const t = tree([svc("s1", "api", "e1"), svc("s2", "web", "e2", { environment_name: "production", project_name: "shop" })], [project("p1", "shop", [["e1", "staging"]])]);
    expect(t.map((g) => g.path?.[0]?.id)).toEqual(["p:p1", "p:p1"]);
  });

  it("keeps projects of the same name in two workspaces apart", () => {
    const t = tree([
      svc("s1", "api", "e1", { environment_name: "staging", project_name: "shop" }),
      svc("s2", "api", "e2", { environment_name: "production", project_name: "shop", workspace_id: "w2" }),
    ]);
    expect(new Set(t.map((g) => g.path?.[0]?.id)).size).toBe(2);
  });

  it("tells unnamed environments apart whose ids begin the same, with the whole id in the tooltip", () => {
    const t = tree([svc("s1", "api", STAGING), svc("s2", "api", PRODUCTION)]);
    const env = t.map((g) => g.path?.[1]);
    expect(t.map((g) => g.path?.[0]?.label)).toEqual(["Other", "Other"]);
    expect(env.map((e) => e?.label).sort()).toEqual(["…0000beef", "…0000cafe"]);
    expect(env.map((e) => e?.title).sort()).toEqual([STAGING, PRODUCTION]);
    expect(t.map((g) => g.title).sort()).toEqual(["…0000beef/api", "…0000cafe/api"]);
  });

  it("is the same tree for an account that may view the whole project, with or without names on the service", () => {
    const projects = [
      project("p1", "shop", [
        ["e1", "staging"],
        ["e2", "production"],
      ]),
    ];
    const apps = (names: boolean) => [
      svc("s1", "api", "e1", names ? { environment_name: "staging", project_name: "shop" } : {}, ["n1"]),
      svc("s2", "web", "e2", names ? { environment_name: "production", project_name: "shop" } : {}),
    ];
    const t = tree(apps(true), projects);
    expect(t).toEqual(tree(apps(false), projects));
    expect(t[1]).toEqual({
      id: "s1",
      label: "api",
      title: "shop/staging/api",
      path: [
        { id: "p:p1", label: "shop" },
        { id: "e:e1", label: "staging", title: undefined },
      ],
      children: [{ id: "n1", label: "lab-a", badge: undefined }],
    });
  });
});
