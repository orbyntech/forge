// How a rule's result and match are shown.
import { Ban, Check, MessageSquareText, UserCheck } from "lucide-react";

import type { RuleMatch, RuleResult } from "../../api/remoteRules";
import { Pill } from "../ui/forge";
import { RESULT, matchText } from "./rules";

const ICON: Record<RuleResult, typeof Check> = { allow: Check, reason: MessageSquareText, approve: UserCheck, block: Ban };

export function ResultPill({ result, approvers = 1 }: { result: RuleResult | null; approvers?: number }) {
  if (!result) return <Pill tone="line">not known</Pill>;
  const Icon = ICON[result];
  return (
    <Pill tone={RESULT[result].tone} title={RESULT[result].help} className="shrink-0">
      <Icon className="i" /> {RESULT[result].label}
      {result === "approve" && approvers > 1 && ` ×${approvers}`}
    </Pill>
  );
}

/** What a rule matches; names of programs and commands in monospace. */
export function MatchCell({ m }: { m: RuleMatch | null }) {
  const named = m?.kind === "program" || m?.kind === "exact";
  const text = matchText(m);
  return (
    <span className="block max-w-48 min-w-0">
      <span className={`block truncate ${named ? "font-mono text-xs" : "sm"}`} title={text}>
        {text}
      </span>
      {m?.kind === "exact" && <span className="block text-2xs text-faint">exactly this line</span>}
      {m?.kind === "program" && m.arguments && (
        <span className="block truncate font-mono text-2xs text-faint" title={`Arguments: ${m.arguments}`}>
          {m.arguments}
        </span>
      )}
    </span>
  );
}
