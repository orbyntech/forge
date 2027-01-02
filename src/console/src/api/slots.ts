// The copies of a service that release rollouts put on its nodes.

export interface ReleaseSlot {
  service_id: string;
  server_id: string;
  slot: string;
  release_number: number;
  weight: number;
  state: string;
  ports: Record<string, number>;
  updated_at: number;
}

const str = (v: unknown) => (typeof v === "string" ? v : "");
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);

/** Normalizes a list of copies; anything else is an empty list. */
export const normSlots = (v: unknown): ReleaseSlot[] =>
  (Array.isArray(v) ? (v as (Partial<ReleaseSlot> | null)[]) : []).map((s) => ({
    service_id: str(s?.service_id),
    server_id: str(s?.server_id),
    slot: str(s?.slot),
    release_number: num(s?.release_number),
    weight: num(s?.weight),
    state: str(s?.state) || "unknown",
    ports: s?.ports && typeof s.ports === "object" ? s.ports : {},
    updated_at: num(s?.updated_at),
  }));
