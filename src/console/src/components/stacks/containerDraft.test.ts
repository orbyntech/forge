import { describe, expect, it } from "vitest";

import { blankDraft, draftProblems, toContainerForm, type ContainerDraft } from "./containerDraft";

const draft = (p: Partial<ContainerDraft>): ContainerDraft => ({ ...blankDraft("node-1", "env-1"), ...p });

describe("draftProblems", () => {
  it("accepts an empty draft", () => {
    expect(draftProblems(draft({}))).toEqual([]);
  });

  it("reports each kind of mistake once", () => {
    const p = draftProblems(
      draft({
        name: "-bad",
        ports: [{ container: "0", host: "", protocol: "udp", public: false }],
        env: [{ key: "1X", value: "" }],
        volumes: [{ source: "data", target: "relative", read_only: false }],
        cpus: "0",
        memory: "1.5",
        expose: "http",
      }),
    );
    expect(p).toHaveLength(7);
  });

  it("accepts valid ports and a blank host port", () => {
    expect(draftProblems(draft({ ports: [{ container: "80", host: "", protocol: "tcp", public: true }], expose: "https" }))).toEqual([]);
  });
});

describe("toContainerForm", () => {
  it("trims, parses numbers and leaves empty values out", () => {
    const f = toContainerForm(
      draft({
        name: " web ",
        image: " nginx:1 ",
        ports: [{ container: "80", host: "8080", protocol: "tcp", public: false }],
        env: [
          { key: "A", value: "1" },
          { key: "", value: "dropped" },
        ],
        volumes: [{ source: " data ", target: " /srv ", read_only: true }],
        cpus: "0.5",
        memory: "256",
        hcTest: " curl -f localhost ",
        hcInterval: " ",
        labels: [{ key: "", value: "x" }],
      }),
    );
    expect(f).toEqual({
      name: "web",
      image: "nginx:1",
      command: undefined,
      entrypoint: undefined,
      ports: [{ container: 80, host: 8080, protocol: "tcp", public: false }],
      env: [{ key: "A", value: "1" }],
      volumes: [{ source: "data", target: "/srv", read_only: true }],
      restart: "unless-stopped",
      cpus: 0.5,
      memory_mb: 256,
      network: undefined,
      healthcheck: { test: "curl -f localhost", interval: "30s" },
      labels: undefined,
      expose: undefined,
    });
  });
});
