import { describe, expect, it } from "vitest";

import { normInspect } from "./hooks";

const mounts = (m: unknown[]) => normInspect({ mounts: m }).mounts;

describe("normInspect mounts", () => {
  it("uses what a current agent sends", () => {
    expect(mounts([{ type: "bind", source: "/srv", destination: "/d", mode: "", rw: false }])[0]).toMatchObject({ type: "bind", rw: false });
  });

  it("tells volumes from bind mounts when an older agent sends no type", () => {
    const [v, b, u] = mounts([
      { source: "/var/lib/docker/volumes/data/_data", destination: "/d", mode: "z" },
      { source: "/srv/conf", destination: "/c", mode: "ro" },
      { destination: "/tmp" },
    ]);
    expect(v).toMatchObject({ type: "volume", name: "data", rw: undefined });
    expect(b).toMatchObject({ type: "bind", rw: false });
    expect(u?.type).toBeUndefined();
  });
});

describe("normInspect networks", () => {
  it("reads the address of each network", () => {
    const c = normInspect({ networks: ["app", "idle"], network_ips: [{ name: "app", ip: "192.0.2.10" }] });
    expect(c.networks).toEqual(["app", "idle"]);
    expect(c.network_ips).toEqual([{ name: "app", ip: "192.0.2.10" }]);
  });
});
