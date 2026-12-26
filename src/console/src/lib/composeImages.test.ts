import { describe, expect, it } from "vitest";

import { literalImages, withImageTags } from "./composeImages";

const COMPOSE = `# image: not:this
x-note: 1
services:
  # the shop
  web:
    image: "localhost:5000/acme/shop:1.4"   # keep me
    command: |
      image: inside:script
    labels:
      image: a:label
  db:
    image: mariadb:11
  copy:
    image: 'mariadb:11'
  var:
    image: acme/api:\${TAG}
  whole:
    image: \${IMAGE}
  pinned:
    image: redis:7@sha256:abc
  bare:
    image: localhost:5000/acme/api
volumes:
  data:
    image: no:service
`;

describe("literalImages", () => {
  it("finds the written-out tags of services only", () => {
    expect(literalImages(COMPOSE).map((i) => [i.service, i.image])).toEqual([
      ["web", "localhost:5000/acme/shop:1.4"],
      ["db", "mariadb:11"],
      ["copy", "mariadb:11"],
    ]);
  });

  it("reads other indentation and line ends, and nothing from other text", () => {
    expect(literalImages("services:\r\n    a:\r\n        image: nginx:1.27\r\n")).toEqual([{ service: "a", image: "nginx:1.27", line: 2 }]);
    expect(literalImages("")).toEqual([]);
  });
});

describe("withImageTags", () => {
  const at = (service: string) => literalImages(COMPOSE).find((i) => i.service === service)!.line;

  it("changes one of two services with the same image", () => {
    expect(withImageTags(COMPOSE, { [at("copy")]: "12.1" })).toBe(COMPOSE.replace("'mariadb:11'", "'mariadb:12.1'"));
  });

  it("keeps quotes, comments, spacing and a registry's port", () => {
    expect(withImageTags(COMPOSE, { [at("web")]: "2.0-alpine" })).toBe(COMPOSE.replace("shop:1.4", "shop:2.0-alpine"));
    expect(withImageTags("services:\r\n  a:\r\n    image: nginx:1\r\n", { 2: "2" })).toBe("services:\r\n  a:\r\n    image: nginx:2\r\n");
  });

  it("returns the text unchanged without a choice", () => {
    expect(withImageTags(COMPOSE, {})).toBe(COMPOSE);
  });
});
