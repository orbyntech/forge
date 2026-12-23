import { describe, expect, it } from "vitest";

import { byArea, type CatalogAction } from "../../api/accessControl";
import { heldBy } from "./rolesModel";

const action = (id: string, area: string, roles: string[], mfa = false): CatalogAction => ({ action: id, area, label: id, description: "", level: "read", mfa, roles });

const CATALOG = [
  action("view", "General", ["platform_admin", "auditor", "customer"]),
  action("server.command", "Nodes", ["platform_admin", "operator"], true),
  action("audit.read", "General", ["platform_admin", "auditor"]),
  action("plugin.manage", "Plugins", []),
];

describe("roles from the access catalog", () => {
  it("counts every action a role holds out of the whole catalog", () => {
    expect(heldBy(CATALOG, "platform_admin")).toBe(3);
    expect(heldBy(CATALOG, "auditor")).toBe(2);
    expect(heldBy(CATALOG, "customer")).toBe(1);
    expect(heldBy(CATALOG, "dba")).toBe(0);
  });

  it("groups actions by area in catalog order, keeping actions no role holds", () => {
    const areas = byArea(CATALOG);
    expect(areas.map((a) => a.area)).toEqual(["General", "Nodes", "Plugins"]);
    expect(areas[0]?.actions.map((a) => a.action)).toEqual(["view", "audit.read"]);
    expect(areas[2]?.actions.map((a) => a.action)).toEqual(["plugin.manage"]);
  });
});
