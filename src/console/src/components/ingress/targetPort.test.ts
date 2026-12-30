import { describe, expect, it } from "vitest";

import type { Service } from "../../api/types";
import { portProblem } from "./TargetEditor";

const service = (...ports: string[]) => ({ spec: { ports } }) as unknown as Pick<Service, "spec">;

describe("portProblem", () => {
  it("names the published port when a target uses another one", () => {
    expect(portProblem(service("8080:80"), 80)).toBe("not published; use 8080");
    expect(portProblem(service("127.0.0.1:8080:80/tcp", "8443:443"), 443)).toBe("not published; use 8080 or 8443");
  });

  it("says nothing about a published port, or when it cannot know", () => {
    expect(portProblem(service("8080:80"), 8080)).toBeUndefined();
    expect(portProblem(service(), 5000)).toBeUndefined();
    expect(portProblem(undefined, 80)).toBeUndefined();
    expect(portProblem(service("8080:80"), 0)).toBeUndefined();
  });
});
