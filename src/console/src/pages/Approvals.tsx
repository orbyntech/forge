// What waits for somebody's yes: requests of people on nodes (D-336), uses of
// break-glass to review, and requests of your own AI connectors (issue #6).
// They are kept apart: approving means something else in each.
import { useNavigate, useSearch } from "@tanstack/react-router";
import { Bot, Siren, SquareTerminal } from "lucide-react";

import { usePendingApprovalCount } from "../api/approvals";
import { useMe } from "../api/hooks";
import { useBreakGlass, useRemoteRequests } from "../api/remoteRequests";
import { useCrumbs } from "../app/crumbs";
import type { ApprovalTab } from "../app/router";
import { BreakGlassList } from "../components/approvals/BreakGlassList";
import { ConnectorApprovals } from "../components/approvals/ConnectorApprovals";
import { NodeRequests } from "../components/approvals/NodeRequests";
import { Skeleton } from "../components/ui";
import { PageHead, TabBar } from "../components/ui/forge";

export function Approvals() {
  useCrumbs([{ label: "Approvals" }]);
  const search = useSearch({ from: "/approvals" });
  const navigate = useNavigate();
  const requests = useRemoteRequests();
  const glass = useBreakGlass(true);
  const connectors = usePendingApprovalCount().data;
  const me = useMe().data?.user?.id;
  const older = requests.data?.available === false;

  // Links of connectors (`?id=`) name no tab. An older server has connectors only.
  const wanted: ApprovalTab = search.tab ?? (search.id ? "connectors" : "nodes");
  const tab: ApprovalTab = older ? "connectors" : wanted;
  const id = tab === wanted ? search.id : undefined;
  const go = (to: ApprovalTab, open?: string) => void navigate({ to: "/approvals", search: { tab: to, id: open }, replace: true });

  const yours = requests.data?.items.filter((r) => r.yours).length;
  const open = glass.data?.items.filter((g) => g.user.id !== me).length;

  return (
    <>
      <PageHead title="Approvals" sub="What waits for somebody to look at it." />
      {!older && (
        <TabBar
          label="Approvals"
          value={tab}
          onChange={(t) => go(t)}
          tabs={[
            { id: "nodes", label: "Node access", icon: <SquareTerminal className="i" />, count: yours || undefined },
            { id: "break-glass", label: "Break-glass", icon: <Siren className="i" />, count: open || undefined },
            { id: "connectors", label: "AI connectors", icon: <Bot className="i" />, count: connectors || undefined },
          ]}
        />
      )}
      <div className="mt">
        {tab === "nodes" && (requests.isPending ? <Skeleton rows={6} /> : <NodeRequests items={requests.data?.items ?? []} error={requests.data ? null : requests.error} id={id} onOpen={(x) => go("nodes", x)} />)}
        {tab === "break-glass" && <BreakGlassList id={id} onOpen={(x) => go("break-glass", x)} />}
        {tab === "connectors" && <ConnectorApprovals id={id} onOpen={(x) => go("connectors", x)} />}
      </div>
    </>
  );
}
