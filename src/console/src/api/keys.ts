// Query keys shared across areas: the ones the live-events socket
// invalidates and many mutations refresh. Area-only keys stay in their
// module's `…Keys` object (`fleetKeys`, `ingressKeys`, `swarmKeys`, …).
// Invalidation matches by prefix, so `jobs` also refreshes every `["jobs", …]`.

/** Shared query keys. A function builds a key for one item; a constant is the prefix of all of them. */
export const keys = {
  jobs: ["jobs"] as const,
  jobAll: ["job"] as const,
  job: (id: string | undefined) => ["job", id] as const,
  stepsAll: ["steps"] as const,
  steps: (jobId: string | undefined) => ["steps", jobId] as const,
  servers: ["servers"] as const,
  serverAll: ["server"] as const,
  server: (id: string | undefined) => ["server", id] as const,
  clusters: ["clusters"] as const,
  clusterRoutingAll: ["cluster-routing"] as const,
  clusterRouting: (clusterId: string) => ["cluster-routing", clusterId] as const,
  stacks: ["stacks"] as const,
  stack: ["stack"] as const,
  services: ["services"] as const,
  serviceAny: ["service"] as const,
  installationsAll: ["installations"] as const,
  installations: (serverId: string | undefined) => ["installations", serverId ?? "all"] as const,
  installationUpdates: ["installations", "updates"] as const,
  onboardingNodes: ["onboarding-nodes"] as const,
  onboardingConsoleAll: ["onboarding-console"] as const,
  onboardingConsole: (q: string) => ["onboarding-console", q] as const,
};
