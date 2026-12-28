import { describe, expect, it } from "vitest";

import { type Capability, NONE } from "../api/access";
import { capAllowed, gateOf, landingPage, visibleSections } from "./nav";

const caps = (...on: Capability[]) => ({ ...NONE(), ...Object.fromEntries(on.map((c) => [c, true])) });
const menu = (...on: Capability[]) => visibleSections(caps(...on)).flatMap((s) => s.entries.map((e) => e.label));

describe("navigation gates", () => {
  it("shows a log viewer of one service only what they can use", () => {
    expect(menu("fleet_view", "services_view", "logs_view")).toEqual(["Overview", "Services", "Logs"]);
    expect(menu("logs_view")).toEqual(["Overview", "Logs"]);
  });

  it("shows infrastructure without service pages to someone on a cluster", () => {
    const m = menu("fleet_view", "infrastructure_view", "nodes_view", "jobs_view");
    expect(m).toEqual(["Overview", "Applications", "Clusters", "Nodes", "Networks", "Docker", "Ingress", "DNS", "Jobs"]);
  });

  it("closes the routes the menu hides", () => {
    const c = caps("fleet_view", "services_view", "logs_view");
    const open = (path: string) => capAllowed(gateOf(path), c);
    expect(["/services", "/services/abc", "/logs"].map(open)).toEqual([true, true, true]);
    expect(["/nodes/n1", "/projects", "/stacks", "/ingress", "/dns", "/jobs", "/apps", "/apps-installed"].filter(open)).toEqual([]);
  });

  it("hides Approvals until there is a connector, but always opens its links", () => {
    expect(menu("approvals")).toEqual(["Overview", "Approvals"]);
    expect(capAllowed(gateOf("/approvals"), NONE())).toBe(true);
  });

  it("opens the audit page for its log or for the history of commands", () => {
    expect(menu("audit_view")).toEqual(menu("history_view"));
    expect([caps("audit_view"), caps("history_view"), NONE()].map((c) => capAllowed(gateOf("/audit"), c))).toEqual([true, true, false]);
  });

  it("starts on Logs only when there is nothing else", () => {
    expect(landingPage(caps("logs_view", "approvals"))).toBe("/logs");
    expect(landingPage(caps("logs_view", "services_view"))).toBe("/");
    expect(landingPage(caps("services_view"))).toBe("/");
    expect(landingPage(undefined)).toBe("/");
  });
});
