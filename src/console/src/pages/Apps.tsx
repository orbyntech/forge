// Applications (design/plans/mockups/apps.html), built only from what exists:
// Forge's own tools, the web consoles of services that set a console link
// (opened as plain links in a new tab; Forge neither proxies them nor signs
// anyone in), and installed plugins. `/apps/<id>` redirects to the real page.
import { Link } from "@tanstack/react-router";
import {
  Activity,
  Cable,
  Container,
  ExternalLink,
  Folder,
  FolderLock,
  LayoutTemplate,
  Logs,
  type LucideIcon,
  PackageCheck,
  Plus,
  PlugZap,
  SquareTerminal,
} from "lucide-react";
import type { CSSProperties } from "react";

import { type Capability, useMyCapabilities } from "../api/access";
import { useAllEnvironments, usePlugins, useProjects, useService, useServices } from "../api/hooks";
import type { Plugin, Service } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { FEmpty, Hint, PageHead, Pop } from "../components/ui/forge";
import { ErrorNote, Skeleton } from "../components/ui";

/** A theme token as the tile colour (`--c` of `.app-ic`). */
const tint = (token: string): CSSProperties => ({ ["--c" as string]: `var(--color-${token})` });

interface Tool {
  id: string;
  name: string;
  sub: string;
  icon: LucideIcon;
  color: string;
  to: "/terminal" | "/logs" | "/docker" | "/nodes" | "/admin/tunnels" | "/sftp-access" | "/templates" | "/apps-installed" | "/jobs";
  cap: Capability;
}

const TOOLS: Tool[] = [
  { id: "files", name: "File manager", sub: "Each node's Files tab", icon: Folder, color: "accent", to: "/nodes", cap: "nodes_view" },
  { id: "terminal", name: "Terminal", sub: "Audited shell on a node", icon: SquareTerminal, color: "indigo", to: "/terminal", cap: "terminal" },
  { id: "logs", name: "Logs", sub: "Search every service", icon: Logs, color: "teal", to: "/logs", cap: "logs_view" },
  { id: "docker", name: "Docker", sub: "Containers on every node", icon: Container, color: "sky", to: "/docker", cap: "nodes_view" },
  { id: "tunnels", name: "Port tunnels", sub: "Reach a port from your machine", icon: Cable, color: "violet", to: "/admin/tunnels", cap: "tunnels" },
  { id: "sftp", name: "SFTP access", sub: "Files over SFTP", icon: FolderLock, color: "orange", to: "/sftp-access", cap: "sftp_access" },
  { id: "jobs", name: "Jobs", sub: "Everything Forge runs", icon: Activity, color: "pink", to: "/jobs", cap: "jobs_view" },
  { id: "templates", name: "Templates", sub: "Install apps and stacks", icon: LayoutTemplate, color: "ok", to: "/templates", cap: "package_install" },
  { id: "installed", name: "Installed packages", sub: "Native installs per node", icon: PackageCheck, color: "warn", to: "/apps-installed", cap: "nodes_view" },
];

const running = (s: Service) => s.instances.some((i) => i.status === "running" || i.state === "running");

export function Apps() {
  const caps = useMyCapabilities().data;
  const services = useServices();
  const envs = useAllEnvironments();
  const projects = useProjects();
  const plugins = usePlugins();
  useCrumbs([{ label: "Applications" }]);

  const tools = TOOLS.filter((t) => caps?.[t.cap] === true);
  const withUi = (services.data ?? []).filter((s) => !!s.spec?.console);
  const pathOf = (s: Service) => {
    const e = (envs.data ?? []).find((x) => x.id === s.environment_id);
    const p = e ? (projects.data ?? []).find((x) => x.id === e.project_id) : undefined;
    return [p?.name ?? s.project_name, e?.name ?? s.environment_name].filter(Boolean).join(" / ") || "—";
  };
  const pluginList = plugins.data ?? [];

  return (
    <>
      <PageHead
        title="Applications"
        sub="Forge's tools, your services' web consoles and installed plugins in one place."
        info={
          <>
            <p>
              <b>Tools</b> open a Forge page. <b>Service consoles</b> open the service's own web UI in a new tab, at the address Forge resolves from its console link (an ingress host, else
              a node address); sign in with the app's own account.
            </p>
            <p>
              <b>Plugins</b> are signed WebAssembly extensions; manage them on the Plugins page.
            </p>
          </>
        }
      />

      <div className="secth">
        <h2>Tools</h2>
      </div>
      {caps ? (
        tools.length ? (
          <div className="appgrid">
            {tools.map((t) => (
              <Link key={t.id} to={t.to} className="apptile" title={t.sub}>
                <span className="app-ic" style={tint(t.color)}>
                  <t.icon />
                </span>
                <b>{t.name}</b>
                <span className="xs faint trunc">{t.sub}</span>
              </Link>
            ))}
          </div>
        ) : (
          <Hint>Your roles include none of the tools. Ask an administrator for access.</Hint>
        )
      ) : (
        <Skeleton rows={1} />
      )}

      <div className="secth">
        <h2>Service consoles</h2>
        <span className="xs faint">open in a new tab</span>
      </div>
      {services.isError ? (
        <ErrorNote error={services.error} />
      ) : services.isPending ? (
        <Skeleton rows={1} />
      ) : (
        <div className="appgrid">
          {withUi.map((s) => (
            <ServiceTile key={s.id} service={s} path={pathOf(s)} />
          ))}
          <Link to="/services" className="apptile add" title="Set a console link (port and path) in a service's settings">
            <Plus />
            <b>Add a console</b>
            <span className="xs faint">Service › Settings › Console link</span>
          </Link>
        </div>
      )}

      <div className="secth">
        <h2>Plugins</h2>
        <Link to="/plugins" className="btn sm ghost">
          Manage
        </Link>
      </div>
      {plugins.isError ? (
        <FEmpty icon={<PlugZap className="i" />} title="Plugins are not available to you">
          Seeing plugins needs the plugin permission.
        </FEmpty>
      ) : plugins.isPending ? (
        <Skeleton rows={1} />
      ) : pluginList.length ? (
        <div className="appgrid">
          {pluginList.map((p) => (
            <PluginTile key={p.plugin_id} plugin={p} />
          ))}
        </div>
      ) : (
        <FEmpty icon={<PlugZap className="i" />} title="No plugins installed">
          Install a signed plugin with <span className="mono">forge plugins install</span>.
        </FEmpty>
      )}
    </>
  );
}

/** One service console. The URLs come from the service detail (resolved by the server); several URLs open a picker. */
function ServiceTile({ service: s, path }: { service: Service; path: string }) {
  const detail = useService(s.id);
  const urls = detail.data?.console_urls ?? [];
  const up = running(s);
  const body = (
    <>
      {!up && <span className="app-dot dot t-bad" title="Not running" />}
      <span className="app-ic" style={tint("accent")}>
        <ExternalLink />
      </span>
      <b className="trunc" style={{ maxWidth: "100%" }} title={s.name}>
        {s.name}
      </b>
      <span className="xs faint trunc" title={path}>
        {path}
      </span>
    </>
  );

  if (urls.length === 1 && urls[0])
    return (
      <a className="apptile" href={urls[0].url} target="_blank" rel="noopener noreferrer" title={`${urls[0].url}${up ? "" : " · not running"}`}>
        {body}
      </a>
    );

  if (urls.length > 1)
    return (
      <Pop
        width={320}
        trigger={
          <button type="button" className="apptile" title={`${urls.length} addresses`}>
            {body}
          </button>
        }
      >
        <div className="pop-h">
          <b>Open {s.name}</b>
          <span className="grow" />
          <span className="xs faint">new tab</span>
        </div>
        <div className="pop-b col" style={{ gap: 4 }}>
          {urls.map((u) => (
            <a key={u.url} className="row sm" href={u.url} target="_blank" rel="noopener noreferrer" title={u.url}>
              <ExternalLink className="i" />
              <span className="mono trunc">{u.url}</span>
            </a>
          ))}
        </div>
      </Pop>
    );

  // Loading, failed, or no address yet (not placed): open the service page instead, and say why.
  return (
    <Link
      to="/services/$serviceId"
      params={{ serviceId: s.id }}
      className="apptile off"
      title={detail.isPending ? "Resolving the address…" : detail.isError ? "Could not resolve the console address" : "No address yet: the service is not placed on a node"}
    >
      {body}
    </Link>
  );
}

function PluginTile({ plugin: p }: { plugin: Plugin }) {
  const off = p.state !== "enabled";
  return (
    <Link to="/plugins" className={`apptile ${off ? "off" : ""}`} title={`${p.plugin_id} ${p.version} · ${p.state}${p.quarantine_reason ? ` · ${p.quarantine_reason}` : ""}`}>
      {p.state === "quarantined" && <span className="app-dot dot t-bad" title="Quarantined" />}
      <span className="app-ic" style={tint("violet")}>
        <PlugZap />
      </span>
      <b className="trunc" style={{ maxWidth: "100%" }}>
        {p.plugin_id}
      </b>
      <span className="xs faint trunc">
        v{p.version} · {p.state}
      </span>
    </Link>
  );
}
