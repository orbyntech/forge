import { describe, expect, it } from "vitest";

import type { HealthPolicy } from "../../api/types";
import { diff, isRemoteHost, legacyCheck, parseYaml, presetCheck, runsCode, shapeErrors, toDraft, toPolicy, toYaml, uniqueName } from "./model";

const httpCheck = (name: string, port = 8080) => ({
  name,
  enabled: true,
  required: true,
  probe: { type: "http" as const, scheme: "http" as const, host: "", allow_remote_host: false, port, path: "/health", method: "GET" as const, headers: [], expected_statuses: [{ from: 200, to: 299 }], tls_verify: true, server_name: "" },
  period_secs: 10,
  timeout_secs: 2,
  initial_delay_secs: 0,
  failure_threshold: 3,
  success_threshold: 1,
});

describe("draft and wire", () => {
  it("fills the server's defaults from a loose policy", () => {
    const d = toDraft({ readiness: [{ name: "r", probe: { type: "tcp", port: 5432 } }] } as unknown as HealthPolicy);
    expect(d.defaultChecks).toBe(true);
    expect(d.startup).toEqual([]);
    const c = d.readiness[0]!;
    expect(c.key).toMatch(/^c\d+$/);
    expect(c.probe).toEqual({ type: "tcp", host: "", allow_remote_host: false, port: 5432 });
    expect([c.period_secs, c.timeout_secs, c.failure_threshold, c.success_threshold]).toEqual([10, 2, 3, 1]);
  });

  it("drops UI-only keys and keeps default_checks only when off", () => {
    const d = toDraft({ default_checks: false, liveness: [httpCheck("l")] });
    const p = toPolicy({ ...d, liveness: d.liveness.map((c) => ({ ...c, stash: { tcp: { type: "tcp", host: "", allow_remote_host: false, port: 1 } } })) });
    expect(p.default_checks).toBe(false);
    expect(p.liveness?.[0]).not.toHaveProperty("key");
    expect(p.liveness?.[0]).not.toHaveProperty("stash");
    expect(toPolicy(toDraft({})).default_checks).toBeUndefined();
  });

  it("round-trips through the YAML view", () => {
    const d = toDraft({ startup: [httpCheck("s", 9000)], liveness: [{ ...httpCheck("l"), period_secs: 30 }] });
    const back = parseYaml(toYaml(d));
    expect(back.errors).toEqual([]);
    expect(toPolicy(back.draft!)).toEqual(toPolicy(d));
  });

  it("writes only non-default values to YAML", () => {
    const y = toYaml(toDraft({ readiness: [httpCheck("r")] }));
    expect(y).not.toContain("period_secs");
    expect(y).toContain("port: 8080");
    expect(toYaml(toDraft({}))).toMatch(/^# No configured checks/);
  });
});

describe("parseYaml and shapeErrors", () => {
  it("refuses unknown keys, wrong types and missing fields", () => {
    expect(shapeErrors({ extra: 1 })).toEqual(["`extra`: unknown field (expected default_checks, startup, readiness or liveness)"]);
    expect(shapeErrors({ liveness: [{ probe: { type: "tcp" } }] })).toEqual(["`liveness[0].name`: required", "`liveness[0].probe.port`: required"]);
    expect(shapeErrors({ startup: [{ name: "x", period_secs: "10", probe: { type: "http", port: 70000, method: "POST" } }] })).toEqual([
      "`startup[0].period_secs`: must be a whole number",
      "`startup[0].probe.port`: between 1 and 65535",
      "`startup[0].probe.method`: one of GET, HEAD",
    ]);
    expect(shapeErrors({ readiness: [{ name: "x", probe: { type: "ftp" } }] })).toEqual(["`readiness[0].probe.type`: one of http, tcp, exec, shell"]);
  });

  it("refuses anchors and oversized documents", () => {
    expect(parseYaml("a: &x 1\nb: *x\n").errors[0]).toMatch(/anchors/);
    expect(parseYaml("#".repeat(300 * 1024)).errors[0]).toMatch(/larger than 256 KB/);
  });

  it("reports a YAML syntax error on one line", () => {
    const r = parseYaml("startup: [\n");
    expect(r.draft).toBeUndefined();
    expect(r.errors).toHaveLength(1);
    expect(r.errors[0]).not.toContain("\n");
  });
});

describe("helpers", () => {
  it("numbers duplicate names", () => {
    expect(uniqueName([{ name: "http" }, { name: "http-2" }], "http")).toBe("http-3");
    expect(presetCheck([{ ...httpCheck("http"), key: "k" }], "http").name).toBe("http-2");
  });

  it("maps a Docker healthcheck to a liveness script with a shorter timeout", () => {
    const c = legacyCheck([], { command: "true", interval_secs: 0, timeout_secs: 0, retries: 0, start_period_secs: 7 });
    expect(c.probe).toEqual({ type: "shell", interpreter: "sh", script: "true", expected_exit_codes: [0] });
    expect([c.period_secs, c.timeout_secs, c.failure_threshold, c.initial_delay_secs]).toEqual([30, 29, 3, 7]);
  });

  it("diffs policies by check name", () => {
    const before: HealthPolicy = { readiness: [httpCheck("a"), httpCheck("b")] };
    const after: HealthPolicy = { default_checks: false, readiness: [httpCheck("a", 81), httpCheck("c")] };
    expect(diff(before, after)).toEqual([
      { purpose: "defaults", name: "off", change: "changed" },
      { purpose: "readiness", name: "a", change: "changed" },
      { purpose: "readiness", name: "c", change: "added" },
      { purpose: "readiness", name: "b", change: "removed" },
    ]);
  });

  it("knows which policies run code and which hosts are remote", () => {
    expect(runsCode({ liveness: [httpCheck("h")] })).toBe(false);
    expect(runsCode(toPolicy(toDraft({ startup: [{ ...httpCheck("e"), probe: { type: "exec", argv: ["true"], expected_exit_codes: [0] } }] })))).toBe(true);
    for (const h of ["", "localhost", "127.0.0.1", "[::1]", " LOCALHOST "]) expect(isRemoteHost(h), h).toBe(false);
    for (const h of ["db", "192.0.2.10", "example.com"]) expect(isRemoteHost(h), h).toBe(true);
  });
});
