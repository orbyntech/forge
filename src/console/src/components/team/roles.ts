// Built-in roles (legacy role bindings, `/api/v1/role-bindings`) and the
// scopes a binding can target. What each role may do comes from the server
// (`GET /access/catalog`); see `rolesModel.ts`.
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
