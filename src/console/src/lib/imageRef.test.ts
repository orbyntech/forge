import { describe, expect, it } from "vitest";

import type { DockerImage } from "../api/dockerResources";
import { imageOf, splitImage, tagOf, withTag } from "./imageRef";

const HEX = "0123456789ab".repeat(6).slice(0, 64);
const image = (id: string, p: Partial<DockerImage>): DockerImage => ({ id, full_id: `sha256:${id}`, tags: [], digests: [], used_by: [], dangling: false, ...p });

describe("splitImage", () => {
  it("separates the registry from the name and tag", () => {
    expect(splitImage("ghcr.io/acme/work/api:1.4")).toEqual({ path: "ghcr.io/acme/work", name: "api:1.4" });
    expect(splitImage("redis:7")).toEqual({ path: "", name: "redis:7" });
    expect(splitImage("localhost:5000/api")).toEqual({ path: "localhost:5000", name: "api" });
  });

  it("shortens a digest", () => {
    expect(splitImage(`acme/api:1@sha256:${HEX}`)).toEqual({ path: "acme", name: `api:1@sha256:${HEX.slice(0, 12)}` });
  });
});

describe("imageOf", () => {
  const old = image("aaaaaaaaaaaa", { used_by: ["web"], dangling: true });
  const now = image("bbbbbbbbbbbb", { tags: ["acme/api:1", "redis:latest"] });

  it("prefers the image the container uses over one that took its tag", () => {
    expect(imageOf([now, old], "web", "acme/api:1")).toBe(old);
    expect(imageOf([now, old], "other", "acme/api:1")).toBe(now);
  });

  it("knows a missing tag and a bare id", () => {
    expect(imageOf([now], "c", "redis")).toBe(now);
    expect(imageOf([now], "c", "sha256:bbbbbbbbbbbbcccc")).toBe(now);
    expect(imageOf([now], "c", "nginx")).toBeUndefined();
  });
});

describe("withTag", () => {
  it("replaces only the tag", () => {
    expect(withTag("postgres:17-alpine", "18-alpine")).toBe("postgres:18-alpine");
    expect(withTag("postgres", "18")).toBe("postgres:18");
    expect(withTag("localhost:5000/acme/api", "2")).toBe("localhost:5000/acme/api:2");
    expect(withTag("localhost:5000/acme/api:1", "2")).toBe("localhost:5000/acme/api:2");
    expect(withTag(`redis:7@sha256:${HEX}`, "8")).toBe("redis:8");
  });

  it("reads the tag", () => {
    expect(tagOf("localhost:5000/api")).toBe("");
    expect(tagOf(`localhost:5000/api:1.4@sha256:${HEX}`)).toBe("1.4");
    expect(tagOf("redis")).toBe("");
  });
});
