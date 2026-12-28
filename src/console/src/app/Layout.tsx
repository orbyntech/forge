import { Link, Outlet, useRouterState } from "@tanstack/react-router";
import { Folder, Home, Logs, Plus, Server, ShieldCheck, SquareTerminal } from "lucide-react";
import { Suspense, lazy, useCallback, useEffect, useState } from "react";

import { useMyCapabilities } from "../api/access";
import { useVersion, useWorkspace } from "../api/hooks";
import { Boundary } from "../components/Boundary";
import { EventsButton } from "../components/events/EventsButton";
import { Header } from "../components/Header";
import { RouteProgress } from "../components/RouteProgress";
import { Sidebar, navActive } from "../components/Sidebar";
import { CrumbsProvider } from "./crumbs";
import { EventsProvider, useEvents } from "./events";
import { capAllowed } from "./nav";
import { NotFound } from "./NotFound";
import { RouteGate } from "./RouteGate";
import { isUnknownName } from "../lib/entityUrls";
import { StepUpProvider } from "./stepUp";
import { TerminalsProvider, useTerminals } from "./terminals";

// xterm.js is only loaded once a terminal is opened.
const TerminalDock = lazy(() => import("../components/terminal/TerminalDock"));
const EventsDock = lazy(() => import("../components/events/EventsDock"));
const loadPalette = () => import("../components/CommandPalette");
const CommandPalette = lazy(() => loadPalette().then((m) => ({ default: m.CommandPalette })));
const JobsDrawer = lazy(() => import("../components/JobsDrawer").then((m) => ({ default: m.JobsDrawer })));

/** Root layout: pop-out windows and the connector consent page render bare; everything else gets the shell. */
export function Layout() {
  const path = useRouterState({ select: (s) => s.location.pathname });
  if (path.startsWith("/popout/") || path === "/connect" || path === "/device") return <Outlet />;
  if (path === "/step-up")
    return (
      <StepUpProvider>
        <Outlet />
      </StepUpProvider>
    );
  return (
    <StepUpProvider>
      <TerminalsProvider>
        <EventsProvider>
          <Shell />
        </EventsProvider>
      </TerminalsProvider>
    </StepUpProvider>
  );
}

/** Phone bottom nav (redesign `.bnav`): the pages the user may open and a central "+" for a new service. */
const BNAV = [
  { to: "/", label: "Home", icon: Home, cap: undefined },
  { to: "/projects", label: "Projects", icon: Folder, cap: "projects_view" },
  { to: "/services/new", label: "", icon: Plus, cap: "projects_view" },
  { to: "/nodes", label: "Nodes", icon: Server, cap: "nodes_view" },
  { to: "/logs", label: "Logs", icon: Logs, cap: "logs_view" },
] as const;

/** True from the first time `open` is: its code is loaded then, and it keeps its state afterwards. */
function useSeen(open: boolean): boolean {
  const [seen, setSeen] = useState(open);
  if (open && !seen) setSeen(true);
  return seen || open;
}

/** The live events panel, loaded when it is first opened. */
function EventsPanel() {
  const { open } = useEvents();
  if (!open) return null;
  return (
    <Suspense fallback={<div className="h-9 border-t border-line bg-panel" />}>
      <Boundary label="the events panel">
        <EventsDock />
      </Boundary>
    </Suspense>
  );
}

/** Authenticated shell (redesign `.app`): sidebar, top bar, page, terminal dock and status bar. */
function Shell() {
  const path = useRouterState({ select: (s) => s.location.pathname });
  const workspace = useWorkspace();
  const caps = useMyCapabilities().data;
  const version = useVersion();
  const terminals = useTerminals();
  const [palette, setPalette] = useState(false);
  const [jobs, setJobs] = useState(false);
  const paletteSeen = useSeen(palette);
  const jobsSeen = useSeen(jobs);
  const [dockWanted, setDockWanted] = useState(false);
  // The phone menu is open for the page it was opened on, so following a
  // link in it closes it without an effect.
  const [mobileNavAt, setMobileNavAt] = useState<string | null>(null);
  const mobileNav = mobileNavAt === path;
  const openJobs = useCallback(() => setJobs(true), []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((o) => !o);
      }
    };
    window.addEventListener("keydown", onKey);
    // Fetched once the page stands, so that the first Ctrl+K takes what is typed after it.
    const soon = setTimeout(() => void loadPalette().catch(() => undefined), 2_000);
    return () => {
      window.removeEventListener("keydown", onKey);
      clearTimeout(soon);
    };
  }, []);
  const showDock = dockWanted || terminals.sessions.length > 0;

  return (
    <CrumbsProvider>
      <div className={`app h-screen overflow-hidden ${mobileNav ? "nav-open" : ""}`}>
        <RouteProgress />
        <Sidebar onClose={() => setMobileNavAt(null)} />
        <div className="navscrim" onClick={() => setMobileNavAt(null)} aria-hidden="true" />
        <div className="main flex h-screen flex-col">
          <Header onJobs={openJobs} onMobileNav={() => setMobileNavAt(path)} onSearch={() => setPalette(true)} />
          {/* `relative`: hidden text for screen readers (`sr-only`) scrolls with the page instead of making the window taller. */}
          <main className="relative min-h-0 flex-1 overflow-y-auto">
            <div className="page mx-auto">
              {workspace.isError ? (
                <p className="text-muted">You don&apos;t have access to this control plane yet. Ask an administrator to grant you a role.</p>
              ) : (
                <div key={path}>
                  <RouteGate path={path}>
                    {isUnknownName(path) ? <NotFound /> : <Outlet />}
                  </RouteGate>
                </div>
              )}
            </div>
          </main>
          <EventsPanel />
          {showDock && (
            <Suspense fallback={<div className="h-9 border-t border-line bg-panel" />}>
              <Boundary label="the terminal dock">
                <TerminalDock onHide={() => setDockWanted(false)} />
              </Boundary>
            </Suspense>
          )}
          <footer className="statusbar hide-phone flex h-8 shrink-0 items-center gap-4 border-t border-line bg-panel px-4 text-2xs text-faint md:px-6">
            <button
              className="flex items-center gap-1.5 hover:text-fg"
              onClick={() => {
                if (!showDock) {
                  setDockWanted(true);
                  terminals.setDock({ open: true });
                } else {
                  terminals.setDock({ open: !terminals.dock.open });
                }
              }}
            >
              <SquareTerminal className="size-3.5" /> Terminal {terminals.sessions.length > 0 && `(${terminals.sessions.length})`}
            </button>
            <EventsButton />
            <span className="hidden items-center gap-1 lg:flex">
              <ShieldCheck className="size-3.5 text-ok" /> Every change is recorded in the hash-chained audit log
            </span>
            <button className="ml-auto hover:text-fg" onClick={() => setPalette(true)}>
              <kbd className="rounded border border-line px-1">Ctrl K</kbd> Command
            </button>
            <span title={version.data?.build ? `Build ${version.data.build}` : undefined}>Orbyn Forge {version.data?.version}</span>
          </footer>
        </div>
        <nav className="bnav" aria-label="Quick">
          {BNAV.filter((b) => capAllowed(b.cap, caps)).map((b) => (
            <Link key={b.to} to={b.to} className={`${navActive(path, b.to) ? "on" : ""} ${b.label ? "" : "fab"}`} aria-label={b.label || "New service"}>
              <b.icon className="i" />
              {b.label && <span>{b.label}</span>}
            </Link>
          ))}
        </nav>
        <Boundary label="the command palette">
          <Suspense>{paletteSeen && <CommandPalette open={palette} onOpenChange={setPalette} onJobs={openJobs} />}</Suspense>
        </Boundary>
        <Boundary label="the jobs drawer">
          <Suspense>{jobsSeen && <JobsDrawer open={jobs} onOpenChange={setJobs} />}</Suspense>
        </Boundary>
      </div>
    </CrumbsProvider>
  );
}
