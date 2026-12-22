import { describe, expect, it } from "vitest";

import { portsText } from "./stacks";

describe("portsText", () => {
  it("shows published ports once and exposed-only ports as not published", () => {
    const publishers = [
      { URL: "0.0.0.0", TargetPort: 80, PublishedPort: 8080, Protocol: "tcp" },
      { URL: "::", TargetPort: 80, PublishedPort: 8080, Protocol: "tcp" },
      { URL: "", TargetPort: 9000, PublishedPort: 0, Protocol: "tcp" },
      { URL: "127.0.0.1", TargetPort: 53, PublishedPort: 5353, Protocol: "udp" },
    ];
    expect(portsText(publishers)).toBe("0.0.0.0:8080→80/tcp, 9000/tcp (not published), 127.0.0.1:5353→53/udp");
  });

  it("keeps strings and copes with missing data", () => {
    expect(portsText("0.0.0.0:80->80/tcp")).toBe("0.0.0.0:80->80/tcp");
    expect(portsText(null)).toBe("");
    expect(portsText([{}, null, { TargetPort: 443 }])).toBe("443/tcp (not published)");
  });
});
