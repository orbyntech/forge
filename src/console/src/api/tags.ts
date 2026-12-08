// Tags on nodes, clusters, environments and services (`/tags`).
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, get } from "./client";
import { keys } from "./keys";

export type TagKind = "server" | "cluster" | "environment" | "service";

const enc = encodeURIComponent;

/** Query keys of tags. Everything of a kind sits under `["tags", kind]`. */
const tagKeys = {
  kind: (kind: TagKind) => ["tags", kind] as const,
  one: (kind: TagKind, id: string) => ["tags", kind, id] as const,
  inUse: (kind: TagKind) => ["tags", kind, "in-use"] as const,
};

/** One item's tags. */
export const useTags = (kind: TagKind, id: string) =>
  useQuery({
    queryKey: tagKeys.one(kind, id),
    queryFn: () => get<{ tags: string[] }>(`/api/v1/tags/${kind}/${enc(id)}`),
    enabled: !!id,
  });

/** Tags in use for a kind, as add suggestions. */
export const useTagSuggestions = (kind: TagKind, enabled: boolean) =>
  useQuery({
    queryKey: tagKeys.inUse(kind),
    queryFn: () => get<{ tag: string; count: number }[]>(`/api/v1/tags?kind=${kind}`),
    enabled,
    staleTime: 60_000,
  });

/** Replaces an item's tags; node lists show tags, so they refresh too. */
export function useSetTags(kind: TagKind, id: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (next: string[]) => api<{ tags: string[] }>("PUT", `/api/v1/tags/${kind}/${enc(id)}`, { tags: next }),
    onSuccess: (r) => {
      qc.setQueryData(tagKeys.one(kind, id), r);
      void qc.invalidateQueries({ queryKey: tagKeys.kind(kind) });
      void qc.invalidateQueries({ queryKey: keys.servers });
    },
  });
}
