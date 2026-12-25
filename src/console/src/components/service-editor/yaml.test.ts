import { describe, expect, it } from "vitest";

import { emptyInput, SEALED } from "./sections";
import { fromComposeYaml, toComposeYaml } from "./yaml";

const full = () => ({
  ...emptyInput("container"),
  image: "nginx:1.27",
  command: "nginx -g daemon off;",
  user: "101",
  restart_policy: "on-failure" as const,
  restart_max_attempts: 5,
  ports: ["8080:80/tcp"],
  volumes: ["/srv/data:/data:ro"],
  env: [
    { key: "MODE", value: "prod", secret: false },
    { key: "DB_PASSWORD", value: null, secret: true },
  ],
  labels: [["team", "web"]] as [string, string][],
  read_only: true,
  stop_timeout_secs: 20,
  healthcheck: { command: "curl -f localhost", interval_secs: 15, timeout_secs: 3, retries: 4, start_period_secs: 5, start_interval_secs: 3 },
  cpu_millis: 1500,
  memory_mb: 512,
  log_max_mb: 10,
  tmpfs: [{ target: "/tmp", size_mb: 64 }],
  devices: [{ host: "/dev/fuse", container: "/dev/fuse", permissions: "rwm" }],
  ulimits: [{ name: "nofile", soft: 1024, hard: 4096 }],
  sysctls: [["net.core.somaxconn", "1024"]] as [string, string][],
});

describe("toComposeYaml", () => {
  it("writes only the image for an empty service", () => {
    const y = toComposeYaml({ ...emptyInput(), image: "redis:7" });
    expect(y).toBe("image: redis:7\nrestart: unless-stopped\n");
  });

  it("shows a stored secret as the sealed marker, never a value", () => {
    const y = toComposeYaml(full());
    expect(y).toContain(`DB_PASSWORD: ${SEALED}`);
    expect(y).toContain("restart: on-failure:5");
    expect(y).toContain("max-size: 10m");
    expect(y).toContain("cpus: '1.5'");
  });
});

describe("fromComposeYaml", () => {
  it("round-trips a full service", () => {
    const v = full();
    const back = fromComposeYaml(toComposeYaml(v), v);
    expect(back.image).toBe(v.image);
    expect(back.command).toBe(v.command);
    expect(back.restart_policy).toBe("on-failure");
    expect(back.restart_max_attempts).toBe(5);
    expect(back.ports).toEqual(v.ports);
    expect(back.volumes).toEqual(v.volumes);
    expect(back.env).toEqual(v.env);
    expect(back.labels).toEqual(v.labels);
    expect(back.read_only).toBe(true);
    expect(back.stop_timeout_secs).toBe(20);
    expect(back.healthcheck).toEqual(v.healthcheck);
    expect(back.cpu_millis).toBe(1500);
    expect(back.memory_mb).toBe(512);
    expect(back.log_max_mb).toBe(10);
    expect(back.tmpfs).toEqual(v.tmpfs);
    expect(back.devices).toEqual(v.devices);
    expect(back.ulimits).toEqual(v.ulimits);
    expect(back.sysctls).toEqual(v.sysctls);
  });

  it("keeps a sealed secret sealed and marks secret-looking new keys", () => {
    const base = full();
    const back = fromComposeYaml(`image: x\nenvironment:\n  DB_PASSWORD: ${SEALED}\n  API_TOKEN: abc\n  PLAIN: 1\n`, base);
    expect(back.env).toEqual([
      { key: "DB_PASSWORD", value: null, secret: true },
      { key: "API_TOKEN", value: "abc", secret: true },
      { key: "PLAIN", value: "1", secret: false },
    ]);
  });

  it("reads list-form environment and labels", () => {
    const back = fromComposeYaml("image: x\nenvironment:\n  - A=1\n  - B=x=y\nlabels:\n  - k=v\n", emptyInput());
    expect(back.env.map((e) => [e.key, e.value])).toEqual([
      ["A", "1"],
      ["B", "x=y"],
    ]);
    expect(back.labels).toEqual([["k", "v"]]);
  });

  it("parses durations and sizes in their units", () => {
    const back = fromComposeYaml("image: x\nstop_grace_period: 2m\ndeploy:\n  resources:\n    limits:\n      memory: 1g\nlogging:\n  options:\n    max-size: 2048k\n", emptyInput());
    expect(back.stop_timeout_secs).toBe(120);
    expect(back.memory_mb).toBe(1024);
    expect(back.log_max_mb).toBe(2);
  });

  it("defaults the restart policy and maps no to not restarting", () => {
    expect(fromComposeYaml("image: x\n", emptyInput()).restart_policy).toBe("unless-stopped");
    const no = fromComposeYaml("image: x\nrestart: \"no\"\n", emptyInput());
    expect(no.restart_policy).toBe("no");
    expect(no.restart).toBe(false);
  });

  it("refuses unknown keys, bad restart values and non-mappings", () => {
    expect(() => fromComposeYaml("image: x\nprivileged: true\n", emptyInput())).toThrow("Not supported: privileged");
    expect(() => fromComposeYaml("image: x\nrestart: sometimes\n", emptyInput())).toThrow(/restart/);
    expect(() => fromComposeYaml("- a\n- b\n", emptyInput())).toThrow(/mapping/);
    expect(() => fromComposeYaml("", emptyInput())).toThrow(/mapping/);
  });
});
