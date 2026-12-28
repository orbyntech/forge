// The condition builder of alert rules about terminals (D-325).
import { FlaskConical, Loader2, Plus, X } from "lucide-react";

import { useMyCapabilities } from "../../api/access";
import { TERMINAL_COMMAND, type TerminalCondition, type TerminalField, isAskedSubject } from "../../api/alerts";
import { type CommandRow, type RulePreview, usePreviewRule } from "../../api/commandLog";
import { errorText } from "../../app/toast";
import { Button, IconButton, Input, Select, Switch, ago, time, useRowKeys } from "../ui";
import { FormError } from "./parts";
import { FIELDS, MAX_CONDITIONS, type TerminalForm, fieldsFor, toTerminalSpec } from "./terminalRule";

interface Props {
  subject: string;
  value: TerminalForm;
  /** Whether the rule is limited to chosen nodes, which trying it does not take into account. */
  limited: boolean;
  onChange: (p: Partial<TerminalForm>) => void;
}

export function TerminalConditions({ subject, value, limited, onChange }: Props) {
  const rows = value.conditions;
  const { keys, removed } = useRowKeys(rows.length);
  const fields = fieldsFor(subject);
  const ofCommand = subject === TERMINAL_COMMAND;
  if (isAskedSubject(subject)) return <p className="text-xs text-muted">No conditions: choose the nodes below.</p>;
  const set = (i: number, p: Partial<TerminalCondition>) => onChange({ conditions: rows.map((r, j) => (j === i ? { ...r, ...p } : r)) });

  return (
    <div className="space-y-3">
      <div role="group" aria-label="Conditions" className="space-y-1.5">
        {rows.length === 0 && <p className="text-xs text-muted">No conditions: every terminal raises an alarm.</p>}
        {rows.map((r, i) => {
          const f = FIELDS.find((x) => x.id === r.field);
          return (
            <div key={keys[i]} className="flex min-w-0 flex-wrap items-center gap-1.5 sm:flex-nowrap">
              <span aria-hidden className="hidden w-8 shrink-0 text-right text-xs text-faint sm:block">
                {i === 0 ? "when" : "and"}
              </span>
              <div className="min-w-0 grow basis-28 sm:w-32 sm:flex-none">
                <Select aria-label={`Field of condition ${i + 1}`} value={r.field} onChange={(e) => set(i, { field: e.target.value as TerminalField })}>
                  {fields.map((x) => (
                    <option key={x.id} value={x.id} data-hint={x.hint}>
                      {x.label}
                    </option>
                  ))}
                </Select>
              </div>
              <div className="min-w-0 grow basis-28 sm:w-36 sm:flex-none">
                <Select aria-label={`Comparison of condition ${i + 1}`} value={r.op} onChange={(e) => set(i, { op: e.target.value === "not_matches" ? "not_matches" : "matches" })}>
                  <option value="matches">matches</option>
                  <option value="not_matches">does not match</option>
                </Select>
              </div>
              <Input
                aria-label={`Pattern of condition ${i + 1}`}
                className="min-w-0 flex-1 basis-56 font-mono text-xs"
                spellCheck={false}
                autoCapitalize="none"
                autoCorrect="off"
                placeholder={f?.example}
                title={f?.hint}
                value={r.pattern}
                onChange={(e) => set(i, { pattern: e.target.value })}
              />
              <IconButton
                label={`Remove condition ${i + 1}`}
                className="shrink-0"
                onClick={() => {
                  removed(i);
                  onChange({ conditions: rows.filter((_, j) => j !== i) });
                }}
              >
                <X className="size-4" />
              </IconButton>
            </div>
          );
        })}
        <Button
          type="button"
          className="h-7 px-2 text-xs"
          disabled={rows.length >= MAX_CONDITIONS}
          title={rows.length >= MAX_CONDITIONS ? `A rule has at most ${MAX_CONDITIONS} conditions` : undefined}
          onClick={() => onChange({ conditions: [...rows, { field: ofCommand ? "command" : "person", op: "matches", pattern: "" }] })}
        >
          <Plus className="size-3.5" /> Condition
        </Button>
        <p className="text-xs text-faint">
          All conditions must hold. Each pattern is a regular expression that may match anywhere in the text: <code className="font-mono">a|b</code> means either, <code className="font-mono">^root$</code> the whole text, <code className="font-mono">(?i)</code> at the start ignores case.
        </p>
      </div>
      {ofCommand && (
        <>
          <div className="space-y-2">
            <Switch checked={value.includeStarted} onChange={(includeStarted) => onChange({ includeStarted })} label="Also look at commands started by scripts" />
            <div>
              <Switch checked={value.showCommand} onChange={(showCommand) => onChange({ showCommand })} label="Show the command in the alert" />
              <p className="text-xs text-faint">Alerts can go to email and chat. Off: they say who and where, and the command stays in the command log.</p>
            </div>
          </div>
          <TryIt subject={subject} value={value} limited={limited} />
        </>
      )}
    </div>
  );
}

/** Compares the condition with the commands recorded so far. */
function TryIt({ subject, value, limited }: Omit<Props, "onChange">) {
  const preview = usePreviewRule();
  const caps = useMyCapabilities().data;
  const spec = toTerminalSpec(subject, value);
  const blocked = caps && !caps.history_view ? "Needs the right to read everybody's commands (remote.history)" : typeof spec === "string" ? spec : undefined;
  // An answer belongs to the condition it was asked for.
  const current = typeof spec !== "string" && JSON.stringify(spec) === JSON.stringify(preview.variables);

  return (
    <div className="space-y-1.5">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <Button type="button" className="h-7 px-2 text-xs" disabled={!!blocked || preview.isPending} title={blocked ?? "Compare with the latest recorded commands; changes nothing"} onClick={() => typeof spec !== "string" && preview.mutate(spec)}>
          {preview.isPending ? <Loader2 className="size-3.5 animate-spin" /> : <FlaskConical className="size-3.5" />} Try it
        </Button>
        <span className="text-xs text-faint">Compares with the latest recorded commands{limited ? " of every node, not only the chosen ones" : ""}.</span>
      </div>
      {current && preview.isError && (
        <FormError>
          <span className="font-mono text-2xs whitespace-pre-wrap">{errorText(preview.error)}</span>
        </FormError>
      )}
      {current && preview.data && <PreviewResult p={preview.data} />}
    </div>
  );
}

const nf = new Intl.NumberFormat();

function PreviewResult({ p }: { p: RulePreview }) {
  if (p.compared === 0) return <p className="text-xs text-muted" role="status">No commands are recorded yet, so there is nothing to compare.</p>;
  return (
    <div className="space-y-1" role="status">
      <p className="text-xs">
        Matched <b>{nf.format(p.matched)}</b> of the latest {nf.format(p.compared)} commands{p.matched > p.examples.length && p.examples.length > 0 ? `; the newest ${p.examples.length}:` : p.matched > 0 ? ":" : "."}
      </p>
      {p.examples.length > 0 && (
        <ul className="max-h-48 divide-y divide-line overflow-y-auto rounded-md border border-line">
          {p.examples.map((c) => (
            <Example key={c.id} c={c} />
          ))}
        </ul>
      )}
    </div>
  );
}

const Example = ({ c }: { c: CommandRow }) => (
  <li className="flex min-w-0 items-center gap-2 px-2 py-1 text-xs">
    <code className="min-w-0 flex-1 truncate font-mono text-2xs select-text" title={c.command}>
      {c.command}
    </code>
    <span className="max-w-48 shrink-0 truncate text-muted" title={`${c.session.person} on ${c.session.node.name}`}>
      {c.session.person} on {c.session.node.name}
    </span>
    <span className="shrink-0 text-faint" title={time(c.at)}>
      {ago(c.at)}
    </span>
  </li>
);
