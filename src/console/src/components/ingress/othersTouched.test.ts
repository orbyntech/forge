import { expect, it } from "vitest";

import { type IngressSpec, type LiveResponse, defaultNginx } from "../../api/ingress";
import { othersTouched } from "./othersTouched";

it("names the sites of others only for a custom block, and not all of them", () => {
  const ingress = (custom: string) => ({ edges: [{ server_id: "a" }, { server_id: "b" }, { server_id: "c" }], nginx: { ...defaultNginx(), custom } }) as unknown as IngressSpec;
  const sites = Array.from({ length: 10 }, (_, i) => `site-${i + 1}`);
  const live = { edges: { a: { state: { other_sites: sites } }, b: { state: { other_sites: [] } }, c: { state: null } } } as unknown as LiveResponse;
  const ask = (custom: string, l?: LiveResponse) => othersTouched(ingress(custom), l, (id) => `lab-${id}`);

  expect(ask("proxy_buffers 16 16k;", live)).toEqual([
    { edge: "lab-a", sites: "site-1, site-2, site-3, site-4, site-5 and 5 more" },
    { edge: "lab-c", sites: "not known yet" },
  ]);
  expect(ask(" \n", live)).toEqual([]);
  expect(ask("proxy_buffers 16 16k;")).toHaveLength(3);
});
