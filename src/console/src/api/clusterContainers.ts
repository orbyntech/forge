// The containers of several nodes at once, for the cluster's Containers tab:
// each node's Docker `info` (has Docker?) and then its container list.

import { useQueries } from "@tanstack/react-query";

import { type ContainerSummary, type DockerInfo, containerCall } from "./hooks";
import { keys } from "./keys";

/** Docker `info` of each node, in the order given; never retried. */
export const useDockerInfos = (serverIds: string[]) =>
  useQueries({
    queries: serverIds.map((id) => ({
      queryKey: keys.containerQuery(id, "info"),
      queryFn: () => containerCall<DockerInfo>(id, { op: "info" }),
      retry: false,
      staleTime: 60_000,
    })),
  });

/** The container list of each node, in the order given, refreshed every 20 s. */
export const useContainerLists = (serverIds: string[]) =>
  useQueries({
    queries: serverIds.map((id) => ({
      queryKey: keys.containerQuery(id, "list"),
      queryFn: () => containerCall<ContainerSummary[]>(id, { op: "list" }),
      retry: false,
      staleTime: 10_000,
      refetchInterval: 20_000,
    })),
  });
