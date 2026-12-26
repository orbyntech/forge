import { afterEach, describe, expect, it, vi } from "vitest";

import { fetchRecentEvents } from "./eventFeed";

const page = (from: number, n: number) => ({ events: Array.from({ length: n }, (_, i) => ({ type: "activity", id: `e${from - i}`, at: from - i, title: "Event" })) });

function answer(...replies: { status?: number; body: unknown }[]) {
  const urls: string[] = [];
  vi.stubGlobal("fetch", (url: string) => {
    urls.push(url);
    const r = replies[Math.min(urls.length, replies.length) - 1]!;
    return Promise.resolve(new Response(JSON.stringify(r.body), { status: r.status ?? 200 }));
  });
  return urls;
}

describe("fetchRecentEvents", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("reads one page when the browser holds nothing yet", async () => {
    const urls = answer({ body: page(1000, 200) });
    expect(await fetchRecentEvents(0, false)).toHaveLength(200);
    expect(urls).toEqual(["/api/v1/events/recent?limit=200"]);
  });

  it("reads older pages until they reach what the browser holds", async () => {
    const urls = answer({ body: page(1000, 200) }, { body: page(800, 200) });
    expect(await fetchRecentEvents(700, true)).toHaveLength(400);
    expect(urls).toEqual(["/api/v1/events/recent?limit=200&background=true", "/api/v1/events/recent?limit=200&before=802&background=true"]);
  });

  it("has no history on a server without the endpoint, and reports any other failure", async () => {
    answer({ status: 404, body: { title: "not_found" } });
    expect(await fetchRecentEvents(0, false)).toEqual([]);
    answer({ status: 500, body: { title: "internal", detail: "boom" } });
    await expect(fetchRecentEvents(0, false)).rejects.toThrow("boom");
  });
});
