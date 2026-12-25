import { describe, expect, it } from "vitest";

import type { Service } from "../../api/types";
import { VOL_RE, containerNameOf, looksSecret, outsideHome, parseDotenv, serviceUser } from "./sections";

describe("parseDotenv", () => {
  it("reads KEY=value lines, export prefixes and quotes", () => {
    const text = ["# comment", "", "A=1", "export B = two", 'C="quoted value"', "D='single'", "E=", "F=a=b", "  G=spaced  "].join("\n");
    expect(parseDotenv(text)).toEqual([
      { key: "A", value: "1" },
      { key: "B", value: "two" },
      { key: "C", value: "quoted value" },
      { key: "D", value: "single" },
      { key: "E", value: "" },
      { key: "F", value: "a=b" },
      { key: "G", value: "spaced" },
    ]);
  });

  it("skips lines that are not assignments and handles CRLF", () => {
    expect(parseDotenv("1BAD=x\r\nnot a line\r\nOK=yes\r\n")).toEqual([{ key: "OK", value: "yes" }]);
  });

  it("keeps a lone quote as part of the value", () => {
    expect(parseDotenv('A="open')).toEqual([{ key: "A", value: '"open' }]);
  });
});

describe("looksSecret", () => {
  it("matches the secret markers", () => {
    for (const k of ["DB_PASSWORD", "api_token", "PRIVATE_KEY", "PASS", "SMTP_PASS", "aws_secret"]) expect(looksSecret(k), k).toBe(true);
    for (const k of ["MODE", "PASSENGER", "PORT", "HOST"]) expect(looksSecret(k), k).toBe(false);
  });
});

describe("serviceUser", () => {
  it("is environment-service, shortened with a hash marker past 32 characters", () => {
    expect(serviceUser("prod", "web")).toBe("prod-web");
    expect(serviceUser("production-europe", "payments-gateway")).toBe("production-europe-payment-<hash>");
  });
});

describe("containerNameOf", () => {
  const rustfs = { name: "rustfs", spec: { environment: "platform-production" } } as unknown as Service;

  it("is the original name until the first deploy of an adopted service", () => {
    expect(containerNameOf({ ...rustfs, adopted_from: "rustfs-old" })).toBe("rustfs-old");
    expect(containerNameOf({ ...rustfs, adopted_from: null })).toBe("forge-app-platform-production-rustfs");
  });

  it("falls back to the environment's name", () => {
    expect(containerNameOf({ name: "api", spec: {} } as unknown as Service, "prod")).toBe("forge-app-prod-api");
  });
});

describe("volumes", () => {
  const home = "/srv/forge/apps/staging/shop";

  it("takes host folders and named volumes", () => {
    for (const v of ["/srv/data:/data", "/srv/data:/data:ro", "shop-data:/data", "pg_data.1:/var/lib/postgresql/data:rw"]) expect(VOL_RE.test(v), v).toBe(true);
    for (const v of ["", "/data", "./data:/data", "-x:/data", "data:data", "data:/data:z", "a b:/data", `${"v".repeat(65)}:/data`]) expect(VOL_RE.test(v), v).toBe(false);
  });

  it("only host folders outside the home folder need a privilege", () => {
    expect(outsideHome("/opt/app:/data", home)).toBe(true);
    for (const v of ["shop-data:/data", `${home}:/data`, `${home}/data:/data`, "/opt/app"]) expect(outsideHome(v, home), v).toBe(false);
  });
});
