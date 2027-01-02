import { NotFound } from "./NotFound";
import { RouteError } from "./RouteError";
import { createRootRoute, createRoute, createRouter, lazyRouteComponent, redirect } from "@tanstack/react-router";

import { csv, optOneOf, optPosInt, optStr, optText, toCsv } from "../lib/search";
import { LOG_RANGES, type LogRange, LOG_SOURCES } from "../api/logs";
import { Layout } from "./Layout";

// Each page is its own chunk so the initial bundle stays small. Routes are
// declared one by one so their literal paths stay typed for <Link to>.
const rootRoute = createRootRoute({ component: Layout });
const parent = () => rootRoute;

const overview = createRoute({ getParentRoute: parent, path: "/", component: lazyRouteComponent(() => import("../pages/Overview"), "Overview") });
/**
 * `/projects?q=`: the project list. `sel=project:<id>`, `env:<id>` or
 * `service:<id>` (links from before the redesign) redirect to that page.
 */
interface ProjectsSearch {
  sel?: string;
  q?: string;
}
const projects = createRoute({
  getParentRoute: parent,
  path: "/projects",
  component: lazyRouteComponent(() => import("../pages/Projects"), "Projects"),
  validateSearch: (s: Record<string, unknown>): ProjectsSearch => ({ sel: optStr(s.sel), q: optStr(s.q) }),
});
// Filters live in the URL so a filtered view can be shared: `?cluster=&project=&env=&q=&view=`.
const SERVICE_VIEWS = ["list", "env"] as const;
interface ServicesSearch {
  cluster?: string;
  project?: string;
  env?: string;
  q?: string;
  view?: (typeof SERVICE_VIEWS)[number];
}
const services = createRoute({
  getParentRoute: parent,
  path: "/services",
  validateSearch: (s: Record<string, unknown>): ServicesSearch => ({
    cluster: optStr(s.cluster),
    project: optStr(s.project),
    env: optStr(s.env),
    q: optStr(s.q),
    view: optOneOf(s.view, SERVICE_VIEWS),
  }),
  component: lazyRouteComponent(() => import("../pages/Services"), "Services"),
});
const APP_TABS = ["overview", "placement", "deployments", "health", "network", "yaml", "settings"] as const;
export type AppTab = (typeof APP_TABS)[number];
const service = createRoute({
  getParentRoute: parent,
  path: "/services/$serviceId",
  validateSearch: (s: Record<string, unknown>): { tab?: AppTab } => ({ tab: APP_TABS.find((t) => t === s.tab) }),
  component: lazyRouteComponent(() => import("../pages/ServiceDetail"), "ServiceDetail"),
});
export const INGRESS_VIEWS = ["list", "cluster"] as const;
export interface IngressSearch {
  cluster?: string;
  view?: (typeof INGRESS_VIEWS)[number];
  /** Routing tab filters: text, rule kind, edge node id, placement, TLS, status. */
  rq?: string;
  rkind?: (typeof ROUTE_KINDS)[number];
  redge?: string;
  rplace?: (typeof ROUTE_PLACES)[number];
  rtls?: (typeof ROUTE_TLS)[number];
  rstatus?: (typeof ROUTE_STATUS)[number];
}
export const ROUTE_KINDS = ["proxy", "balancer", "redirect", "static"] as const;
export const ROUTE_PLACES = ["nodes", "cluster"] as const;
export const ROUTE_TLS = ["on", "off"] as const;
export const ROUTE_STATUS = ["healthy", "degraded", "down"] as const;
const ingress = createRoute({
  getParentRoute: parent,
  path: "/ingress",
  validateSearch: (s: Record<string, unknown>): IngressSearch => ({
    cluster: optStr(s.cluster),
    view: optOneOf(s.view, INGRESS_VIEWS),
    rq: optStr(s.rq),
    rkind: optOneOf(s.rkind, ROUTE_KINDS),
    redge: optStr(s.redge),
    rplace: optOneOf(s.rplace, ROUTE_PLACES),
    rtls: optOneOf(s.rtls, ROUTE_TLS),
    rstatus: optOneOf(s.rstatus, ROUTE_STATUS),
  }),
  component: lazyRouteComponent(() => import("../pages/Ingress"), "Ingress"),
});
const dns = createRoute({ getParentRoute: parent, path: "/dns", component: lazyRouteComponent(() => import("../pages/Dns"), "Dns") });
const ALERT_TABS = ["alarms", "rules", "policies", "channels", "deliveries", "silences"] as const;
export type AlertTab = (typeof ALERT_TABS)[number];
const ALARM_INTENTS = ["take", "silence"] as const;
/** What a link in an alert email asks for. Opening it changes nothing: the alarm asks first. */
export type AlarmIntent = (typeof ALARM_INTENTS)[number];
const alerts = createRoute({
  getParentRoute: parent,
  path: "/alerts",
  // `?alarm=<id>` is the link in notification messages: it opens that alarm.
  // `&do=take` and `&do=silence` come from the buttons in alert emails.
  // `?silence=<id>` opens a silence (links from alarms and deliveries).
  validateSearch: (s: Record<string, unknown>): { tab?: AlertTab; alarm?: string; silence?: string; do?: AlarmIntent } => ({
    tab: ALERT_TABS.find((t) => t === s.tab),
    alarm: typeof s.alarm === "string" && s.alarm ? s.alarm : undefined,
    silence: typeof s.silence === "string" && s.silence ? s.silence : undefined,
    do: optOneOf(s.do, ALARM_INTENTS),
  }),
  component: lazyRouteComponent(() => import("../pages/Alerts"), "Alerts"),
});
// `/logs?services=<appId>,..&nodes=<appId>:<serverId>,..&levels=Error,Warning&q=<text>`: the filter
// lives in the URL so links work.
const LOG_SOURCE_VALUES = LOG_SOURCES;
/**
 * `services`: service ids; `nodes`: single placements as `<serviceId>:<nodeId>`;
 * `node`: node ids (any event from them); `container`: name or id prefix;
 * `stack`; `source`: `ingest`, `container`, `journal`, `file`, `syslog` or `gelf`.
 */
export interface LogsSearch {
  services?: string;
  nodes?: string;
  node?: string;
  container?: string;
  stack?: string;
  source?: (typeof LOG_SOURCE_VALUES)[number];
  levels?: string;
  q?: string;
  /** A window back from now, or `from` and `to` (epoch ms). */
  range?: LogRange;
  from?: number;
  to?: number;
}
const logs = createRoute({
  getParentRoute: parent,
  path: "/logs",
  validateSearch: (s: Record<string, unknown>): LogsSearch => ({
    services: optStr(s.services),
    nodes: optStr(s.nodes),
    node: optStr(s.node),
    container: optStr(s.container),
    stack: optStr(s.stack),
    source: optOneOf(s.source, LOG_SOURCE_VALUES),
    levels: optStr(s.levels),
    q: optText(s.q),
    range: optOneOf(s.range, LOG_RANGES),
    from: optPosInt(s.from),
    to: optPosInt(s.to),
  }),
  component: lazyRouteComponent(() => import("../pages/Logs"), "Logs"),
});
export const CLUSTER_VIEWS = ["list", "cards"] as const;
export const CLUSTER_STATES = ["all", "healthy", "degraded", "empty"] as const;
export interface ClustersSearch {
  q?: string;
  status?: (typeof CLUSTER_STATES)[number];
  view?: (typeof CLUSTER_VIEWS)[number];
}
const clusters = createRoute({
  getParentRoute: parent,
  path: "/clusters",
  validateSearch: (s: Record<string, unknown>): ClustersSearch => ({ q: optStr(s.q), status: optOneOf(s.status, CLUSTER_STATES), view: optOneOf(s.view, CLUSTER_VIEWS) }),
  component: lazyRouteComponent(() => import("../pages/Clusters"), "Clusters"),
});
// `overview` is the old name of `topology` (kept so old links open).
export const CLUSTER_TABS = ["topology", "groups", "nodes", "services", "scheduling", "network", "containers", "swarm", "migrate", "settings", "overview"] as const;
export type ClusterTab = (typeof CLUSTER_TABS)[number];
/** Sub-sections of a cluster's Swarm tab (`?section=`). */
export const SWARM_SECTIONS = ["overview", "nodes", "stacks", "objects", "networks", "volumes"] as const;
export type SwarmSection = (typeof SWARM_SECTIONS)[number];
const cluster = createRoute({
  getParentRoute: parent,
  path: "/clusters/$clusterId",
  validateSearch: (s: Record<string, unknown>): { tab?: ClusterTab; section?: SwarmSection } => ({ tab: optOneOf(s.tab, CLUSTER_TABS), section: optOneOf(s.section, SWARM_SECTIONS) }),
  component: lazyRouteComponent(() => import("../pages/ClusterDetail"), "ClusterDetail"),
});
// The former per-cluster pages are filters and tabs now.
const clusterOld = createRoute({
  getParentRoute: parent,
  path: "/clusters/$clusterId/$section",
  beforeLoad: ({ params }) => {
    const id = params.clusterId;
    if (params.section === "nodes") throw redirect({ to: "/nodes", search: { cluster: id }, replace: true });
    if (params.section === "services") throw redirect({ to: "/services", search: { cluster: id }, replace: true });
    if (params.section === "ingress") throw redirect({ to: "/ingress", search: { cluster: id }, replace: true });
    const tab = params.section === "network" ? "network" : params.section === "containers" ? "containers" : undefined;
    throw redirect({ to: "/clusters/$clusterId", params: { clusterId: id }, search: { tab }, replace: true });
  },
});
const clusterOldEnv = createRoute({
  getParentRoute: parent,
  path: "/clusters/$clusterId/services/$envId",
  beforeLoad: ({ params }) => {
    throw redirect({ to: "/services", search: { cluster: params.clusterId, env: params.envId, view: "env" }, replace: true });
  },
});
export const NODE_STATES = ["active", "disconnected", "inactive", "all"] as const;
type NodeState = (typeof NODE_STATES)[number];
export const NODE_VIEWS = ["list", "cluster"] as const;
export interface NodesSearch {
  /** Cluster id, or `none` for nodes in no cluster. */
  cluster?: string;
  role?: "control" | "worker";
  os?: string;
  /** Comma-separated tags (AND); tags never contain commas. */
  tag?: string;
  status?: NodeState;
  q?: string;
  view?: (typeof NODE_VIEWS)[number];
}
const nodes = createRoute({
  getParentRoute: parent,
  path: "/nodes",
  validateSearch: (s: Record<string, unknown>): NodesSearch => ({
    cluster: optStr(s.cluster),
    role: optOneOf(s.role, ["control", "worker"] as const),
    os: optStr(s.os),
    tag: toCsv(csv(s.tag)),
    status: optOneOf(s.status, NODE_STATES),
    q: optStr(s.q),
    view: optOneOf(s.view, NODE_VIEWS),
  }),
  component: lazyRouteComponent(() => import("../pages/Nodes"), "Nodes"),
});
const addNode = createRoute({ getParentRoute: parent, path: "/nodes/add", component: lazyRouteComponent(() => import("../pages/AddNode"), "AddNode") });
// `terminal` and `details` are old names of `settings` (kept so old links open).
const NODE_TABS = ["overview", "networks", "services", "containers", "processes", "packages", "files", "credentials", "settings", "terminal", "details"] as const;
export type NodeTab = (typeof NODE_TABS)[number];
export const DOCKER_TABS = ["containers", "images", "volumes", "networks", "events", "disk"] as const;
export type DockerTab = (typeof DOCKER_TABS)[number];
const node = createRoute({
  getParentRoute: parent,
  path: "/nodes/$nodeId",
  validateSearch: (s: Record<string, unknown>): { tab?: (typeof NODE_TABS)[number]; root?: string; docker?: DockerTab } => ({
    tab: NODE_TABS.find((t) => t === s.tab),
    // Docker tab: which sub-tab (containers when absent).
    docker: DOCKER_TABS.find((t) => t === s.docker),
    // Files tab: open this file root (id) first.
    root: typeof s.root === "string" && s.root ? s.root : undefined,
  }),
  component: lazyRouteComponent(() => import("../pages/NodeDetail"), "NodeDetail"),
});
const CONTAINER_TABS = ["overview", "logs", "environment", "labels"] as const;
export type ContainerTab = (typeof CONTAINER_TABS)[number];
// One Docker container on a node; `containerId` is a Docker id or name.
const containerDetail = createRoute({
  getParentRoute: parent,
  path: "/nodes/$nodeId/containers/$containerId",
  validateSearch: (s: Record<string, unknown>): { tab?: ContainerTab } => ({ tab: CONTAINER_TABS.find((t) => t === s.tab) }),
  component: lazyRouteComponent(() => import("../pages/ContainerDetail"), "ContainerDetail"),
});
const terminal = createRoute({
  getParentRoute: parent,
  path: "/terminal",
  validateSearch: (s: Record<string, unknown>): { node?: string; login?: string } => ({
    node: typeof s.node === "string" ? s.node : undefined,
    login: typeof s.login === "string" ? s.login : undefined,
  }),
  component: lazyRouteComponent(() => import("../pages/Terminal"), "TerminalPage"),
});
const str = (v: unknown) => (typeof v === "string" ? v : "");
const popout = createRoute({
  getParentRoute: parent,
  path: "/popout/terminal",
  validateSearch: (s: Record<string, unknown>) => ({ key: str(s.key), node: str(s.node), login: str(s.login), host: str(s.host), role: str(s.role), container: str(s.container), cname: str(s.cname) }),
  component: lazyRouteComponent(() => import("../pages/TerminalPopout"), "TerminalPopout"),
});
const apps = createRoute({
  getParentRoute: parent,
  path: "/app-store",
  validateSearch: (s: Record<string, unknown>): { node?: string } => ({ node: typeof s.node === "string" ? s.node : undefined }),
  component: lazyRouteComponent(() => import("../pages/AppStore"), "AppStore"),
});
const packageDetail = createRoute({ getParentRoute: parent, path: "/app-store/$packageId", component: lazyRouteComponent(() => import("../pages/PackageDetail"), "PackageDetail") });
export const INSTALLED_VIEWS = ["list", "nodes"] as const;
export const INSTALLED_STATES = ["all", "installed", "busy", "failed"] as const;
export interface InstalledSearch {
  node?: string;
  status?: (typeof INSTALLED_STATES)[number];
  q?: string;
  view?: (typeof INSTALLED_VIEWS)[number];
}
const installed = createRoute({
  getParentRoute: parent,
  path: "/apps-installed",
  validateSearch: (s: Record<string, unknown>): InstalledSearch => ({
    node: optStr(s.node),
    status: optOneOf(s.status, INSTALLED_STATES),
    q: optStr(s.q),
    view: optOneOf(s.view, INSTALLED_VIEWS),
  }),
  component: lazyRouteComponent(() => import("../pages/Installed"), "Installed"),
});
export interface UpdatesSearch {
  show?: "all";
  /** Comma-separated update kinds (patch, minor, …). */
  kind?: string;
  node?: string;
  q?: string;
}
const updates = createRoute({
  getParentRoute: parent,
  path: "/apps-updates",
  validateSearch: (s: Record<string, unknown>): UpdatesSearch => ({ show: s.show === "all" ? "all" : undefined, kind: toCsv(csv(s.kind)), node: optStr(s.node), q: optStr(s.q) }),
  component: lazyRouteComponent(() => import("../pages/Updates"), "Updates"),
});
const ingressEndpoint = createRoute({ getParentRoute: parent, path: "/ingress/endpoints/$siteId", component: lazyRouteComponent(() => import("../pages/IngressEndpoint"), "IngressEndpoint") });
const jobs = createRoute({ getParentRoute: parent, path: "/jobs", validateSearch: (s: Record<string, unknown>): { id?: string } => ({ id: optStr(s.id) }), component: lazyRouteComponent(() => import("../pages/Jobs"), "Jobs") });
/** `/audit` filters; parsed into an `AuditFilter` by `parseAuditSearch`. */
export interface AuditSearch {
  q?: string;
  /** Comma-separated action prefixes. */
  action?: string;
  actor?: string;
  outcome?: string;
  /** A preset key (`1h`, `24h`, `7d`, `30d`) or `all`; absent with `since`/`until` for a custom window. */
  range?: string;
  since?: number;
  until?: number;
  /** Absent: the audit log. The filters below are for the command log's tabs (`parseCommandLogSearch`). */
  tab?: AuditTab;
  person?: string;
  node?: string;
  env?: string;
  kind?: string;
  /** One terminal: only its commands. */
  session?: string;
  started?: boolean;
  /** Sent commands: only those that failed, or whose result is not known. */
  failed?: boolean;
  /** Terminals and sent commands: only those of which something can be watched. */
  recording?: boolean;
}
const COMMAND_LOG_TABS = ["commands", "sent", "terminals"] as const;
export type AuditTab = (typeof COMMAND_LOG_TABS)[number];
const audit = createRoute({
  getParentRoute: parent,
  path: "/audit",
  validateSearch: (s: Record<string, unknown>): AuditSearch => ({
    q: optStr(s.q),
    action: optStr(s.action),
    actor: optStr(s.actor),
    outcome: optStr(s.outcome),
    range: optStr(s.range),
    since: optPosInt(s.since),
    until: optPosInt(s.until),
    tab: optOneOf(s.tab, COMMAND_LOG_TABS),
    person: optStr(s.person),
    node: optStr(s.node),
    env: optStr(s.env),
    kind: optStr(s.kind),
    session: optStr(s.session),
    started: s.started === true || undefined,
    failed: s.failed === true || undefined,
    recording: s.recording === true || undefined,
  }),
  component: lazyRouteComponent(() => import("../pages/Audit"), "Audit"),
});
// The former Members and Access pages are tabs of Team & access.
const members = createRoute({
  getParentRoute: parent,
  path: "/members",
  beforeLoad: () => {
    throw redirect({ to: "/team", search: { tab: "members" }, replace: true });
  },
});
const ACCESS_VIEWS = ["users", "groups", "roles"] as const;
const access = createRoute({
  getParentRoute: parent,
  path: "/access",
  beforeLoad: ({ search }) => {
    const s = search as Record<string, unknown>;
    throw redirect({ to: "/team", search: { tab: "access", view: ACCESS_VIEWS.find((v) => v === s.view), id: optStr(s.id) }, replace: true });
  },
});
const accessOld = createRoute({
  getParentRoute: parent,
  path: "/access/$rest",
  beforeLoad: ({ params }) => {
    throw redirect({ to: "/team", search: { tab: "access", view: params.rest === "groups" ? "groups" : params.rest === "roles" ? "roles" : "users" }, replace: true });
  },
});
const vault = createRoute({
  getParentRoute: parent,
  path: "/vault",
  beforeLoad: () => {
    throw redirect({ to: "/secrets", search: { tab: "vault" }, replace: true });
  },
});
const plugins = createRoute({ getParentRoute: parent, path: "/plugins", component: lazyRouteComponent(() => import("../pages/Plugins"), "Plugins") });
const stacks = createRoute({
  getParentRoute: parent,
  path: "/stacks",
  validateSearch: (s: Record<string, unknown>): { ns?: string; cluster?: string; kind?: string; q?: string } => ({
    ns: optStr(s.ns),
    cluster: optStr(s.cluster),
    kind: optStr(s.kind),
    q: optStr(s.q),
  }),
  component: lazyRouteComponent(() => import("../pages/Stacks"), "Stacks"),
});
const newStack = createRoute({
  getParentRoute: parent,
  path: "/stacks/new",
  validateSearch: (s: Record<string, unknown>): { node?: string; environment?: string; template?: string } => ({
    node: typeof s.node === "string" && s.node ? s.node : undefined,
    environment: typeof s.environment === "string" && s.environment ? s.environment : undefined,
    template: optStr(s.template),
  }),
  component: lazyRouteComponent(() => import("../pages/NewStack"), "NewStack"),
});
const newContainer = createRoute({
  getParentRoute: parent,
  path: "/stacks/new-container",
  validateSearch: (s: Record<string, unknown>): { node?: string; environment?: string } => ({
    node: typeof s.node === "string" && s.node ? s.node : undefined,
    environment: typeof s.environment === "string" && s.environment ? s.environment : undefined,
  }),
  component: lazyRouteComponent(() => import("../pages/NewContainer"), "NewContainer"),
});
const NEW_SERVICE_KINDS = ["container", "systemd"] as const;
const newService = createRoute({
  getParentRoute: parent,
  path: "/services/new",
  // `?environment=` preselects the environment, `?k=` the kind (step 2 then), `?cluster=` limits the environments.
  validateSearch: (s: Record<string, unknown>): { environment?: string; cluster?: string; k?: (typeof NEW_SERVICE_KINDS)[number] } => ({
    environment: typeof s.environment === "string" && s.environment ? s.environment : undefined,
    cluster: typeof s.cluster === "string" && s.cluster ? s.cluster : undefined,
    k: optOneOf(s.k, NEW_SERVICE_KINDS),
  }),
  component: lazyRouteComponent(() => import("../pages/NewService"), "NewService"),
});
const stackDetail = createRoute({ getParentRoute: parent, path: "/stacks/$stackId", component: lazyRouteComponent(() => import("../pages/StackDetail"), "StackDetail") });
// Consent for an MCP connector's sign-in (issue #6); rendered without the shell.
const connect = createRoute({
  getParentRoute: parent,
  path: "/connect",
  validateSearch: (s: Record<string, unknown>): { request: string } => ({ request: str(s.request) }),
  component: lazyRouteComponent(() => import("../pages/Connect"), "Connect"),
});
// Approval of a device sign-in (`forge auth login --device`); without the shell.
const device = createRoute({
  getParentRoute: parent,
  path: "/device",
  validateSearch: (s: Record<string, unknown>): { code: string } => ({ code: str(s.code) }),
  component: lazyRouteComponent(() => import("../pages/Device"), "Device"),
});
// Verifies a second factor for `forge auth step-up --browser`; without the shell.
const stepUp = createRoute({
  getParentRoute: parent,
  path: "/step-up",
  validateSearch: (s: Record<string, unknown>): { next: string } => ({ next: str(s.next) }),
  component: lazyRouteComponent(() => import("../pages/StepUp"), "StepUp"),
});
const APPROVAL_TABS = ["nodes", "break-glass", "connectors"] as const;
export type ApprovalTab = (typeof APPROVAL_TABS)[number];
// Requests of people on nodes (D-336), break-glass, and changes AI connectors
// asked for (issue #6). `?id=` opens one; without a tab it is a connector's.
const approvals = createRoute({
  getParentRoute: parent,
  path: "/approvals",
  validateSearch: (s: Record<string, unknown>): { tab?: ApprovalTab; id?: string } => ({ tab: optOneOf(s.tab, APPROVAL_TABS), id: optStr(s.id) }),
  component: lazyRouteComponent(() => import("../pages/Approvals"), "Approvals"),
});
const sftpAccess = createRoute({ getParentRoute: parent, path: "/sftp-access", component: lazyRouteComponent(() => import("../pages/SftpAccess"), "SftpAccess") });
// `/profile` (your account and preferences) opens General; the old in-page anchors land on their sections (`#remote-access` → Tunnels).
const profileSectionOf = (hash: string) => (hash === "connected-apps" ? "tokens" : hash === "remote-access" ? "access" : "general");
const profile = createRoute({
  getParentRoute: parent,
  path: "/profile",
  beforeLoad: ({ location }) => {
    const section = profileSectionOf((location.hash ?? "").replace(/^#/, ""));
    throw redirect({ to: "/profile/$section", params: { section }, replace: true });
  },
});
const profileSection = createRoute({ getParentRoute: parent, path: "/profile/$section", component: lazyRouteComponent(() => import("../pages/Settings"), "Settings") });
// Server settings (D-120). `/settings/<section>` and the old anchors were the profile: they redirect there.
const settings = createRoute({
  getParentRoute: parent,
  path: "/settings",
  beforeLoad: ({ location }) => {
    const hash = (location.hash ?? "").replace(/^#/, "");
    if (hash) throw redirect({ to: "/profile/$section", params: { section: profileSectionOf(hash) }, replace: true });
  },
  component: lazyRouteComponent(() => import("../pages/ServerSettings"), "ServerSettings"),
});
const settingsBranding = createRoute({
  getParentRoute: parent,
  path: "/settings/branding",
  component: lazyRouteComponent(() => import("../pages/BrandingSettings"), "BrandingSettings"),
});
const settingsDataStore = createRoute({
  getParentRoute: parent,
  path: "/settings/datastore",
  component: lazyRouteComponent(() => import("../pages/DataStoreSettings"), "DataStoreSettings"),
});
const settingsAnalytics = createRoute({
  getParentRoute: parent,
  path: "/settings/analytics",
  component: lazyRouteComponent(() => import("../pages/AnalyticsSettings"), "AnalyticsSettings"),
});
const settingsRegistries = createRoute({
  getParentRoute: parent,
  path: "/settings/registries",
  beforeLoad: () => {
    throw redirect({ to: "/secrets", search: { tab: "registries" }, replace: true });
  },
});
const settingsSection = createRoute({
  getParentRoute: parent,
  path: "/settings/$section",
  beforeLoad: ({ params }) => {
    throw redirect({ to: "/profile/$section", params: { section: params.section }, replace: true });
  },
});
const forgeUpdates = createRoute({ getParentRoute: parent, path: "/admin/updates", component: lazyRouteComponent(() => import("../pages/ForgeUpdates"), "ForgeUpdates") });
const tunnels = createRoute({ getParentRoute: parent, path: "/admin/tunnels", component: lazyRouteComponent(() => import("../pages/Tunnels"), "Tunnels") });

// Redesign pages (design/plans/mockups).
const appsPage = createRoute({ getParentRoute: parent, path: "/apps", component: lazyRouteComponent(() => import("../pages/Apps"), "Apps") });
// An application has no page of its own: `/apps/<id>` opens the real page (`svc:<id>`, `plugin:<id>` or a tool).
const appDetail = createRoute({
  getParentRoute: parent,
  path: "/apps/$appId",
  beforeLoad: ({ params }) => {
    const id = params.appId;
    if (id.startsWith("svc:")) throw redirect({ to: "/services/$serviceId", params: { serviceId: id.slice(4) }, replace: true });
    if (id.startsWith("plugin:")) throw redirect({ to: "/plugins", replace: true });
    if (id === "terminal") throw redirect({ to: "/terminal", replace: true });
    if (id === "logs") throw redirect({ to: "/logs", replace: true });
    if (id === "docker") throw redirect({ to: "/docker", replace: true });
    if (id === "tunnels") throw redirect({ to: "/admin/tunnels", replace: true });
    if (id === "sftp") throw redirect({ to: "/sftp-access", replace: true });
    if (id === "files") throw redirect({ to: "/nodes", replace: true });
    throw redirect({ to: "/apps", replace: true });
  },
});
const newProject = createRoute({ getParentRoute: parent, path: "/projects/new", component: lazyRouteComponent(() => import("../pages/NewProject"), "NewProject") });
export const PROJECT_TABS = ["environments", "services", "activity"] as const;
const project = createRoute({
  getParentRoute: parent,
  path: "/projects/$projectId",
  validateSearch: (s: Record<string, unknown>): { tab?: (typeof PROJECT_TABS)[number] } => ({ tab: optOneOf(s.tab, PROJECT_TABS) }),
  component: lazyRouteComponent(() => import("../pages/Project"), "Project"),
});
export const ENV_TABS = ["services", "deployments", "settings"] as const;
const environment = createRoute({
  getParentRoute: parent,
  path: "/projects/$projectId/env/$envId",
  validateSearch: (s: Record<string, unknown>): { tab?: (typeof ENV_TABS)[number] } => ({ tab: optOneOf(s.tab, ENV_TABS) }),
  component: lazyRouteComponent(() => import("../pages/Environment"), "Environment"),
});
const templates = createRoute({ getParentRoute: parent, path: "/templates", component: lazyRouteComponent(() => import("../pages/Templates"), "Templates") });
const newCluster = createRoute({ getParentRoute: parent, path: "/clusters/new", component: lazyRouteComponent(() => import("../pages/NewCluster"), "NewCluster") });
const networks = createRoute({ getParentRoute: parent, path: "/networks", component: lazyRouteComponent(() => import("../pages/Networks"), "Networks") });
const dockerPage = createRoute({ getParentRoute: parent, path: "/docker", component: lazyRouteComponent(() => import("../pages/Docker"), "Docker") });
const TEAM_TABS = ["members", "access", "roles", "logins", "rules", "accounts"] as const;
export type TeamTab = (typeof TEAM_TABS)[number];
/** `/team?tab=&view=&id=`: `view` and `id` select a principal on the Access tab. */
interface TeamSearch {
  tab?: TeamTab;
  view?: (typeof ACCESS_VIEWS)[number];
  id?: string;
}
const team = createRoute({
  getParentRoute: parent,
  path: "/team",
  validateSearch: (s: Record<string, unknown>): TeamSearch => ({ tab: optOneOf(s.tab, TEAM_TABS), view: optOneOf(s.view, ACCESS_VIEWS), id: optStr(s.id) }),
  component: lazyRouteComponent(() => import("../pages/Team"), "Team"),
});
const SECRETS_TABS = ["vault", "nodes", "registries"] as const;
export type SecretsTab = (typeof SECRETS_TABS)[number];
const secrets = createRoute({
  getParentRoute: parent,
  path: "/secrets",
  validateSearch: (s: Record<string, unknown>): { tab?: SecretsTab } => ({ tab: optOneOf(s.tab, SECRETS_TABS) }),
  component: lazyRouteComponent(() => import("../pages/Secrets"), "Secrets"),
});

const routeTree = rootRoute.addChildren([
  appsPage,
  appDetail,
  newProject,
  project,
  environment,
  templates,
  newCluster,
  networks,
  dockerPage,
  team,
  secrets,
  overview,
  projects,
  services,
  newService,
  service,
  ingress,
  ingressEndpoint,
  dns,
  alerts,
  logs,
  clusters,
  cluster,
  clusterOld,
  clusterOldEnv,
  nodes,
  addNode,
  node,
  containerDetail,
  terminal,
  popout,
  apps,
  packageDetail,
  installed,
  updates,
  jobs,
  audit,
  members,
  access,
  accessOld,
  vault,
  plugins,
  settings,
  settingsBranding,
  settingsDataStore,
  settingsAnalytics,
  settingsRegistries,
  settingsSection,
  profile,
  profileSection,
  forgeUpdates,
  tunnels,
  approvals,
  sftpAccess,
  connect,
  device,
  stepUp,
  stacks,
  newStack,
  newContainer,
  stackDetail,
]);

export const router = createRouter({ routeTree, defaultPreload: "intent", defaultErrorComponent: RouteError, defaultNotFoundComponent: NotFound });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
