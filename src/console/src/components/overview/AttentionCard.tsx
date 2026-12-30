// What needs someone now; one quiet line when nothing does.
import { Link } from "@tanstack/react-router";
import { BadgeCheck, Bell, Box, ChevronRight, HardDrive, Server, ShieldAlert, Siren, type LucideIcon } from "lucide-react";
import { type ReactNode, useState } from "react";

import { siteOfCertificate } from "../../lib/certificates";
import type { Attention } from "../../lib/overview";
import { ago, time } from "../ui";
import { Card, Pill } from "../ui/forge";

const SHOWN = 6;
const ICON: Record<Attention["kind"], LucideIcon> = { alarm: Bell, node: Server, service: Box, certificate: ShieldAlert, disk: HardDrive };

function Target({ a, children }: { a: Attention; children: ReactNode }) {
  const cls = `ov-att ${a.tone}`;
  if (a.kind === "alarm") return <Link className={cls} to="/alerts" search={{ alarm: a.id }}>{children}</Link>;
  if (a.kind === "service") return <Link className={cls} to="/services/$serviceId" params={{ serviceId: a.id }}>{children}</Link>;
  const siteId = a.kind === "certificate" ? siteOfCertificate(a.id) : undefined;
  if (siteId) return <Link className={cls} to="/ingress/endpoints/$siteId" params={{ siteId }}>{children}</Link>;
  if (a.kind === "certificate") return <Link className={cls} to="/ingress">{children}</Link>;
  return <Link className={cls} to="/nodes/$nodeId" params={{ nodeId: a.id }}>{children}</Link>;
}

export function AttentionCard({ items, ready, calm }: { items: Attention[]; ready: boolean; calm: string }) {
  const [all, setAll] = useState(false);
  if (!ready) return null;

  if (!items.length)
    return (
      <div className="ov-calm mb" role="status">
        <BadgeCheck className="i" aria-hidden />
        <b>Nothing needs attention</b>
        <span className="muted">{calm}</span>
      </div>
    );

  const shown = all ? items : items.slice(0, SHOWN);
  return (
    <Card
      flush
      className="mb"
      title={`${items.length} thing${items.length === 1 ? "" : "s"} need${items.length === 1 ? "s" : ""} attention`}
      icon={<Siren className="i t-bad" />}
      aside={<Link className="btn sm" to="/alerts">All alerts</Link>}
    >
      <div className="ov-atts">
        {shown.map((a) => {
          const Icon = ICON[a.kind];
          return (
            <Target key={a.key} a={a}>
              <span className="ic">
                <Icon aria-hidden />
              </span>
              <span className="grow">
                <b className="trunc" title={a.title}>{a.title}</b>
                <span className="xs muted trunc" title={a.detail}>{a.detail || "—"}</span>
              </span>
              {a.also && <Pill title={a.also.join("\n")}>+ {a.also.length} alarm{a.also.length === 1 ? "" : "s"}</Pill>}
              {a.since !== undefined && <span className="xs faint" title={time(a.since)}>{ago(a.since)}</span>}
              <ChevronRight className="i faint" aria-hidden />
            </Target>
          );
        })}
      </div>
      {items.length > SHOWN && (
        <button type="button" className="ov-more" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show ${items.length - SHOWN} more`}
        </button>
      )}
    </Card>
  );
}
