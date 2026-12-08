import { createHash } from "node:crypto";

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { baseName, decodeText, detectText, encodeText, joinPath, parentPath, uploadFile } from "./files";

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const UP = "/api/v1/servers/n1/files/uploads/u1";

interface Call {
  method: string;
  url: string;
  body?: unknown;
}

describe("uploadFile", () => {
  const data = new TextEncoder().encode("0123456789");
  const file = new Blob([data]);
  let calls: Call[];
  let put: (url: string, init: RequestInit) => Promise<Response>;
  let status: () => Response;

  beforeEach(() => {
    calls = [];
    put = async () => new Response(null, { status: 204 });
    status = () => json(200, { received: 0 });
    vi.stubGlobal("document", { cookie: "forge_csrf=t" });
    vi.stubGlobal(
      "fetch",
      vi.fn(async (url: string, init: RequestInit = {}) => {
        const method = init.method ?? "GET";
        calls.push({ method, url, body: typeof init.body === "string" ? JSON.parse(init.body) : undefined });
        if (method === "POST" && url.endsWith("/uploads")) return json(200, { id: "u1", chunk_size: 4, size: 10, parallel: 2 });
        if (method === "PUT") return put(url, init);
        if (method === "GET" && url === UP) return status();
        if (method === "POST" && url === `${UP}/commit`) return new Response(null, { status: 204 });
        if (method === "DELETE") return new Response(null, { status: 204 });
        return json(404, { title: "not_found" });
      }),
    );
  });
  afterEach(() => vi.unstubAllGlobals());

  it("sends every chunk at its offset and commits the file's SHA-256", async () => {
    const progress: number[] = [];
    await uploadFile("n1", "r", "/a.txt", file, "never", (sent) => progress.push(sent), new AbortController().signal);
    expect(calls[0]).toEqual({ method: "POST", url: "/api/v1/servers/n1/files/uploads", body: { root: "r", path: "/a.txt", size: 10, overwrite: "never" } });
    expect(calls.filter((c) => c.method === "PUT").map((c) => c.url)).toEqual([`${UP}?offset=0`, `${UP}?offset=4`, `${UP}?offset=8`]);
    expect(calls.at(-1)).toEqual({ method: "POST", url: `${UP}/commit`, body: { sha256: createHash("sha256").update(data).digest("hex") } });
    expect(progress.at(-1)).toBe(10);
  });

  it("asks how far the upload got after a failed chunk, and resumes", async () => {
    let failed = false;
    put = async (url) => {
      if (url.endsWith("offset=4") && !failed) {
        failed = true;
        throw new TypeError("network");
      }
      return new Response(null, { status: 204 });
    };
    status = () => json(200, { received: 8 });
    await uploadFile("n1", "r", "/a.txt", file, "always", () => undefined, new AbortController().signal);
    expect(calls.some((c) => c.method === "GET" && c.url === UP)).toBe(true);
    expect(calls.filter((c) => c.method === "PUT" && c.url.endsWith("offset=4"))).toHaveLength(1);
    expect(calls.at(-1)?.url).toBe(`${UP}/commit`);
  });

  it("stops on a client error and cancels the upload on the server", async () => {
    put = async () => json(413, { title: "too_large", detail: "The file is too large." });
    await expect(uploadFile("n1", "r", "/a.txt", file, "never", () => undefined, new AbortController().signal)).rejects.toMatchObject({ status: 413, code: "too_large" });
    expect(calls.some((c) => c.method === "DELETE" && c.url === UP)).toBe(true);
    expect(calls.some((c) => c.url.endsWith("/commit"))).toBe(false);
  });

  it("gives up after four failed attempts on one chunk", async () => {
    put = async () => new Response(null, { status: 502 });
    await expect(uploadFile("n1", "r", "/a.txt", file, "never", () => undefined, new AbortController().signal)).rejects.toThrow("the upload could not continue");
    expect(calls.filter((c) => c.method === "PUT" && c.url.endsWith("offset=0"))).toHaveLength(4);
  });

  it("stops when cancelled", async () => {
    const ctl = new AbortController();
    ctl.abort();
    await expect(uploadFile("n1", "r", "/a.txt", file, "never", () => undefined, ctl.signal)).rejects.toMatchObject({ name: "AbortError" });
    expect(calls.some((c) => c.method === "DELETE")).toBe(true);
  });
});

describe("paths", () => {
  it("joins and splits public paths", () => {
    expect(joinPath("/", "a")).toBe("/a");
    expect(joinPath("/a", "b")).toBe("/a/b");
    expect(parentPath("/a/b")).toBe("/a");
    expect(parentPath("/a")).toBe("/");
    expect(baseName("/a/b/")).toBe("b");
    expect(baseName("/")).toBe("/");
  });
});

describe("text encodings", () => {
  it("detects BOMs, binary and Latin-1", () => {
    expect(detectText(new Uint8Array([0xef, 0xbb, 0xbf, 0x41]))).toEqual({ kind: "text", encoding: "utf-8", bom: true });
    expect(detectText(new Uint8Array([0xff, 0xfe, 0x41, 0]))).toEqual({ kind: "text", encoding: "utf-16le", bom: true });
    expect(detectText(new Uint8Array([0x41, 0, 0x42]))).toEqual({ kind: "binary" });
    expect(detectText(new TextEncoder().encode("plain text, ünïcode"))).toEqual({ kind: "text", encoding: "utf-8", bom: false });
    expect(detectText(new Uint8Array([0x63, 0x61, 0x66, 0xe9, 0x20, 0x20, 0x20, 0x20, 0x20]))).toEqual({ kind: "text", encoding: "latin1", bom: false });
  });

  it("round-trips text in each encoding, keeping the BOM", () => {
    for (const kind of [
      { kind: "text", encoding: "utf-8", bom: true },
      { kind: "text", encoding: "utf-8", bom: false },
      { kind: "text", encoding: "utf-16le", bom: true },
      { kind: "text", encoding: "utf-16be", bom: true },
      { kind: "text", encoding: "latin1", bom: false },
    ] as const) {
      const bytes = encodeText("café au lait", kind);
      expect(detectText(bytes), kind.encoding).toEqual(kind);
      expect(decodeText(bytes, kind), kind.encoding).toBe("café au lait");
    }
  });

  it("refuses characters Latin-1 cannot store", () => {
    expect(() => encodeText("€", { kind: "text", encoding: "latin1", bom: false })).toThrow(/Latin-1/);
  });
});
