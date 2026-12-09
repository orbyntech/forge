// Zones and records on a PowerDNS node, through the node's helper
// (`POST /servers/{id}/dns`). Server: `sites::dns` in
// `src/forge/crates/apps/forge-server/src/api/sites.rs`.
import { useQuery } from "@tanstack/react-query";

import { post } from "./client";

const enc = encodeURIComponent;

/** A record set: every value of one name and type. */
export interface Rec {
  name: string;
  type: string;
  ttl: number;
  contents: string[];
}

/** A zone on the DNS node. */
export interface Zone {
  name: string;
  serial: number;
}

interface NodeResult<T> {
  status: "succeeded" | "failed" | "running";
  result?: T;
  error?: string;
}

/** Query keys of DNS zones and records, per node. */
export const dnsKeys = {
  zones: (node: string) => ["dns", node, "zones"] as const,
  records: (node: string, zone: string) => ["dns", node, "records", zone] as const,
};

/** Runs one DNS operation on a node; throws when it fails or does not finish. */
export async function dnsOp<T>(node: string, op: Record<string, unknown>): Promise<T> {
  const r = await post<NodeResult<T>>(`/api/v1/servers/${enc(node)}/dns`, op);
  if (r.status !== "succeeded") throw new Error(r.error ?? "DNS operation did not finish");
  return (r.result ?? true) as T;
}

// Loaded on demand and after changes (the refresh buttons), not polled.
const manual = { retry: false, refetchInterval: false, refetchOnWindowFocus: false } as const;

/** The zones on a PowerDNS node. */
export const useDnsZones = (node: string) =>
  useQuery({ queryKey: dnsKeys.zones(node), queryFn: () => dnsOp<Zone[]>(node, { op: "zones" }), enabled: !!node, ...manual });

/** The record sets of a zone. Keyed by node and zone, so a switch never shows the previous zone's records. */
export const useDnsRecords = (node: string, zone: string) =>
  useQuery({
    queryKey: dnsKeys.records(node, zone),
    queryFn: () => dnsOp<{ records?: Rec[] }>(node, { op: "records", zone }).then((r) => r?.records ?? []),
    enabled: !!node && !!zone,
    ...manual,
  });
