import { describe, expect, it } from "vitest";

import { subjectName } from "./alerts";

describe("subjectName", () => {
  it("names known subjects and health checks, and keeps an unknown id", () => {
    expect(subjectName("app.deploy.status")).toBe("Deployment status");
    expect(subjectName("tls.cert.state")).toBe("TLS certificate state");
    expect(subjectName("health.readiness.s3-ready")).toBe("Readiness check: s3-ready");
    expect(subjectName("node.gpu.percent")).toBe("node.gpu.percent");
  });
});
