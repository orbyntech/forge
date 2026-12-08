import type { ContainerSummary } from "../../../api/hooks";
import type { Site } from "../../../api/ingress";
import type {
  Cluster,
  Environment,
  PublishedPort,
  Role,
  Server,
  Service,
  ServiceInstance,
} from "../../../api/types";
import type { RowAction } from "../../ui";
import type { RuntimeRow } from "../../../api/containerRuntime";

/** Roles that grant `deploy` (start/stop/restart). The server enforces it; this only disables the menu items. */
export const DEPLOYERS: Role[] = [
  "platform_admin",
  "workspace_admin",
  "operator",
  "developer",
];

export type Kind = "container" | "system";

export type KindFilter = "all" | Kind;

export const kindOf = (a: Service): Kind =>
  a.runtime === "container" || a.runtime === "compose-service"
    ? "container"
    : "system";

export interface Row {
  app: Service;
  inst: ServiceInstance;
  env?: Environment;
  cluster?: Cluster;
  kind: Kind;
}

export type Pending = { app: Service; action: "stop" | "restart" };

/** Shared context of the rows and cards. */
export interface Ctx {
  node: Server;
  host?: string;
  containers?: ContainerSummary[];
  names: Map<string, PublishedPort[]>;
  /** The node's mesh IP, from local names. */
  mesh?: string;
  sites: Site[];
  canDeploy: boolean;
  busy?: string;
  actionsFor: (r: Row) => RowAction[];
  /** Addresses and CPU/memory per container name, from one batched call per node. */
  runtime: Map<string, RuntimeRow>;
}
