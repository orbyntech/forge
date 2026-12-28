import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { api, ApiError, getText, post, setStepUpHandler } from "./client";

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const stepUp = () => json(403, { title: "step_up_required", detail: "Verify a code to continue." });

describe("api", () => {
  const fetchMock = vi.fn<typeof fetch>();
  beforeEach(() => {
    vi.stubGlobal("fetch", fetchMock);
    vi.stubGlobal("document", { cookie: "theme=dark; forge_csrf=tok123" });
  });
  afterEach(() => {
    fetchMock.mockReset();
    setStepUpHandler(undefined);
    vi.unstubAllGlobals();
  });

  it("sends the CSRF cookie on mutations only, with same-origin credentials", async () => {
    fetchMock.mockResolvedValue(json(200, { ok: true }));
    await post("/api/v1/x", { a: 1 });
    await api("GET", "/api/v1/y");
    const [, postInit] = fetchMock.mock.calls[0]!;
    const [, getInit] = fetchMock.mock.calls[1]!;
    expect(postInit?.credentials).toBe("same-origin");
    expect((postInit?.headers as Record<string, string>)["X-CSRF-Token"]).toBe("tok123");
    expect(postInit?.body).toBe('{"a":1}');
    expect((getInit?.headers as Record<string, string>)["X-CSRF-Token"]).toBeUndefined();
  });

  it("returns undefined on 204 and throws problem details on errors", async () => {
    fetchMock.mockResolvedValueOnce(new Response(null, { status: 204 }));
    expect(await api("DELETE", "/api/v1/z")).toBeUndefined();
    fetchMock.mockResolvedValueOnce(json(409, { title: "conflict", detail: "It changed." }));
    const e = await api("POST", "/api/v1/z").catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ApiError);
    expect(e).toMatchObject({ status: 409, code: "conflict", message: "It changed." });
  });

  it("retries once after a successful step-up", async () => {
    const handler = vi.fn(async () => true);
    setStepUpHandler(handler);
    fetchMock.mockResolvedValueOnce(stepUp()).mockResolvedValueOnce(json(200, { done: 1 }));
    expect(await post("/api/v1/danger")).toEqual({ done: 1 });
    expect(handler).toHaveBeenCalledWith("Verify a code to continue.");
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("reads a file as it is, asks for the second factor once, and reads a refusal as JSON", async () => {
    setStepUpHandler(async () => true);
    fetchMock.mockResolvedValueOnce(stepUp()).mockResolvedValueOnce(new Response('{"version":2}\n[0.1,"o","hi"]\n'));
    expect(await getText("/api/v1/file", "application/x-asciicast")).toBe('{"version":2}\n[0.1,"o","hi"]\n');
    expect(fetchMock).toHaveBeenCalledTimes(2);
    fetchMock.mockResolvedValueOnce(json(409, { title: "conflict", detail: "the file of this recording was changed" }));
    await expect(getText("/api/v1/file", "application/x-asciicast")).rejects.toMatchObject({ status: 409, message: "the file of this recording was changed" });
  });

  it("does not retry a second time or after a cancelled step-up", async () => {
    setStepUpHandler(async () => true);
    fetchMock.mockResolvedValueOnce(stepUp()).mockResolvedValueOnce(stepUp());
    await expect(post("/api/v1/danger")).rejects.toMatchObject({ status: 403, code: "step_up_required" });
    expect(fetchMock).toHaveBeenCalledTimes(2);

    fetchMock.mockReset();
    setStepUpHandler(async () => false);
    fetchMock.mockResolvedValueOnce(stepUp());
    await expect(post("/api/v1/danger")).rejects.toMatchObject({ status: 403 });
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});
