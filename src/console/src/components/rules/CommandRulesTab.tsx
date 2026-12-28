// Team › Command rules (D-336): what is allowed, asked about or blocked
// before a command or a shell starts on a node.
import { BookPlus, Copy, ListChecks, Loader2, Pencil, Plus, Settings2, Trash2 } from "lucide-react";
import { useState } from "react";

import { useMay } from "../../api/accessControl";
import type { Named } from "../../api/loginGrants";
import { type CommandRule, useAddExampleRules, useApprovalTimes, useDeleteRule, useRules, useSaveRule } from "../../api/remoteRules";
import { errorText, useToast } from "../../app/toast";
import { sentence } from "../../lib/format";
import { hoursText } from "../access/windows";
import { type ScopeIndex, ScopeLink, kindLabel, scopePath, useScopeIndex } from "../access/scopes";
import { minutesText } from "../approvals/requests";
import { PolicyStrip } from "../recordings/PolicyStrip";
import { Confirm, RowMenu, Skeleton, Switch } from "../ui";
import { type Column, DataTable } from "../ui/datatable";
import { FEmpty, Hint } from "../ui/forge";
import { MatchCell, ResultPill } from "./parts";
import { RuleDrawer } from "./RuleDrawer";
import { RESULT, type RuleForm, accountsText, formOf, isKnown, matchText, ruleBody } from "./rules";
import { TimesDialog } from "./TimesDialog";
import { TryCommand } from "./TryCommand";

const NO_RIGHT = "Needs the right to manage command rules (remote.rules)";
const NOT_KNOWN = "This console does not know all of the rule. Reload the page after an update.";

type Open = { kind: "edit"; id?: string; form?: RuleForm } | { kind: "remove"; rule: CommandRule } | { kind: "times" };

export function CommandRulesTab() {
  const rules = useRules();
  const idx = useScopeIndex();
  const times = useApprovalTimes();
  const [open, setOpen] = useState<Open | null>(null);
  // The examples and the times are for the whole workspace. A rule may be for less, so the server decides about those.
  const mayAll = useMay("remote.rules", idx.workspaceId ? `workspace:${idx.workspaceId}` : "");
  const close = () => setOpen(null);

  if (rules.isPending) return <Skeleton rows={8} />;
  if (rules.data?.available === false) return <Hint>This server has no command rules yet. Update Orbyn Forge to ask for a reason or an approval before a command runs.</Hint>;

  return (
    <div className="col">
      <Hint>
        A rule reads the text of a command before it starts. It stops mistakes and makes people think twice; it is <b>not a security wall</b>: a script, or a shell that was allowed, can run anything. Who may connect, and with which account, is under Access and Node logins.
      </Hint>
      <RulesTable
        rules={rules.data?.items ?? []}
        error={rules.data ? null : rules.error}
        idx={idx}
        mayAll={mayAll}
        onNew={() => setOpen({ kind: "edit" })}
        onEdit={(r) => setOpen({ kind: "edit", id: r.id, form: formOf(r) })}
        onCopy={(r) => setOpen({ kind: "edit", form: { ...formOf(r), name: `${r.name} (copy)`.slice(0, 80), enabled: false } })}
        onRemove={(rule) => setOpen({ kind: "remove", rule })}
      />
      <TryCommand />
      <section className="card" aria-label="Times of approvals">
        <div className="flex min-h-12 flex-wrap items-center gap-x-3 gap-y-1.5 px-4 py-2 text-sm-dense">
          <span className="min-w-0 flex-1 basis-64 text-muted">
            {times.data ? (
              <>
                A request ends after <b className="text-fg">{minutesText(times.data.answer_minutes)}</b> without an answer. An approval must be used within <b className="text-fg">{minutesText(times.data.use_minutes)}</b>, once.
              </>
            ) : times.isPending ? (
              "How long requests wait…"
            ) : (
              <span className="text-bad">Could not read how long requests wait{times.error ? `: ${errorText(times.error)}` : "."}</span>
            )}
          </span>
          <button type="button" className="btn sm ghost" disabled={!times.data || !mayAll} title={mayAll ? undefined : NO_RIGHT} onClick={() => setOpen({ kind: "times" })}>
            <Settings2 className="i" />
            Change times
          </button>
        </div>
      </section>
      <PolicyStrip noRight={mayAll ? undefined : NO_RIGHT} />

      {open?.kind === "edit" && <RuleDrawer id={open.id} initial={open.form} idx={idx} onClose={close} />}
      {open?.kind === "remove" && <RemoveRule rule={open.rule} onClose={close} />}
      {open?.kind === "times" && times.data && <TimesDialog times={times.data} onClose={close} />}
    </div>
  );
}

interface TableProps {
  rules: CommandRule[];
  error: unknown;
  idx: ScopeIndex;
  mayAll: boolean;
  onNew: () => void;
  onEdit: (r: CommandRule) => void;
  onCopy: (r: CommandRule) => void;
  onRemove: (r: CommandRule) => void;
}

function RulesTable({ rules, error, idx, mayAll, onNew, onEdit, onCopy, onRemove }: TableProps) {
  /** The path where the console knows the place, else the name the server sent. */
  const place = (s: Named) => (idx.byKey.has(`${s.kind}:${s.id}`) ? scopePath(idx, s) : s.name);
  const who = (r: CommandRule) => r.who.map((w) => w.name).join(", ") || "Everybody";

  const columns: Column<CommandRule>[] = [
    { id: "on", header: "On", sort: (r) => (r.enabled ? 0 : 1), cell: (r) => <RuleSwitch rule={r} /> },
    {
      id: "name",
      header: "Rule",
      sort: (r) => r.name.toLowerCase(),
      cell: (r) => (
        <span className="block max-w-52 min-w-0">
        <button
          type="button"
          className={`block max-w-full min-w-0 truncate text-left font-medium hover:text-accent focus-visible:outline-2 focus-visible:outline-accent ${r.enabled ? "" : "text-muted"}`}
          title={isKnown(r) ? r.name : `${r.name}. ${NOT_KNOWN}`}
          disabled={!isKnown(r)}
          onClick={() => onEdit(r)}
        >
          {r.name}
        </button>
        {r.hours && (
          <span className="block truncate text-2xs text-faint" title={hoursText(r.hours)}>
            only {hoursText(r.hours)}
          </span>
        )}
        </span>
      ),
    },
    {
      id: "result",
      header: "Result",
      sort: (r) => Object.keys(RESULT).indexOf(r.result ?? ""),
      cell: (r) => (
        <span className="block min-w-0">
          <ResultPill result={r.result} approvers={r.approvers} />
          {r.approver_group && (
            <span className="block max-w-36 truncate text-2xs text-faint" title={r.approver_group.name}>
              by {r.approver_group.name}
            </span>
          )}
          {r.keep_output && (
            <span className="block text-2xs text-faint" title="What a matching command prints is kept, at most 256 KB">
              output kept
            </span>
          )}
        </span>
      ),
    },
    { id: "match", header: "Matches", sort: (r) => matchText(r.matches), cell: (r) => <MatchCell m={r.matches} /> },
    {
      id: "where",
      header: "Where",
      sort: (r) => `${r.scope.kind} ${place(r.scope)}`.toLowerCase(),
      cell: (r) => (
        <span className="block max-w-36 min-w-0">
          <span className="block truncate">
            <ScopeLink idx={idx} scope={r.scope} text={place(r.scope)} />
          </span>
          <span className="block truncate text-2xs text-faint">
            {kindLabel(r.scope.kind)}
            {r.protected_only && <span className="text-bad" title="Only on nodes of protected environments"> · protected only</span>}
          </span>
        </span>
      ),
    },
    {
      id: "who",
      header: "For whom",
      sort: (r) => who(r).toLowerCase(),
      cell: (r) => (
        <span className="block max-w-40 min-w-0">
          <span className="sm block truncate" title={who(r)}>
            {who(r)}
          </span>
          <span className={`block truncate text-2xs text-faint ${r.accounts.length ? "font-mono" : ""}`} title={accountsText(r)}>
            {accountsText(r)}
          </span>
        </span>
      ),
    },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      width: "48px",
      cell: (r) => (
        <RowMenu
          label={`Actions for ${r.name}`}
          actions={[
            { label: "Edit", icon: Pencil, disabled: !isKnown(r), hint: isKnown(r) ? undefined : NOT_KNOWN, onSelect: () => onEdit(r) },
            { label: "Copy", icon: Copy, disabled: !isKnown(r), hint: isKnown(r) ? undefined : NOT_KNOWN, onSelect: () => onCopy(r) },
            { label: "Remove", icon: Trash2, danger: true, onSelect: () => onRemove(r) },
          ]}
        />
      ),
    },
  ];

  return (
    <DataTable
      title="Command rules"
      sub="The strictest rule that matches counts, in any order. What no rule matches is allowed."
      rows={rules}
      rowKey={(r) => r.id}
      columns={columns}
      error={error}
      noun="rules"
      storageKey="command-rules"
      pageSize={25}
      dense
      placeholder="Search name, program or place"
      text={(r) => `${r.name} ${matchText(r.matches)} ${r.matches?.kind === "program" ? (r.matches.arguments ?? "") : ""} ${place(r.scope)} ${who(r)} ${accountsText(r)}`}
      facets={[
        { label: "State", get: (r) => (r.enabled ? "On" : "Off") },
        { label: "Result", get: (r) => (r.result ? RESULT[r.result].label : "Not known") },
        { label: "Where", get: (r) => kindLabel(r.scope.kind) },
      ]}
      actions={
        <>
          {rules.length > 0 && <ExamplesButton small disabled={!mayAll} />}
          <button type="button" className="btn sm pri" onClick={onNew} title="New rule">
            <Plus className="i" />
            <span>New rule</span>
          </button>
        </>
      }
      empty={
        <FEmpty
          icon={<ListChecks className="i" />}
          title="No command rules yet"
          action={
            <div className="flex flex-wrap justify-center gap-2">
              <ExamplesButton disabled={!mayAll} />
              <button type="button" className="btn pri" onClick={onNew}>
                New rule
              </button>
            </div>
          }
        >
          Without rules, nothing is held: every command and shell starts at once for whoever may connect. A rule can ask for a reason, ask somebody else for an approval, or block it. The examples come switched off, so adding them changes nothing.
        </FEmpty>
      }
    />
  );
}

function ExamplesButton({ small, disabled }: { small?: boolean; disabled: boolean }) {
  const add = useAddExampleRules();
  const toast = useToast();
  return (
    <button
      type="button"
      className={`btn ${small ? "sm" : ""}`}
      disabled={disabled || add.isPending}
      title={disabled ? NO_RIGHT : "Add example rules; they come switched off"}
      onClick={() => add.mutate(undefined, { onSuccess: (r) => toast(r.length ? `${r.length} example rules added, all switched off` : "Every example is there already"), onError: (e) => toast(sentence(errorText(e)), "error") })}
    >
      {add.isPending ? <Loader2 className="i animate-spin" /> : small && <BookPlus className="i" />}
      <span>Add example rules</span>
    </button>
  );
}

function RuleSwitch({ rule }: { rule: CommandRule }) {
  const save = useSaveRule();
  const toast = useToast();
  const known = isKnown(rule);
  const to = !rule.enabled;
  return (
    <span className="inline-flex items-center gap-1.5">
      <Switch
        checked={save.isPending ? to : rule.enabled}
        disabled={!known || save.isPending}
        title={known ? (rule.enabled ? "Switch off" : "Switch on") : NOT_KNOWN}
        label={<span className="sr-only">{rule.name}</span>}
        onChange={(enabled) =>
          save.mutate(
            { id: rule.id, rule: ruleBody({ ...formOf(rule), enabled }) },
            { onSuccess: () => toast(`"${rule.name}" is ${enabled ? "on" : "off"}`), onError: (e) => toast(sentence(errorText(e)), "error") },
          )
        }
      />
    </span>
  );
}

function RemoveRule({ rule, onClose }: { rule: CommandRule; onClose: () => void }) {
  const remove = useDeleteRule();
  const toast = useToast();
  return (
    <Confirm
      open
      onOpenChange={(o) => !o && !remove.isPending && onClose()}
      title="Remove command rule?"
      body={
        <p>
          <b className="text-fg">{rule.name}</b> {rule.enabled ? "no longer holds: what only this rule asked about or blocked starts at once." : "is switched off, so nothing changes."} To keep it for later, switch it off instead.
        </p>
      }
      confirmLabel="Remove"
      busy={remove.isPending}
      onConfirm={() =>
        remove.mutate(rule.id, {
          onSuccess: () => {
            toast("Command rule removed");
            onClose();
          },
          onError: (e) => toast(sentence(errorText(e)), "error"),
        })
      }
    />
  );
}
