// Built-in roles (legacy role bindings, `/api/v1/role-bindings`), what each
// may do (mirrors forge.cedarschema), and the scopes a binding can target.
import { useAllEnvironments, useClusters, useProjects, useTenants, useWorkspace } from "../../api/hooks";
import type { Role } from "../../api/types";

export const ROLES: { id: Role; label: string; help: string }[] = [
  { id: "platform_admin", label: "Platform admin", help: "Everything, including plugins and other workspaces." },
  { id: "workspace_admin", label: "Admin", help: "Manage clusters, projects, environments, nodes, members and secrets." },
  { id: "operator", label: "Operator", help: "Add and run nodes: packages, containers, ingress, terminals, jobs." },
  { id: "developer", label: "Developer", help: "View, deploy, run jobs and invoke plugins." },
  { id: "dba", label: "DBA", help: "Database administration and jobs." },
  { id: "auditor", label: "Auditor", help: "Read-only, including the audit log." },
  { id: "customer", label: "Viewer", help: "Read-only." },
];
export const roleLabel = (r: string) => ROLES.find((x) => x.id === r)?.label ?? r;

/** Mirrors the Cedar schema (forge.cedarschema) and the MFA guardrail. */
export const ACTIONS: { group: string; id: string; label: string; roles: Role[]; mfa?: boolean }[] = [
  { group: "General", id: "view", label: "View resources", roles: ["platform_admin", "workspace_admin", "operator", "developer", "dba", "auditor", "customer"] },
  { group: "General", id: "audit.read", label: "Read the audit log", roles: ["platform_admin", "workspace_admin", "auditor"] },
  { group: "Administration", id: "workspace.manage", label: "Manage clusters, projects, environments, ingress profiles", roles: ["platform_admin", "workspace_admin"] },
  { group: "Administration", id: "user.manage", label: "Manage users and roles", roles: ["platform_admin", "workspace_admin"] },
  { group: "Administration", id: "secret.read", label: "Read vault secrets", roles: ["platform_admin", "workspace_admin"], mfa: true },
  { group: "Administration", id: "plugin.manage", label: "Install and configure plugins", roles: ["platform_admin"], mfa: true },
  { group: "Nodes", id: "node.onboard", label: "Onboard and enroll nodes", roles: ["platform_admin", "workspace_admin", "operator"], mfa: true },
  { group: "Nodes", id: "server.manage", label: "Manage nodes (checks, status)", roles: ["platform_admin", "workspace_admin", "operator"] },
  { group: "Nodes", id: "server.command", label: "Run agent commands", roles: ["platform_admin", "workspace_admin", "operator"], mfa: true },
  { group: "Nodes", id: "process.manage", label: "End processes and change their priority", roles: ["platform_admin", "workspace_admin", "operator"], mfa: true },
  { group: "Nodes", id: "network.tunnel", label: "Open tunnels to services in an environment (forge tunnel)", roles: ["platform_admin", "workspace_admin", "operator", "developer"], mfa: true },
  { group: "Nodes", id: "network.tunnel.any", label: "Open tunnels to raw node ports", roles: ["platform_admin", "workspace_admin"], mfa: true },
  { group: "Nodes", id: "node.drain", label: "Drain and undrain nodes", roles: ["platform_admin", "workspace_admin", "operator"] },
  { group: "Nodes", id: "server.rename", label: "Rename nodes (console name and DNS name)", roles: ["platform_admin", "workspace_admin", "operator"] },
  { group: "Alerts", id: "alert.view", label: "See alarms and alert rules", roles: ["platform_admin", "workspace_admin", "operator", "developer", "dba", "auditor"] },
  { group: "Alerts", id: "alert.manage", label: "Manage alert rules and acknowledge alarms", roles: ["platform_admin", "workspace_admin", "operator"] },
  { group: "Alerts", id: "notification.manage", label: "Manage notification channels (where alarm messages are sent)", roles: ["platform_admin", "workspace_admin"], mfa: true },
  { group: "Nodes", id: "terminal.open", label: "Open terminals (SSH)", roles: ["platform_admin", "workspace_admin", "operator"], mfa: true },
  { group: "Nodes", id: "package.manage", label: "Install and remove packages", roles: ["platform_admin", "workspace_admin", "operator"], mfa: true },
  { group: "Nodes", id: "container.manage", label: "Manage containers and overlay networks", roles: ["platform_admin", "workspace_admin", "operator"] },
  { group: "Nodes", id: "proxy.manage", label: "Apply ingress, sites and DNS", roles: ["platform_admin", "workspace_admin", "operator"], mfa: true },
  { group: "Work", id: "job.create", label: "Start jobs", roles: ["platform_admin", "workspace_admin", "operator", "developer", "dba"] },
  { group: "Work", id: "job.cancel", label: "Cancel jobs", roles: ["platform_admin", "workspace_admin", "operator"] },
  { group: "Work", id: "deploy", label: "Deploy services", roles: ["platform_admin", "workspace_admin", "operator", "developer"] },
  { group: "Work", id: "deploy.approve", label: "Approve deployments", roles: ["platform_admin", "workspace_admin", "operator"] },
  { group: "Work", id: "plugin.invoke", label: "Invoke plugins", roles: ["platform_admin", "workspace_admin", "operator", "developer"] },
  { group: "Work", id: "db.admin", label: "Database administration", roles: ["platform_admin", "workspace_admin", "dba"], mfa: true },
];

/** Role binding scopes: platform, workspace, tenant, cluster, project, environment. */
export function useScopes() {
  const workspace = useWorkspace().data;
  const tenants = useTenants().data ?? [];
  const clusters = useClusters().data ?? [];
  const groups = useProjects().data ?? [];
  const envs = useAllEnvironments().data ?? [];
  const clusterName = (id: string | null) => (id && clusters.find((c) => c.id === id)?.name) || "Unassigned";
  const groupName = (id: string | null) => (id && groups.find((g) => g.id === id)?.name) || "Unassigned";
  return [
    ...(workspace?.id ? [{ value: `workspace:${workspace.id}`, label: `Workspace · ${workspace.name || "everything"}` }] : []),
    { value: "platform:root", label: "Platform · every workspace" },
    ...tenants.map((t) => ({ value: `tenant:${t.id}`, label: `Tenant · ${t.name}` })),
    ...clusters.map((c) => ({ value: `cluster:${c.id}`, label: `Cluster · ${c.name}` })),
    ...groups.map((g) => ({ value: `project:${g.id}`, label: `Project · ${g.name}` })),
    ...envs.map((e) => ({ value: `environment:${e.id}`, label: `Environment · ${groupName(e.project_id)} / ${e.name} (${clusterName(e.cluster_id)})` })),
  ];
}
