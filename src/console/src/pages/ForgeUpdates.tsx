import { Link } from "@tanstack/react-router";
import { CheckCircle2, CircleArrowUp, RefreshCw } from "lucide-react";
import { useMemo, useState, type ReactNode } from "react";

import { useMyCapabilities } from "../api/access";
import { FORGE_BUSY_STATES, type ForgeRelease, type ForgeUpdateStatus, useCheckForgeUpdate, useForgeReleases, useForgeUpdate, useMe } from "../api/hooks";
import { useCrumbs } from "../app/crumbs";
import { errorText, useToast } from "../app/toast";
import { SettingsTabs } from "../components/SettingsTabs";
import { Button, Skeleton, ago, time } from "../components/ui";
import { Card, Hint, PageHead, Pill, StatusBadge } from "../components/ui/forge";
import { AgentUpdates } from "../components/updates/AgentUpdates";
import { ReleaseNotes } from "../components/updates/ReleaseNotes";
import { ApplyDialog } from "../components/updates/ApplyDialog";
import { UpgradeCard, type UpdatePlan } from "../components/updates/UpgradeCard";

interface Reason {
  tone: "warn" | "bad";
  text: ReactNode;
}

/** Plain reasons why this session can't update right now (empty: it can). */
function reasons(s: ForgeUpdateStatus | undefined, mfa: { verified: boolean; enrolled: boolean; bearer: boolean }, releasesError: string | null): Reason[] {
  if (!s) return [];
  const out: Reason[] = [];
  if (s.error_status === 403) out.push({ tone: "bad", text: "You don't have permission to update Forge (system.update). Ask a platform administrator." });
  else if (s.error_status === 404 || s.error_status === 405) out.push({ tone: "bad", text: "This server has no self-update API. Update it with the installer." });
  else if (s.error) out.push({ tone: "bad", text: `Update status is unavailable: ${s.error}` });
  if (s.error_status === null) {
    if (!s.enabled) out.push({ tone: "warn", text: "Self-update is turned off on this server, or no signed update feed is configured ([update] in forge.toml)." });
    else if (!s.can_update) out.push({ tone: "bad", text: "You don't have permission to update Forge (system.update), or this install can't replace its own binaries." });
    if (FORGE_BUSY_STATES.includes(s.state)) out.push({ tone: "warn", text: "Another update is running. Wait until it finishes." });
    if (s.state === "idle" && s.message) out.push({ tone: "warn", text: s.message });
  }
  if (releasesError) out.push({ tone: "warn", text: `The update feed is unreachable: ${releasesError}` });
  if (!mfa.verified && !mfa.bearer) {
    out.push({
      tone: "warn",
      text: mfa.enrolled ? (
        "Applying an update asks you to verify with MFA (authenticator code or passkey)."
      ) : (
        <>
          Updating needs MFA, and your account has none.{" "}
          <Link to="/profile/$section" params={{ section: "security" }} className="font-medium underline">
            Set up MFA in Password &amp; security
          </Link>
          .
        </>
      ),
    });
  }
  return out;
}

export function ForgeUpdates() {
  useCrumbs([{ label: "Settings", to: "/settings" }, { label: "Updates" }]);
  const q = useForgeUpdate();
  const s = q.data;
  const me = useMe().data;
  const allowedToTry = !!s && s.error_status === null;
  const rel = useForgeReleases(allowedToTry);
  const check = useCheckForgeUpdate();
  const toast = useToast();

  // Newer releases from the list; an older server without the list offers its "latest".
  const releases = useMemo<ForgeRelease[]>(() => {
    const list = rel.data?.releases ?? [];
    if (list.length) return list;
    if (rel.data && !rel.data.supported && s?.latest && s.available) return [s.latest];
    return [];
  }, [rel.data, s?.latest, s?.available]);
  const current = s?.current || rel.data?.current || "";
  const isInstalled = (r: ForgeRelease) => r.current === true || r.version === current;
  const newer = releases.filter((r) => !isInstalled(r));
  const [picked, setPicked] = useState("");
  const [plan, setPlan] = useState<UpdatePlan | null>(null);
  const target = newer.find((r) => r.version === picked) ?? newer[0];

  const canPackages = useMyCapabilities().data?.software_updates === true;
  const busy = !!s && FORGE_BUSY_STATES.includes(s.state);
  const why = reasons(s, { verified: !!me?.mfa, enrolled: !!me?.mfa_enrolled, bearer: me?.session_kind === "bearer" }, rel.data?.error ?? null);
  const blocking = !s || !s.can_update || s.error_status !== null || busy;

  // An update brings everything between the two versions, so show all of it.
  const shown = target ? newer.slice(newer.indexOf(target)) : releases.filter(isInstalled);

  const runCheck = () =>
    check.mutate(undefined, {
      onSuccess: (r) => toast(r.available && r.latest ? `Forge ${r.latest.version} is available` : "Forge is up to date"),
      onError: (e) => toast(errorText(e), "error"),
    });

  return (
    <>
      <PageHead
        title="Forge updates"
        sub="Upgrade the control plane to a newer signed release, then roll its agent out to your nodes. Older versions are never offered."
        actions={
          <>
            {canPackages && (
              <Link to="/apps-updates" className="btn" title="Updates for the packages installed on your nodes">
                <CircleArrowUp className="i" />
                Package updates
              </Link>
            )}
            <Button onClick={runCheck} disabled={check.isPending || !allowedToTry} title={allowedToTry ? "Ask the update feed for new releases" : "Update status is unavailable"}>
              <RefreshCw className={`size-4 ${check.isPending ? "animate-spin" : ""}`} /> Check now
            </Button>
          </>
        }
      />
      <SettingsTabs />

      <div className="mb-4 space-y-4">
        <Card flush>
          {q.isLoading ? (
            <Skeleton rows={3} />
          ) : (
            <>
              <Headline status={s} current={current} />
              <dl className="upd-facts">
                <Fact k="Running">
                  <span className="mono">{current || "—"}</span>
                </Fact>
                <Fact k="Latest">
                  <span className="mono">{s?.latest?.version ?? "—"}</span>
                </Fact>
                <Fact k="Platform">
                  <span
                    className="mono select-all"
                    title={s?.asset_target && s.asset_target !== s.target ? `Built for ${s.target}; updates install the ${s.asset_target} release build` : undefined}
                  >
                    {s?.target || "—"}
                  </span>
                </Fact>
                <Fact k="Last checked">
                  <span title={s?.checked_at ? time(s.checked_at) : undefined}>{s?.checked_at ? ago(s.checked_at) : "—"}</span>
                </Fact>
                <Fact k="Update feed" wide>
                  <span className="mono select-all" title={s?.feed_url ?? undefined}>
                    {s?.feed_url ?? "—"}
                  </span>
                </Fact>
              </dl>
              {(why.length > 0 || s?.state === "failed") && (
                <div className="space-y-2 border-t border-line p-4">
                  {s?.state === "failed" && <Hint tone="bad">Last update failed{s.message ? `: ${s.message}` : ""}. The previous version kept running.</Hint>}
                  {why.map((r, i) => (
                    <Hint key={i} tone={r.tone}>
                      {r.text}
                    </Hint>
                  ))}
                </div>
              )}
            </>
          )}
        </Card>

        {allowedToTry && (
          <div className={target ? "split" : undefined}>
            <ReleaseNotes releases={shown} loading={rel.isLoading} installed={!target} />
            {target && (
              <UpgradeCard
                current={current}
                newer={newer}
                target={target}
                onPick={setPicked}
                blocked={blocking ? (why.find((r) => typeof r.text === "string")?.text as string | undefined) ?? "Updating is not possible right now" : null}
                busy={busy}
                protectedNodes={s?.protected_nodes ?? []}
                onApply={setPlan}
              />
            )}
          </div>
        )}
      </div>

      <AgentUpdates />

      {/* Here, not in the card: the card goes away while the server restarts. */}
      {plan && <ApplyDialog open onOpenChange={(o) => !o && setPlan(null)} status={s} current={current} {...plan} />}
    </>
  );
}

/** The one-line answer to "do I need to do anything?". */
function Headline({ status: s, current }: { status: ForgeUpdateStatus | undefined; current: string }) {
  const known = !!s && s.error_status === null;
  const newer = known && s.available && !!s.latest;
  const title = newer ? `Forge ${s.latest!.version} is available` : known && s.latest ? "Forge is up to date" : `Forge ${current}`;
  const sub = newer
    ? `This server runs ${current || "an unknown version"}.`
    : known && s.latest
      ? `This server runs ${current}, the newest release.`
      : known
        ? "The update feed has not named a release yet."
        : "Update status is unavailable.";

  return (
    <div className="flex flex-wrap items-center gap-3 p-4">
      <span className="tile" style={newer ? undefined : { ["--c" as string]: known && s.latest ? "var(--color-ok)" : "var(--color-muted)" }}>
        {newer || !known ? <CircleArrowUp className="i" /> : <CheckCircle2 className="i" />}
      </span>
      <div className="min-w-0 grow">
        <h2 className="text-base font-semibold">{title}</h2>
        <div className="sm muted">{sub}</div>
      </div>
      {known && (s.state === "idle" ? <Pill title="No update is running">No update running</Pill> : <StatusBadge status={s.state} tone={s.state === "failed" ? "bad" : "acc"} />)}
    </div>
  );
}

function Fact({ k, wide, children }: { k: string; wide?: boolean; children: ReactNode }) {
  return (
    <div className={wide ? "wide" : undefined}>
      <dt>{k}</dt>
      <dd>{children}</dd>
    </div>
  );
}
