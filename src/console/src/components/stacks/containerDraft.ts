// The New container form as one draft object: its checks and the
// `ContainerForm` body it becomes. Pure, so it is unit-tested.
import type { ContainerForm } from "../../api/stacks";

/** Stack and container names: letters, digits, `.`, `_` and `-`, starting with a letter or digit. */
export const NAME = /^[A-Za-z0-9][A-Za-z0-9_.-]{0,62}$/;
/** Environment variable names. */
const KEY = /^[A-Za-z_][A-Za-z0-9_]*$/;

/** A port row as typed. */
export interface PortRow {
  container: string;
  host: string;
  protocol: "tcp" | "udp";
  public: boolean;
}

/** A key/value row (environment variables, labels). */
export interface KV {
  key: string;
  value: string;
}

/** A volume row as typed. */
export interface VolRow {
  source: string;
  target: string;
  read_only: boolean;
}

/** Every field of the form, as typed. */
export interface ContainerDraft {
  serverId: string;
  ns: string;
  name: string;
  image: string;
  command: string;
  entrypoint: string;
  ports: PortRow[];
  env: KV[];
  volumes: VolRow[];
  labels: KV[];
  restart: ContainerForm["restart"];
  cpus: string;
  memory: string;
  network: string;
  hcTest: string;
  hcInterval: string;
  expose: "" | "http" | "https";
  dir: string;
  start: boolean;
}

/** An empty form on this node and environment (either may be empty). */
export const blankDraft = (serverId: string, ns: string): ContainerDraft => ({
  serverId,
  ns,
  name: "",
  image: "",
  command: "",
  entrypoint: "",
  ports: [],
  env: [],
  volumes: [],
  labels: [],
  restart: "unless-stopped",
  cpus: "",
  memory: "",
  network: "",
  hcTest: "",
  hcInterval: "30s",
  expose: "",
  dir: "",
  start: true,
});

/** What is wrong with the typed values, one sentence each. */
export function draftProblems(d: ContainerDraft): string[] {
  const { name, ports, env, volumes, cpus, memory, expose } = d;
  const problems: string[] = [];
  if (name && !NAME.test(name)) problems.push("Name: letters, digits, '.', '_' and '-', starting with a letter or digit.");
  if (ports.some((p) => !/^\d+$/.test(p.container) || Number(p.container) < 1 || Number(p.container) > 65535 || (p.host !== "" && (!/^\d+$/.test(p.host) || Number(p.host) > 65535))))
    problems.push("Ports must be numbers from 1 to 65535.");
  if (env.some((e) => !KEY.test(e.key))) problems.push("Environment keys: letters, digits and _, not starting with a digit.");
  if (volumes.some((v) => !v.source.trim() || !v.target.startsWith("/"))) problems.push("Volumes need a source and an absolute target path.");
  if (cpus && !(Number(cpus) > 0)) problems.push("CPUs must be a positive number.");
  if (memory && !(Number.isInteger(Number(memory)) && Number(memory) > 0)) problems.push("Memory must be a whole number of MiB.");
  if (expose && !ports.some((p) => p.protocol === "tcp")) problems.push("Expose via Nginx needs a TCP port.");

  return problems;
}

/** The request's container: trimmed, numbers parsed, empty optional values left out. */
export function toContainerForm(d: ContainerDraft): ContainerForm {
  const { name, image, command, entrypoint, ports, env, volumes, restart, cpus, memory, network, hcTest, hcInterval, labels, expose } = d;
  return {
    name: name.trim(),
    image: image.trim(),
    command: command.trim() || undefined,
    entrypoint: entrypoint.trim() || undefined,
    ports: ports.map((p) => ({ container: Number(p.container), host: p.host ? Number(p.host) : undefined, protocol: p.protocol, public: p.public })),
    env: env.filter((e) => e.key).map((e) => ({ key: e.key, value: e.value })),
    volumes: volumes.map((v) => ({ source: v.source.trim(), target: v.target.trim(), read_only: v.read_only })),
    restart,
    cpus: cpus ? Number(cpus) : undefined,
    memory_mb: memory ? Number(memory) : undefined,
    network: network.trim() || undefined,
    healthcheck: hcTest.trim() ? { test: hcTest.trim(), interval: hcInterval.trim() || "30s" } : undefined,
    labels: labels.some((l) => l.key) ? Object.fromEntries(labels.filter((l) => l.key).map((l) => [l.key, l.value])) : undefined,
    expose: expose || undefined,
  };
}
